//! What win/senses.rs asks of a Mac: the clock, the app in front, whether it is a game, a video on screen, the processor.
//! Nothing here needs a permission.
use objc2::{rc::{autoreleasepool, Retained}, runtime::AnyObject};
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{ns_string, NSArray, NSBundle, NSDate, NSDateFormatter, NSDateFormatterStyle, NSDictionary, NSNumber, NSString};

/// The hour, and the time and date as this Mac writes them ("11:42", "Sat, 20 Dec").
pub(super) fn clock() -> (u32, String, String) {
    let hour = unsafe {
        let (now, mut tm) = (libc::time(std::ptr::null_mut()), std::mem::zeroed::<libc::tm>());
        libc::localtime_r(&now, &mut tm);
        tm.tm_hour as u32
    };
    autoreleasepool(|_| {
        let (now, f) = (NSDate::now(), NSDateFormatter::new());
        f.setDateStyle(NSDateFormatterStyle::NoStyle);
        f.setTimeStyle(NSDateFormatterStyle::ShortStyle);
        // macOS puts a narrow space before AM and PM that Poppins does not have.
        let time = f.stringFromDate(&now).to_string().replace('\u{202f}', " ");
        f.setDateFormat(Some(ns_string!("EEE, d MMM")));
        (hour, time, f.stringFromDate(&now).to_string())
    })
}
/// Seconds since the keyboard or the mouse was last used.
pub(super) fn untouched() -> u32 { crate::platform::idle_seconds().max(0.0) as u32 }
/// A running app's bundle (or its program), None once it has ended.
pub(super) fn program(pid: u32) -> Option<String> {
    autoreleasepool(|_| {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)?;
        app.bundleURL().or_else(|| app.executableURL())?.path().map(|p| p.to_string())
    })
}
/// The app in front: its bundle and its name (None for Sora itself).
pub(super) fn front() -> Option<(u32, String, String)> {
    let pid = crate::shell::front() as u32;
    if pid == 0 || pid == std::process::id() { return None; }
    let name = autoreleasepool(|_| NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)?.localizedName().map(|n| n.to_string()));
    Some((pid, program(pid)?, name.unwrap_or_default()))
}
/// Whether the app calls itself a game: its App Store category, or that it wants macOS' Game Mode.
pub(super) fn known_game(path: &str) -> bool {
    autoreleasepool(|_| {
        let Some(info) = NSBundle::bundleWithPath(&NSString::from_str(path)).and_then(|b| b.infoDictionary()) else { return false };
        let says = |key| info.objectForKey(key).and_then(|v| v.downcast::<NSNumber>().ok()).is_some_and(|v| v.boolValue());
        let category = info.objectForKey(ns_string!("LSApplicationCategoryType")).and_then(|v| v.downcast::<NSString>().ok());
        category.is_some_and(|c| c.to_string().ends_with("games")) || says(ns_string!("LSSupportsGameMode")) || says(ns_string!("GCSupportsGameMode"))
    })
}
type Holds = NSDictionary<NSNumber, NSArray<NSDictionary<NSString, AnyObject>>>;
#[link(name = "IOKit", kind = "framework")]
extern "C" { fn IOPMCopyAssertionsByProcess(by_process: *mut *mut Holds) -> i32; }
/// Whether something that keeps the Mac awake is a video being shown: players and browsers keep the display on for one, not
/// for sound alone. A page or a call may ask for that too, under its own name (pure; tested).
fn shows_a_video(kind: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    matches!(kind, "PreventUserIdleDisplaySleep" | "NoDisplaySleepAssertion") && name != "screen" && !["blink wake lock", "screen wake lock", "webrtc", "capturing"].iter().any(|w| name.contains(w))
}
/// The browsers and players showing a video now: (process, name media_kind.rs knows).
fn showing() -> Vec<(u32, String)> {
    autoreleasepool(|_| {
        let mut held: *mut Holds = std::ptr::null_mut();
        if unsafe { IOPMCopyAssertionsByProcess(&mut held) } != 0 { return Vec::new(); }
        let Some(held) = (unsafe { Retained::from_raw(held) }) else { return Vec::new() };
        let (mut found, calls) = (Vec::new(), crate::meeting::mic_pids());
        for pid in held.allKeys().iter() {
            let Some(list) = held.objectForKey(&pid) else { continue };
            for hold in list.iter() {
                let text = |key| hold.objectForKey(key).and_then(|v| v.downcast::<NSString>().ok()).map(|v| v.to_string()).unwrap_or_default();
                if !shows_a_video(&text(ns_string!("AssertType")), &text(ns_string!("AssertName"))) { continue; }
                // A system program may hold it for the app that plays.
                let of = hold.objectForKey(ns_string!("AssertionOnBehalfOfPID")).and_then(|v| v.downcast::<NSNumber>().ok()).unwrap_or_else(|| pid.clone()).unsignedIntValue();
                // A video call is not a film.
                if calls.contains(&of) { continue; }
                let app = [crate::meeting::works_for(of), of].into_iter().find_map(|p| Some((p, crate::platform::family_of(p).filter(|f| crate::media_kind::shows_video(f))?)));
                if let Some(app) = app.filter(|a| !found.contains(a)) { found.push(app); }
            }
        }
        found
    })
}
/// Whether this app (as media_playing names it) shows a video, whatever it is called.
pub(super) fn watched(source: &str) -> bool { showing().iter().any(|(_, family)| family == source) }
/// Videos whose player does not tell macOS what plays: [app, its window's title or the app's name, "", ""].
pub(super) fn unnamed() -> Vec<[String; 4]> {
    let apps = showing();
    let mut titles = if apps.is_empty() { Default::default() } else { crate::meeting::window_titles() };
    apps.into_iter().filter_map(|(pid, family)| {
        let title = titles.remove(&pid).and_then(|t| t.into_iter().next()).or_else(|| autoreleasepool(|_| NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)?.localizedName().map(|n| n.to_string())))?;
        Some([family, title, String::new(), String::new()])
    }).collect()
}
/// How busy the processor was since the last call, in percent.
pub(super) fn load(last: &mut Option<(u64, u64)>) -> Option<f64> {
    let now = crate::sysmon::cpu_times()?;
    let before = last.replace(now)?;
    let all = now.1.checked_sub(before.1).filter(|d| *d > 0)?;
    Some(100.0 * (1.0 - now.0.saturating_sub(before.0) as f64 / all as f64))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_video_keeps_the_display_on() {
        assert!(super::shows_a_video("PreventUserIdleDisplaySleep", "Video Wake Lock") && super::shows_a_video("NoDisplaySleepAssertion", "VLC media playback"));
        for (kind, name) in [("NoIdleSleepAssertion", "Playing audio"), ("PreventUserIdleDisplaySleep", "Blink Wake Lock"), ("PreventUserIdleSystemSleep", "Video Wake Lock")] { assert!(!super::shows_a_video(kind, name), "{kind} {name}"); }
        // Nothing plays on a build machine; asking works all the same.
        assert!(super::showing().len() < 50 && super::unnamed().len() < 50);
    }
}
