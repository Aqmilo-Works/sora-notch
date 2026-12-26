//! What senses.rs asks of Windows: the clock, the program in front, the games Windows knows, the processor.
use windows::{core::{w, PCWSTR, PWSTR}, Win32::{Foundation::*, Globalization::*, System::{Registry::*, SystemInformation::{GetLocalTime, GetTickCount}, Threading::*}, UI::{Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}, WindowsAndMessaging::*}}};

fn text(buf: &[u16]) -> String { String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]).trim().to_string() }
pub(super) fn clock() -> (u32, String, String) {
    unsafe {
        let mut buf = [0u16; 64];
        GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, None, PCWSTR::null(), Some(&mut buf));
        let time = text(&buf);
        let mut buf = [0u16; 64];
        GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, w!("ddd, d MMM"), Some(&mut buf), PCWSTR::null());
        (GetLocalTime().wHour as u32, time, text(&buf))
    }
}
/// Seconds since the keyboard or the mouse was last used.
pub(super) fn untouched() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut i) }.as_bool() { unsafe { GetTickCount() }.wrapping_sub(i.dwTime) / 1000 } else { 0 }
}
/// A running program's file, None once it has ended.
pub(super) fn program(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut len, mut code) = ([0u16; 1024], 1024u32, 0u32);
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() && GetExitCodeProcess(process, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(process);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}
/// The window in front: its program and its title (None for Sora itself).
pub(super) fn front() -> Option<(u32, String, String)> {
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == 0 || pid == std::process::id() { return None; }
        let mut buf = [0u16; 256];
        GetWindowTextW(window, &mut buf);
        Some((pid, program(pid)?, text(&buf)))
    }
}
/// Whether Windows itself knows this program as a game: the list its Game Bar and Game Mode keep.
pub(super) fn known_game(path: &str) -> bool {
    unsafe {
        let mut list = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("System\\GameConfigStore\\Children"), 0, KEY_READ, &mut list) != ERROR_SUCCESS { return false; }
        let mut found = false;
        for i in 0.. {
            let (mut name, mut len) = ([0u16; 256], 256u32);
            if RegEnumKeyExW(list, i, PWSTR(name.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None) != ERROR_SUCCESS { break; }
            let name = PCWSTR(name.as_ptr());
            let (mut buf, mut size, mut kind, mut four) = ([0u16; 1024], 2048u32, 0u32, 4u32);
            let file = RegGetValueW(list, name, w!("MatchedExeFullPath"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) == ERROR_SUCCESS;
            let game = RegGetValueW(list, name, w!("Type"), RRF_RT_REG_DWORD, None, Some(&mut kind as *mut u32 as _), Some(&mut four)) == ERROR_SUCCESS && kind == 1;
            if file && game && text(&buf).eq_ignore_ascii_case(path) { found = true; break; }
        }
        let _ = RegCloseKey(list);
        found
    }
}
/// The windows' titles say it on Windows: there is nothing more to go by.
pub(super) fn watched(_source: &str) -> bool { false }
pub(super) fn unnamed() -> Vec<[String; 4]> { Vec::new() }
/// How busy the processor was since the last call, in percent.
pub(super) fn load(last: &mut Option<(u64, u64)>) -> Option<f64> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    // The kernel's time holds the idle time too.
    let now = (n(idle), n(kernel) + n(user));
    let before = last.replace(now)?;
    let all = now.1.checked_sub(before.1).filter(|d| *d > 0)?;
    Some(100.0 * (1.0 - now.0.saturating_sub(before.0) as f64 / all as f64))
}
