//! The notch's window on a Mac. What it looks like and does is shared with Windows (win/notch_ui.rs, drawn by win32/);
//! this file puts that picture on the screen and tells the notch what happens around it:
//! - a borderless panel over the menu bar, on every Space and over full-screen apps, as large as the notch's canvas and
//!   never activating Sora. As a layered window on Windows it takes the mouse only where something is drawn; everywhere
//!   else clicks go to the app under it;
//! - the displays, with the camera housing of a MacBook (the notch's contents start under it, its black reaches the top);
//! - the pointer, the buttons, the keys of a reply typed in a chat card, the app in front;
//! - the panel page's window (index.html?panel=1): its place, cut to the notch's shape, above the notch.
//! AppKit is only touched on the main thread; the notch has its own (win32/system.rs).
use std::{cell::RefCell, ffi::c_void, sync::{atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU8, Ordering}, Arc, Mutex}, time::Duration};
use dispatch2::DispatchQueue;
use objc2::{define_class, msg_send, rc::Retained, runtime::{AnyObject, Sel}, AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSBackingStoreType, NSColor, NSCursor, NSEvent, NSEventModifierFlags, NSPanel, NSResponder, NSRunningApplication, NSScreen, NSSound, NSTextInputClient, NSView, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapInfo, CGColor, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, CGMutablePath};
use objc2_foundation::{ns_string, NSArray, NSAttributedString, NSAttributedStringKey, NSData, NSNotFound, NSNotification, NSNotificationCenter, NSNumber, NSObjectProtocol, NSPoint, NSRange, NSRangePointer, NSRect, NSSize, NSString, NSUInteger};
use objc2_quartz_core::{CALayer, CAShapeLayer, CATransaction};
use crate::win32::{Win32::{Graphics::Direct2D::ID2D1DCRenderTarget, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}, HWND, LPARAM, RECT, WPARAM};

/// The notch's window, for the shared code: there is only one.
pub const HANDLE: HWND = HWND(1 as _);
/// Sent when the pointer leaves the notch (as Windows names it).
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Over the menu bar and full-screen apps, like the menu bar's own items; the page one above the notch it sits on.
const LEVELS: (isize, isize) = (25, 26);
/// While a file dialog of Sora's is up (a modal panel, level 8): under it.
const UNDER_DIALOG: (isize, isize) = (3, 4);

fn post(message: u32, w: usize, l: isize) { unsafe { let _ = PostMessageW(HANDLE, message, WPARAM(w), LPARAM(l)); } }
/// Runs `f` on the main thread, soon.
fn later(f: impl FnOnce(MainThreadMarker) + Send + 'static) { DispatchQueue::main().exec_async(move || if let Some(m) = MainThreadMarker::new() { f(m) }); }
/// Runs `f` on the main thread and waits for its answer. Nothing on the main thread may wait for the caller meanwhile.
pub fn ask<R: Send>(f: impl FnOnce(MainThreadMarker) -> R + Send) -> Option<R> {
    if let Some(m) = MainThreadMarker::new() { return Some(f(m)); }
    let mut out = None;
    DispatchQueue::main().exec_sync(|| out = MainThreadMarker::new().map(f));
    out
}
/// A line in ~/Library/Logs/Sora/notch.log, for what only a real Mac shows (its displays, the page's load).
pub fn note(line: &str) {
    use std::io::Write;
    let Some(home) = std::env::var_os("HOME") else { return };
    let dir = std::path::Path::new(&home).join("Library/Logs/Sora");
    let _ = std::fs::create_dir_all(&dir);
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("notch.log")) { let _ = writeln!(f, "{ms} {line}"); }
}

// ---------------------------------------------------------------- displays
/// A display. `frame`: left, top, width, height in points from the main display's top left; `inset`: how far the camera
/// housing reaches down (0 without one), `camera`: its left and right edge; `usable`: `frame` without the menu bar and the
/// Dock; `id` stays the same when it is plugged in again.
#[derive(Clone, PartialEq, Debug)]
struct Screen { id: String, name: String, frame: (f64, f64, f64, f64), usable: (f64, f64, f64, f64), scale: f64, inset: f64, camera: (f64, f64), rate: f64 }
/// The displays as last seen, for what looks at them all the time.
static SCREENS: Mutex<Vec<Screen>> = Mutex::new(Vec::new());
/// Every display, the main one (with the menu bar) first.
fn screens() -> Vec<Screen> {
    let all = ask(|mtm| {
        let all = NSScreen::screens(mtm);
        // AppKit counts from the main display's bottom left, upwards.
        let height = all.firstObject().map_or(0.0, |s| s.frame().size.height);
        all.iter().map(|s| {
            let (f, v) = (s.frame(), s.visibleFrame());
            // SORA_CAMERA=185x32: as if a housing of that size were there. For the build's pictures: GitHub's Macs have none.
            let pretend = std::env::var("SORA_CAMERA").ok().and_then(|c| { let (w, h) = c.split_once('x')?; Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)) });
            let from_top = |r: NSRect| (r.origin.x, height - r.origin.y - r.size.height, r.size.width, r.size.height);
            let inset = s.safeAreaInsets().top;
            let camera = if inset > 0.0 { (f.origin.x + s.auxiliaryTopLeftArea().size.width, f.origin.x + f.size.width - s.auxiliaryTopRightArea().size.width) } else { (0.0, 0.0) };
            // Should macOS not tell the areas beside it: the middle, as wide as the widest housing.
            let camera = if camera.1 - camera.0 > f.size.width / 2.0 { let mid = f.origin.x + f.size.width / 2.0; (mid - 110.0, mid + 110.0) } else { camera };
            let (inset, camera) = pretend.map_or((inset, camera), |(w, h)| { let mid = f.origin.x + f.size.width / 2.0; (h, (mid - w / 2.0, mid + w / 2.0)) });
            Screen { id: display_id(&s), name: s.localizedName().to_string(), frame: from_top(f), usable: from_top(v), scale: s.backingScaleFactor(), inset, camera, rate: s.maximumFramesPerSecond() as f64 }
        }).collect()
    }).unwrap_or_default();
    if let Ok(mut s) = SCREENS.lock() { s.clone_from(&all); }
    all
}
/// The notch's display (points): all of it, its part without the menu bar and the Dock, and the camera housing's height.
#[allow(clippy::type_complexity)]
pub fn notch_display() -> Option<((f64, f64, f64, f64), (f64, f64, f64, f64), f64)> {
    let p = PLACE.lock().ok().and_then(|p| *p)?;
    let (x, y) = ((p.x + p.w / 2) as f64 / p.scale, p.y as f64 / p.scale + 1.0);
    let all = SCREENS.lock().ok()?;
    all.iter().find(|s| { let (l, t, w, h) = s.frame; x >= l && x < l + w && y >= t && y < t + h }).map(|s| (s.frame, s.usable, s.inset))
}
/// The top of the notch's display in pixels, and its scale.
pub fn top() -> Option<(i32, f64)> { PLACE.lock().ok().and_then(|p| *p).map(|p| (p.y, p.scale)) }
/// A display's own id (a UUID), which survives unplugging and restarts; its number if there is none.
fn display_id(s: &NSScreen) -> String {
    #[link(name = "ColorSync", kind = "framework")]
    extern "C" { fn CGDisplayCreateUUIDFromDisplayID(id: u32) -> *const c_void; }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" { fn CFUUIDCreateString(a: *const c_void, uuid: *const c_void) -> *mut NSString; fn CFRelease(o: *const c_void); }
    let number = s.deviceDescription().objectForKey(ns_string!("NSScreenNumber")).and_then(|n| n.downcast::<NSNumber>().ok()).map_or(0, |n| n.unsignedIntValue());
    unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(number);
        if uuid.is_null() { return number.to_string(); }
        // A CFString is an NSString; this one is ours to release.
        let text = Retained::from_raw(CFUUIDCreateString(std::ptr::null(), uuid));
        CFRelease(uuid);
        text.map_or(number.to_string(), |t| t.to_string())
    }
}
fn screen_of(id: &str) -> Option<Screen> { let all = screens(); all.iter().find(|s| s.id == id).or(all.first()).cloned() }
/// Displays as (id, label, main one), for Settings.
pub fn monitors() -> Vec<(String, String, bool)> { screens().into_iter().enumerate().map(|(i, s)| (s.id, format!("{} · {} × {}", s.name, s.frame.2, s.frame.3), i == 0)).collect() }
/// The bounds in pixels and the scale of a display; the main one's when `id` is "primary" or not there now.
pub fn monitor_of(id: &str) -> (RECT, f32) {
    let Some(s) = screen_of(id) else { return (RECT { left: 0, top: 0, right: 1440, bottom: 900 }, 1.0) };
    RATE.store(s.rate.clamp(0.0, 1000.0) as u32, Ordering::SeqCst);
    let px = |v: f64| (v * s.scale).round() as i32;
    (RECT { left: px(s.frame.0), top: px(s.frame.1), right: px(s.frame.0 + s.frame.2), bottom: px(s.frame.1 + s.frame.3) }, s.scale as f32)
}
/// The camera housing on that display in pixels: left, right, and how far down it reaches.
pub fn camera_of(id: &str) -> Option<(i32, i32, i32)> {
    let s = screen_of(id).filter(|s| s.inset > 0.0)?;
    let px = |v: f64| (v * s.scale).round() as i32;
    Some((px(s.camera.0), px(s.camera.1), px(s.inset)))
}
/// Whether the main display has a camera housing (for the update's questions about this Mac, platform::machine).
pub fn camera_notch() -> bool { screens().first().is_some_and(|s| s.inset > 0.0) }
/// Frames a second the notch's display shows.
static RATE: AtomicU32 = AtomicU32::new(60);
pub fn refresh_rate() -> f64 { match RATE.load(Ordering::SeqCst) { 0 => 60.0, r => r as f64 } }

// ---------------------------------------------------------------- the window
/// It takes the keyboard only while a reply is typed (SetFocus): a click on the notch leaves it with the app in front.
static KEYS: AtomicBool = AtomicBool::new(false);
define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "SoraNotchPanel"]
    struct NotchPanel;
    impl NotchPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool { KEYS.load(Ordering::SeqCst) }
        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool { false }
        // AppKit keeps windows under the menu bar; the notch hangs from the screen's edge.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain(&self, frame: NSRect, _: Option<&NSScreen>) -> NSRect { frame }
    }
);
define_class!(
    // Clicks and typed words, handed to the notch as the messages Windows sends.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SoraNotchView"]
    struct NotchView;
    unsafe impl NSObjectProtocol for NotchView {}
    impl NotchView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(acceptsFirstResponder))]
        fn first_responder(&self) -> bool { true }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) { if let Some(at) = under_pointer() { post(WM_LBUTTONDOWN, 0, packed(at)); } }
        // Let go somewhere else: the notch never hears of it, as on Windows.
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &NSEvent) { if let Some(at) = under_pointer() { post(WM_LBUTTONUP, 0, packed(at)); } }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) { self.interpretKeyEvents(&NSArray::from_slice(&[e])); }
        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, e: &NSEvent) -> bool {
            let paste = KEYS.load(Ordering::SeqCst) && e.modifierFlags().contains(NSEventModifierFlags::Command) && e.charactersIgnoringModifiers().is_some_and(|c| c.to_string().eq_ignore_ascii_case("v"));
            if paste { post(WM_KEYDOWN, 0x56, 0); }
            paste
        }
    }
    unsafe impl NSTextInputClient for NotchView {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert(&self, text: &AnyObject, _: NSRange) {
            let words = text.downcast_ref::<NSString>().map(|s| s.to_string()).or_else(|| text.downcast_ref::<NSAttributedString>().map(|s| s.string().to_string())).unwrap_or_default();
            for unit in words.encode_utf16() { post(WM_CHAR, unit as usize, 0); }
            COMPOSING.store(0, Ordering::SeqCst);
        }
        #[unsafe(method(doCommandBySelector:))]
        fn command(&self, what: Sel) { if let Some((message, key)) = key_of(&what.name().to_string_lossy()) { post(message, key as usize, 0); } }
        // Words still being composed (Japanese, Chinese, an accent) show in the system's own window under the card.
        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn compose(&self, text: &AnyObject, _: NSRange, _: NSRange) {
            let n = text.downcast_ref::<NSString>().map(|s| s.length()).or_else(|| text.downcast_ref::<NSAttributedString>().map(|s| s.string().length())).unwrap_or(0);
            COMPOSING.store(n as u32, Ordering::SeqCst);
        }
        #[unsafe(method(unmarkText))]
        fn composed(&self) { COMPOSING.store(0, Ordering::SeqCst); }
        #[unsafe(method(hasMarkedText))]
        fn composing(&self) -> bool { COMPOSING.load(Ordering::SeqCst) > 0 }
        #[unsafe(method(markedRange))]
        fn marked(&self) -> NSRange { match COMPOSING.load(Ordering::SeqCst) { 0 => NSRange::new(NSNotFound as usize, 0), n => NSRange::new(0, n as usize) } }
        #[unsafe(method(selectedRange))]
        fn selected(&self) -> NSRange { NSRange::new(0, 0) }
        #[unsafe(method_id(validAttributesForMarkedText))]
        fn attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> { NSArray::new() }
        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn substring(&self, _: NSRange, _: NSRangePointer) -> Option<Retained<NSAttributedString>> { None }
        // Where that window goes: at the pointer, which is on the card being answered.
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn word_place(&self, _: NSRange, _: NSRangePointer) -> NSRect { NSRect::new(NSEvent::mouseLocation(), NSSize::new(1.0, 18.0)) }
        #[unsafe(method(characterIndexForPoint:))]
        fn index_at(&self, _: NSPoint) -> NSUInteger { 0 }
    }
);
/// Letters now being composed by an input method.
static COMPOSING: AtomicU32 = AtomicU32::new(0);
/// The Windows message for a Mac editing command (pure; tested).
fn key_of(command: &str) -> Option<(u32, u16)> {
    Some(match command {
        "insertNewline:" | "insertLineBreak:" | "insertNewlineIgnoringFieldEditor:" => (WM_KEYDOWN, VK_RETURN.0),
        "cancelOperation:" | "cancel:" => (WM_KEYDOWN, VK_ESCAPE.0),
        "moveLeft:" | "moveBackward:" => (WM_KEYDOWN, VK_LEFT.0),
        "moveRight:" | "moveForward:" => (WM_KEYDOWN, VK_RIGHT.0),
        "moveToBeginningOfLine:" | "moveToLeftEndOfLine:" | "moveToBeginningOfDocument:" | "moveToBeginningOfParagraph:" | "moveUp:" | "scrollToBeginningOfDocument:" => (WM_KEYDOWN, VK_HOME.0),
        "moveToEndOfLine:" | "moveToRightEndOfLine:" | "moveToEndOfDocument:" | "moveToEndOfParagraph:" | "moveDown:" | "scrollToEndOfDocument:" => (WM_KEYDOWN, VK_END.0),
        "deleteForward:" => (WM_KEYDOWN, VK_DELETE.0),
        "deleteBackward:" | "deleteBackwardByDecomposingPreviousCharacter:" => (WM_CHAR, 8),
        _ => return None,
    })
}
struct Window { panel: Retained<NotchPanel>, view: Retained<NotchView>, picture: Retained<CALayer> }
thread_local! {
    /// The notch's window (main thread).
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
    static SOUND: RefCell<Option<Retained<NSSound>>> = const { RefCell::new(None) };
}
fn with_window(f: impl FnOnce(&Window)) { WINDOW.with(|w| if let Some(w) = w.borrow().as_ref() { f(w) }); }

/// Makes the window (empty and out of sight until the first picture) and starts to watch the pointer and the apps.
pub fn create() -> bool {
    let made = ask(|mtm| {
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0));
        let panel: Retained<NotchPanel> = unsafe { msg_send![NotchPanel::alloc(mtm), initWithContentRect: rect, styleMask: style, backing: NSBackingStoreType::Buffered, defer: false] };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setMovable(false);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setLevel(LEVELS.0);
        panel.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle | NSWindowCollectionBehavior::FullScreenAuxiliary);
        unsafe { panel.setReleasedWhenClosed(false) };
        let view: Retained<NotchView> = unsafe { msg_send![NotchView::alloc(mtm), initWithFrame: rect] };
        // A layer-hosting view: the layers are ours (set before wantsLayer) and count from the bottom, never flipped.
        let root = CALayer::new();
        let picture = CALayer::new();
        root.addSublayer(&picture);
        view.setLayer(Some(&root));
        view.setWantsLayer(true);
        panel.setContentView(Some(&view));
        WINDOW.with(|w| *w.borrow_mut() = Some(Window { panel, view, picture }));
        follow_apps(mtm);
        true
    }).unwrap_or(false);
    if made {
        std::thread::spawn(watch_pointer);
        for s in screens() { note(&format!("display: {s:?}")); }
        std::thread::spawn(|| if let Some(m) = crate::platform::machine() { note(&format!("this Mac: {m}")) });
    }
    made
}
/// The process id of the app in front.
static FRONT: AtomicI32 = AtomicI32::new(0);
pub fn front() -> i32 { FRONT.load(Ordering::SeqCst) }
/// Hears which app comes to the front, and when displays are added, removed or resized.
fn follow_apps(_: MainThreadMarker) {
    fn now() -> i32 { NSWorkspace::sharedWorkspace().frontmostApplication().map_or(0, |a| a.processIdentifier()) }
    FRONT.store(now(), Ordering::SeqCst);
    let came = block2::RcBlock::new(|_: std::ptr::NonNull<NSNotification>| { let pid = now(); FRONT.store(pid, Ordering::SeqCst); crate::notch_ui::came_front(pid); });
    let before = Mutex::new(screens());
    let changed = block2::RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        // Also said when only the Dock or the menu bar hides.
        let same = |a: &Vec<Screen>, b: &Vec<Screen>| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| *a == Screen { usable: a.usable, ..b.clone() });
        let all = screens();
        if let Ok(mut b) = before.lock() { if !same(&b, &all) { crate::notch_ui::relayout(); } *b = all; }
    });
    unsafe {
        // Both are kept for as long as Sora runs.
        std::mem::forget(NSWorkspace::sharedWorkspace().notificationCenter().addObserverForName_object_queue_usingBlock(Some(objc2_app_kit::NSWorkspaceDidActivateApplicationNotification), None, None, &came));
        std::mem::forget(NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(objc2_app_kit::NSApplicationDidChangeScreenParametersNotification), None, None, &changed));
    }
}

// ---------------------------------------------------------------- the picture
/// Where the notch's canvas is: its left, top, width and height (pixels) and the display's scale.
#[derive(Clone, Copy)]
struct Place { x: i32, y: i32, w: i32, h: i32, scale: f64 }
static PLACE: Mutex<Option<Place>> = Mutex::new(None);
/// A drawn part of the canvas (left, top, width, height in pixels), how opaque as a whole.
#[derive(Clone)]
struct Frame { part: (i32, i32, i32, i32), bgra: Arc<Vec<u8>>, alpha: f32 }
/// The picture on the screen: what the pointer can touch.
static LAST: Mutex<Option<Frame>> = Mutex::new(None);
/// What the main thread has to put on the screen next; a newer one replaces one it has not come to.
#[derive(Default)]
struct Next { frame: Option<Frame>, page: Option<Page>, asked: bool }
static NEXT: Mutex<Next> = Mutex::new(Next { frame: None, page: None, asked: false });
/// The notch lets every click through (a game under the top bump).
static THROUGH: AtomicBool = AtomicBool::new(false);
pub fn click_through(on: bool) { THROUGH.store(on, Ordering::SeqCst); }

/// Moves the window to the canvas' new place (pixels).
pub fn place((x, y): (i32, i32), (w, h): (i32, i32), scale: f32) {
    let p = Place { x, y, w, h, scale: scale as f64 };
    if let Ok(mut now) = PLACE.lock() { *now = Some(p); }
    later(move |mtm| with_window(|win| {
        let (x, y, w, h) = (p.x as f64 / p.scale, p.y as f64 / p.scale, p.w as f64 / p.scale, p.h as f64 / p.scale);
        win.panel.setFrame_display(from_top(mtm, x, y, w, h), false);
    }));
}
/// A rectangle in points from the main display's top left, as AppKit counts it.
fn from_top(mtm: MainThreadMarker, x: f64, y: f64, w: f64, h: f64) -> NSRect {
    let height = NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height);
    NSRect::new(NSPoint::new(x, height - y - h), NSSize::new(w, h))
}
/// Shows this part of what was drawn (UpdateLayeredWindow's work on Windows).
pub fn present(rt: &ID2D1DCRenderTarget, part: (i32, i32, i32, i32), alpha: f32) {
    let frame = Frame { part, bgra: Arc::new(rt.copy(part)), alpha };
    if let Ok(mut l) = LAST.lock() { *l = Some(frame.clone()); }
    queue(|n| n.frame = Some(frame));
}
/// Out of sight (the shortcut, a full-screen app).
pub fn hide() {
    if let Ok(mut l) = LAST.lock() { *l = None; }
    if let Ok(mut n) = NEXT.lock() { n.frame = None; }
    later(|_| with_window(|w| w.panel.orderOut(None)));
}
fn queue(change: impl FnOnce(&mut Next)) {
    let Ok(mut n) = NEXT.lock() else { return };
    change(&mut n);
    if !std::mem::replace(&mut n.asked, true) { later(flush); }
}
/// The picture and the page's cut change together, in one step.
fn flush(mtm: MainThreadMarker) {
    let Ok(Next { frame, page, .. }) = NEXT.lock().map(|mut n| std::mem::take(&mut *n)) else { return };
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    if let (Some(f), Some(p)) = (frame, PLACE.lock().ok().and_then(|p| *p)) {
        with_window(|w| {
            let (x, y, wide, high) = f.part;
            let s = p.scale;
            w.picture.setFrame(CGRect::new(CGPoint::new(x as f64 / s, (p.h - y - high) as f64 / s), CGSize::new(wide as f64 / s, high as f64 / s)));
            w.picture.setContentsScale(s);
            w.picture.setOpacity(f.alpha);
            if let Some(i) = image(&f) { unsafe { w.picture.setContents(Some(&*(CFRetained::as_ptr(&i).as_ptr() as *const AnyObject))) }; }
            if !w.panel.isVisible() { w.panel.orderFrontRegardless(); }
        });
    }
    if let Some(p) = page { dress_page(mtm, &p); }
    CATransaction::commit();
}
/// The drawn pixels as a picture for the screen, without copying them.
fn image(f: &Frame) -> Option<CFRetained<CGImage>> {
    unsafe extern "C-unwind" fn done(pixels: *mut c_void, _: std::ptr::NonNull<c_void>, _: usize) { drop(Arc::from_raw(pixels as *const Vec<u8>)); }
    let (w, h) = (f.part.2 as usize, f.part.3 as usize);
    if w == 0 || h == 0 || f.bgra.len() < w * h * 4 { return None; }
    let keep = Arc::into_raw(f.bgra.clone());
    unsafe {
        let Some(data) = CGDataProvider::with_data(keep as *mut c_void, f.bgra.as_ptr().cast(), f.bgra.len(), Some(done)) else { drop(Arc::from_raw(keep)); return None };
        let space = CGColorSpace::with_name(Some(objc2_core_graphics::kCGColorSpaceSRGB))?;
        // BGRA in memory, alpha already multiplied in.
        let order = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
        CGImage::new(w, h, 8, 32, w * 4, Some(&space), order, Some(&data), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault)
    }
}

// ---------------------------------------------------------------- the pointer and the keys
/// The pointer in the notch's pixels.
pub fn cursor() -> Option<(i32, i32)> {
    let s = PLACE.lock().ok().and_then(|p| *p).map_or(1.0, |p| p.scale);
    crate::platform::cursor_points().map(|(x, y)| ((x * s).round() as i32, (y * s).round() as i32))
}
/// Whether a button (0 left, 1 right, 2 middle) is held, or was pressed since the last look, however short.
pub fn pressed(button: usize) -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" { fn CGEventSourceCounterForEventType(state: i32, event: u32) -> u32; }
    static SEEN: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
    // kCGEventLeftMouseDown, kCGEventRightMouseDown, kCGEventOtherMouseDown, in what every app sees.
    let count = unsafe { CGEventSourceCounterForEventType(0, [1, 3, 25][button.min(2)]) };
    SEEN[button.min(2)].swap(count, Ordering::SeqCst) != count || crate::platform::mouse_down()[button.min(2)]
}
/// Whether something is drawn at this place (pixels, from the canvas' top left; pure; tested).
fn drawn_at(f: &Frame, x: i32, y: i32) -> bool {
    let (l, t, w, h) = f.part;
    let (x, y) = (x - l, y - t);
    f.alpha > 0.0 && x >= 0 && y >= 0 && x < w && y < h && f.bgra.get(((y * w + x) * 4 + 3) as usize).is_some_and(|a| *a > 0)
}
/// The pointer's place in the shown part (pixels), when it is on something the notch drew and the page does not cover it.
fn under_pointer() -> Option<(i32, i32)> {
    if THROUGH.load(Ordering::SeqCst) { return None; }
    let p = PLACE.lock().ok().and_then(|p| *p)?;
    let (cx, cy) = crate::platform::cursor_points()?;
    if over_page(cx, cy) { return None; }
    // The very edge of the display belongs to its first row.
    let (x, y) = ((cx * p.scale).floor() as i32 - p.x, ((cy * p.scale).floor() as i32 - p.y).max(0));
    let f = LAST.lock().ok()?;
    let f = f.as_ref().filter(|f| drawn_at(f, x, y))?;
    Some((x - f.part.0, y - f.part.1))
}
/// Two 16-bit numbers in one, as Windows sends a place.
fn packed((x, y): (i32, i32)) -> isize { ((x & 0xffff) | (y & 0xffff) << 16) as isize }
/// Follows the pointer: over what is drawn the window takes the mouse, elsewhere it lets it through.
fn watch_pointer() {
    let (mut on, mut at) = (false, (i32::MIN, 0));
    let mut near = false;
    loop {
        // Often enough that a click right after arriving is the notch's; seldom while the pointer is far away.
        std::thread::sleep(Duration::from_millis(if near { 12 } else { 40 }));
        near = PLACE.lock().ok().and_then(|p| *p).zip(crate::platform::cursor_points()).is_some_and(|(p, (x, y))| {
            let (l, t) = (p.x as f64 / p.scale, p.y as f64 / p.scale);
            x > l - 60.0 && x < l + p.w as f64 / p.scale + 60.0 && y > t - 60.0 && y < t + p.h as f64 / p.scale
        });
        // A button held since elsewhere (a window or a file being dragged): the notch does not get in its way.
        let here = if near && (on || crate::platform::mouse_down() == [false; 3]) { under_pointer() } else { None };
        if here.is_some() != on {
            on = here.is_some();
            later(move |_| with_window(|w| w.panel.setIgnoresMouseEvents(!on)));
            if !on { at = (i32::MIN, 0); pointer_shape(Shape::Arrow); post(WM_MOUSELEAVE, 0, 0); }
        }
        if let Some(p) = here.filter(|p| *p != at) { at = p; post(WM_MOUSEMOVE, 0, packed(p)); post(WM_SETCURSOR, 0, 0); }
    }
}
/// How often something was dragged so far (the drag pasteboard's own count), and whether what is on it now are files.
pub fn drag_count() -> isize { ask(|_| objc2_app_kit::NSPasteboard::pasteboardWithName(unsafe { objc2_app_kit::NSPasteboardNameDrag }).changeCount()).unwrap_or(0) }
pub fn drag_has_files() -> bool {
    ask(|_| {
        let board = objc2_app_kit::NSPasteboard::pasteboardWithName(unsafe { objc2_app_kit::NSPasteboardNameDrag });
        board.types().is_some_and(|t| t.containsObject(unsafe { objc2_app_kit::NSPasteboardTypeFileURL }))
    }).unwrap_or(false)
}
#[derive(Clone, Copy, PartialEq)]
pub enum Shape { Arrow, Hand, Text }
/// The pointer's look over the notch.
pub fn pointer_shape(s: Shape) {
    static NOW: AtomicU8 = AtomicU8::new(Shape::Arrow as u8);
    if NOW.swap(s as u8, Ordering::SeqCst) == s as u8 { return; }
    later(move |_| match s { Shape::Arrow => NSCursor::arrowCursor(), Shape::Hand => NSCursor::pointingHandCursor(), Shape::Text => NSCursor::IBeamCursor() }.set());
}
/// The keyboard types into the notch (a reply in a chat card); the app in front stays in front.
pub fn focus() {
    KEYS.store(true, Ordering::SeqCst);
    later(|_| with_window(|w| { w.panel.makeKeyWindow(); let me: &NSResponder = &w.view; w.panel.makeFirstResponder(Some(me)); }));
}
/// The reply is over: the keyboard goes back to the app in front (a panel gives it back when it goes; it is there again
/// before the screen is drawn).
pub fn release_keys() {
    if !KEYS.swap(false, Ordering::SeqCst) { return; }
    COMPOSING.store(0, Ordering::SeqCst);
    later(|_| with_window(|w| if w.panel.isKeyWindow() { w.panel.orderOut(None); w.panel.orderFrontRegardless(); }));
}
/// A short sound held in memory.
pub fn play(wav: &'static [u8]) {
    later(move |_| {
        let sound = NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(wav));
        if let Some(s) = &sound { s.play(); }
        // Kept until the next one: it would stop when dropped.
        SOUND.with(|slot| *slot.borrow_mut() = sound);
    });
}

// ---------------------------------------------------------------- the panel page
/// The page's window: left, top, width, height, and what of it shows (the notch's body from its top: left, right, bottom,
/// corner, and the wings beside its top), all in points.
#[derive(Clone, PartialEq)]
struct Page { window: tauri::WebviewWindow, place: [f64; 4], cut: Option<[f64; 5]> }
/// Where the page is while it shows.
static PAGE: Mutex<Option<([f64; 4], Option<[f64; 5]>)>> = Mutex::new(None);
static DIALOG: AtomicBool = AtomicBool::new(false);
fn ns(w: &tauri::WebviewWindow) -> Option<Retained<NSWindow>> { w.ns_window().ok().and_then(|n| unsafe { Retained::retain(n as *mut NSWindow) }) }
fn over_page(x: f64, y: f64) -> bool { PAGE.lock().is_ok_and(|p| p.is_some_and(|([l, t, w, h], _)| x >= l && x < l + w && y >= t && y < t + h)) }
/// A page window just built: on every Space, above the notch, without a frame.
pub fn page_built(window: &tauri::WebviewWindow) {
    let w = window.clone();
    later(move |_| { crate::platform::hide_frame(&w); if let Some(n) = ns(&w) { n.setLevel(if DIALOG.load(Ordering::SeqCst) { UNDER_DIALOG } else { LEVELS }.1); } });
}
/// Puts the page over the notch and cuts it to the notch's shape. Nothing happens when neither changed.
pub fn page_place(window: &tauri::WebviewWindow, place: [f64; 4], cut: Option<[f64; 5]>) {
    let Ok(mut now) = PAGE.lock() else { return };
    if *now == Some((place, cut)) { return; }
    *now = Some((place, cut));
    drop(now);
    let page = Page { window: window.clone(), place, cut };
    queue(|n| n.page = Some(page));
}
fn dress_page(mtm: MainThreadMarker, p: &Page) {
    let Some(n) = ns(&p.window) else { return };
    let [x, y, w, h] = p.place;
    let f = from_top(mtm, x, y, w, h);
    if n.frame() != f { n.setFrame_display(f, true); }
    let Some(view) = n.contentView() else { return };
    view.setWantsLayer(true);
    let Some(layer) = view.layer() else { return };
    let Some(cut) = p.cut else { unsafe { layer.setMask(None) }; return };
    let mask = CAShapeLayer::new();
    mask.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w, h)));
    // A view that counts from the top has its layer do so too.
    mask.setPath(Some(&cut_path(cut, (!view.isFlipped()).then_some(h))));
    mask.setFillColor(Some(&CGColor::new_srgb(0.0, 0.0, 0.0, 1.0)));
    unsafe { layer.setMask(Some(&mask)) };
}
/// The body's outline: it starts above the window, so only its bottom corners are round; the wings are squares beside its
/// top (the page draws their curve). `height`: of a window that counts from the bottom.
fn cut_path([l, r, b, corner, wing]: [f64; 5], height: Option<f64>) -> CFRetained<CGMutablePath> {
    let p = CGMutablePath::new();
    let none = std::ptr::null();
    let y = |v: f64| height.map_or(v, |h| h - v);
    let c = corner.min((r - l) / 2.0).max(0.0);
    unsafe {
        CGMutablePath::move_to_point(Some(&p), none, l, y(-c));
        CGMutablePath::add_line_to_point(Some(&p), none, r, y(-c));
        CGMutablePath::add_line_to_point(Some(&p), none, r, y(b - c));
        CGMutablePath::add_arc_to_point(Some(&p), none, r, y(b), r - c, y(b), c);
        CGMutablePath::add_line_to_point(Some(&p), none, l + c, y(b));
        CGMutablePath::add_arc_to_point(Some(&p), none, l, y(b), l, y(b - c), c);
        CGMutablePath::close_subpath(Some(&p));
        if wing > 0.0 { for x in [l - wing, r] {
            CGMutablePath::move_to_point(Some(&p), none, x, y(0.0));
            for (x, v) in [(x + wing, 0.0), (x + wing, wing), (x, wing)] { CGMutablePath::add_line_to_point(Some(&p), none, x, y(v)); }
            CGMutablePath::close_subpath(Some(&p));
        } }
    }
    p
}
/// Shows the page and gives it the keyboard, also while another app is active.
pub fn page_show(window: &tauri::WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
    crate::platform::show_on_top(window);
}
/// Hides the page. If it had the keyboard, the app that was in front before (`pid`) gets it back; not when another window
/// of Sora's (Settings) or another app was chosen meanwhile.
pub fn page_hide(window: &tauri::WebviewWindow, pid: isize) {
    if let Ok(mut p) = PAGE.lock() { *p = None; }
    if let Ok(mut n) = NEXT.lock() { n.page = None; }
    let w = window.clone();
    later(move |mtm| {
        let Some(n) = ns(&w) else { return };
        let had = n.isKeyWindow();
        n.orderOut(None);
        let app = NSApplication::sharedApplication(mtm);
        if !had || !app.isActive() || pid <= 0 { return; }
        let Some(other) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) else { return };
        // From macOS 14 the active app has to offer its place first.
        if app.respondsToSelector(objc2::sel!(yieldActivationToApplication:)) { app.yieldActivationToApplication(&other); }
        other.activateWithOptions(NSApplicationActivationOptions::empty());
    });
}
/// A small window of Sora's own over the notch and its page (a reminder, the teleprompter): on every Space, never in the way
/// of the app in front.
pub fn float(window: &tauri::WebviewWindow) {
    let w = window.clone();
    later(move |_| {
        let Some(n) = ns(&w) else { return };
        if n.level() == LEVELS.1 + 1 && n.isVisible() { return; }
        crate::platform::hide_frame(&w);
        n.setLevel(LEVELS.1 + 1);
        if n.isVisible() { n.orderFrontRegardless(); }
    });
}
/// Moves such a window to a place in the notch's pixels.
pub fn put(window: &tauri::WebviewWindow, (x, y): (i32, i32)) {
    let (w, k) = (window.clone(), top().map_or(1.0, |t| t.1));
    later(move |mtm| if let Some(n) = ns(&w) { let s = n.frame().size; let f = from_top(mtm, x as f64 / k, y as f64 / k, s.width, s.height); if n.frame() != f { n.setFrameOrigin(f.origin); } });
}
/// Where such a window is, in the notch's pixels.
pub fn place_of(window: &tauri::WebviewWindow) -> Option<(i32, i32)> {
    let (w, k) = (window.clone(), top().map_or(1.0, |t| t.1));
    ask(move |mtm| { let f = ns(&w)?.frame(); let height = NSScreen::screens(mtm).firstObject()?.frame().size.height; Some(((f.origin.x * k).round() as i32, ((height - f.origin.y - f.size.height) * k).round() as i32)) }).flatten()
}
/// Keeps the screen on for as long as it lives.
pub struct Awake(u32);
#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(kind: *const NSString, level: u32, name: *const NSString, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}
impl Awake {
    pub fn new() -> Self {
        let mut id = 0;
        // kIOPMAssertionLevelOn; a CFString is an NSString.
        unsafe { IOPMAssertionCreateWithName(ns_string!("PreventUserIdleDisplaySleep"), 255, ns_string!("Sora teleprompter"), &mut id) };
        Awake(id)
    }
}
impl Drop for Awake { fn drop(&mut self) { if self.0 != 0 { unsafe { IOPMAssertionRelease(self.0) }; } } }
/// A file dialog of Sora's opens or closes: the notch and its page go under it, and back over everything afterwards.
pub fn dialog(open: bool, page: Option<tauri::WebviewWindow>) {
    DIALOG.store(open, Ordering::SeqCst);
    let (notch, over) = if open { UNDER_DIALOG } else { LEVELS };
    later(move |_| { with_window(|w| w.panel.setLevel(notch)); if let Some(n) = page.as_ref().and_then(ns) { n.setLevel(over); } });
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_graphics::CGPath;
    #[test]
    fn the_pointer_touches_only_what_is_drawn() {
        // Two pixels of three drawn, at (10, 0) on the canvas.
        let f = Frame { part: (10, 0, 3, 1), bgra: Arc::new(vec![0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 1]), alpha: 1.0 };
        assert!(drawn_at(&f, 10, 0) && !drawn_at(&f, 11, 0) && drawn_at(&f, 12, 0));
        assert!(!drawn_at(&f, 13, 0) && !drawn_at(&f, 9, 0) && !drawn_at(&f, 10, 1) && !drawn_at(&f, 10, -1));
        assert!(!drawn_at(&Frame { alpha: 0.0, ..f }, 10, 0), "slid out of sight");
    }
    #[test]
    fn places_and_keys_as_windows_sends_them() {
        let l = packed((300, 70));
        assert_eq!(((l & 0xffff) as i16, ((l >> 16) & 0xffff) as i16), (300, 70));
        assert_eq!(key_of("insertNewline:"), Some((WM_KEYDOWN, 13)));
        assert_eq!(key_of("deleteBackward:"), Some((WM_CHAR, 8)));
        assert_eq!(key_of("noop:"), None);
    }
    #[test]
    fn the_page_is_cut_to_the_body_and_its_wings() {
        for height in [None, Some(200.0)] {
            let p = cut_path([20.0, 120.0, 90.0, 10.0, 8.0], height);
            let y = |v: f64| height.map_or(v, |h| h - v);
            let has = |x: f64, v: f64| unsafe { CGPath::contains_point(Some(&p), std::ptr::null(), CGPoint::new(x, y(v)), false) };
            assert!(has(70.0, 1.0) && has(70.0, 89.0) && has(21.0, 40.0), "the body");
            assert!(!has(21.0, 89.0) && !has(70.0, 91.0) && !has(130.0, 40.0), "round below, nothing outside");
            assert!(has(14.0, 4.0) && has(126.0, 4.0) && !has(14.0, 12.0), "the wings at the top only");
        }
    }
}
