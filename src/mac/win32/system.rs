//! The notch's own thread on a Mac: its messages and timers (as a Windows message queue has them), and the few things it
//! asks the system, which ../shell.rs answers.
use std::{collections::VecDeque, sync::{Condvar, Mutex, OnceLock}, time::{Duration, Instant}};
use super::{core::Result, BOOL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use crate::shell;

struct Timer { id: usize, every: Duration, due: Instant }
#[derive(Default)]
struct Queue { messages: VecDeque<(u32, WPARAM, LPARAM)>, timers: Vec<Timer> }
static QUEUE: Mutex<Queue> = Mutex::new(Queue { messages: VecDeque::new(), timers: Vec::new() });
static NEWS: Condvar = Condvar::new();
type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;
static PROC: OnceLock<Proc> = OnceLock::new();
/// Who takes the messages (a window class' procedure).
pub fn listen(f: Proc) { let _ = PROC.set(f); }

/// Waits for the screen's next frame, about: the notch moves at the display's rate, at most 120 times a second.
pub fn DwmFlush() -> Result<()> {
    thread_local! { static NEXT: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) }; }
    let frame = Duration::from_secs_f64(1.0 / shell::refresh_rate().clamp(30.0, 120.0));
    let now = Instant::now();
    // Behind by more than a frame: start again from now instead of rushing through the missed ones.
    let at = NEXT.get().filter(|t| *t + frame > now).unwrap_or(now);
    std::thread::sleep(at.saturating_duration_since(now));
    NEXT.set(Some(at.max(now) + frame));
    Ok(())
}
/// A short sound held in memory, played without waiting.
pub fn play_wav(bytes: &'static [u8]) { shell::play(bytes); }

pub mod messages {
    use super::*;
    use super::super::core::PCWSTR;
    pub const WM_NULL: u32 = 0;
    pub const WM_CLOSE: u32 = 0x10;
    pub const WM_QUIT: u32 = 0x12;
    pub const WM_ENDSESSION: u32 = 0x16;
    pub const WM_SETTINGCHANGE: u32 = 0x1A;
    pub const WM_SETCURSOR: u32 = 0x20;
    pub const WM_KEYDOWN: u32 = 0x100;
    pub const WM_CHAR: u32 = 0x102;
    pub const WM_TIMER: u32 = 0x113;
    pub const WM_MOUSEMOVE: u32 = 0x200;
    pub const WM_LBUTTONDOWN: u32 = 0x201;
    pub const WM_LBUTTONUP: u32 = 0x202;
    pub const WM_DPICHANGED: u32 = 0x2E0;
    pub const WM_APP: u32 = 0x8000;
    #[derive(Clone, Copy, Default)]
    pub struct MSG { pub message: u32, pub wParam: WPARAM, pub lParam: LPARAM }
    pub struct PEEK_MESSAGE_REMOVE_TYPE;
    pub const PM_REMOVE: PEEK_MESSAGE_REMOVE_TYPE = PEEK_MESSAGE_REMOVE_TYPE;
    pub unsafe fn PostMessageW(_: HWND, message: u32, w: WPARAM, l: LPARAM) -> Result<()> {
        if let Ok(mut q) = QUEUE.lock() {
            // Pointer moves that nobody has read yet are one move, to the last place (as Windows makes them).
            if message == WM_MOUSEMOVE { q.messages.retain(|m| m.0 != WM_MOUSEMOVE); }
            q.messages.push_back((message, w, l));
        }
        NEWS.notify_all();
        Ok(())
    }
    /// The next message, or a timer whose time has come; waits for one when asked to.
    fn next(wait: bool) -> Option<MSG> {
        let mut q = QUEUE.lock().ok()?;
        loop {
            if let Some((message, wParam, lParam)) = q.messages.pop_front() { return Some(MSG { message, wParam, lParam }); }
            let now = Instant::now();
            if let Some(t) = q.timers.iter_mut().filter(|t| t.due <= now).min_by_key(|t| t.due) { t.due = now + t.every; return Some(MSG { message: WM_TIMER, wParam: WPARAM(t.id), lParam: LPARAM(0) }); }
            if !wait { return None; }
            q = match q.timers.iter().map(|t| t.due).min() { Some(due) => NEWS.wait_timeout(q, due - now).ok()?.0, None => NEWS.wait(q).ok()? };
        }
    }
    pub unsafe fn PeekMessageW(m: &mut MSG, _: Option<HWND>, _: u32, _: u32, _: PEEK_MESSAGE_REMOVE_TYPE) -> BOOL { match next(false) { Some(n) => { *m = n; BOOL(1) } None => BOOL(0) } }
    pub unsafe fn GetMessageW(m: &mut MSG, _: Option<HWND>, _: u32, _: u32) -> BOOL { match next(true) { Some(n) => { *m = n; BOOL((n.message != WM_QUIT) as i32) } None => BOOL(0) } }
    pub unsafe fn TranslateMessage(_: &MSG) -> BOOL { BOOL(0) }
    pub unsafe fn DispatchMessageW(m: &MSG) -> LRESULT { PROC.get().map_or(LRESULT(0), |f| f(shell::HANDLE, m.message, m.wParam, m.lParam)) }
    pub unsafe fn DefWindowProcW(_: HWND, message: u32, _: WPARAM, _: LPARAM) -> LRESULT { if message == WM_SETCURSOR { shell::pointer_shape(shell::Shape::Arrow); } LRESULT(0) }
    /// Comes again every `ms` until KillTimer; the same id starts over.
    pub unsafe fn SetTimer(_: HWND, id: usize, ms: u32, _: Option<()>) -> usize {
        let every = Duration::from_millis(ms.max(10) as u64);
        if let Ok(mut q) = QUEUE.lock() { q.timers.retain(|t| t.id != id); q.timers.push(Timer { id, every, due: Instant::now() + every }); }
        id
    }
    pub unsafe fn KillTimer(_: HWND, id: usize) -> Result<()> { if let Ok(mut q) = QUEUE.lock() { q.timers.retain(|t| t.id != id); } Ok(()) }

    #[derive(Clone, Copy, Default)]
    pub struct HCURSOR(usize);
    pub const IDC_ARROW: PCWSTR = PCWSTR(32512 as _);
    pub const IDC_IBEAM: PCWSTR = PCWSTR(32513 as _);
    pub const IDC_HAND: PCWSTR = PCWSTR(32649 as _);
    pub unsafe fn LoadCursorW(_: Option<()>, name: PCWSTR) -> Result<HCURSOR> { Ok(HCURSOR(name.0 as usize)) }
    pub unsafe fn SetCursor(c: HCURSOR) -> HCURSOR { shell::pointer_shape(match c.0 { 32649 => shell::Shape::Hand, 32513 => shell::Shape::Text, _ => shell::Shape::Arrow }); c }
    pub unsafe fn GetCursorPos(p: &mut POINT) -> Result<()> { let (x, y) = shell::cursor().ok_or(super::super::core::Error("no pointer"))?; *p = POINT { x, y }; Ok(()) }
    /// The app in front, by its process id.
    pub unsafe fn GetForegroundWindow() -> HWND { HWND(shell::front() as usize as _) }
    /// Nothing to do: the panel page takes the keyboard itself (shell::page_show), and gives it back (page_hide).
    pub unsafe fn SetForegroundWindow(_: HWND) -> BOOL { BOOL(1) }
}
pub mod keys {
    use super::*;
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct VIRTUAL_KEY(pub u16);
    macro_rules! keys { ($($k:ident = $n:expr),* $(,)?) => { $(pub const $k: VIRTUAL_KEY = VIRTUAL_KEY($n);)* } }
    keys! { VK_LBUTTON = 1, VK_RBUTTON = 2, VK_MBUTTON = 4, VK_RETURN = 0x0D, VK_CONTROL = 0x11, VK_ESCAPE = 0x1B, VK_END = 0x23, VK_HOME = 0x24, VK_LEFT = 0x25, VK_RIGHT = 0x27, VK_DELETE = 0x2E }
    /// Below 0 while a mouse button is held, or was pressed since the last look (a quick tap between two looks counts).
    pub unsafe fn GetAsyncKeyState(vk: i32) -> i16 { if shell::pressed(match vk { 1 => 0, 2 => 1, _ => 2 }) { i16::MIN } else { 0 } }
    /// Asked only for Ctrl with a V: the shell sends that key for ⌘V alone, so it is always held.
    pub unsafe fn GetKeyState(_: i32) -> i16 { i16::MIN }
    /// The keyboard types into the notch now.
    pub unsafe fn SetFocus(h: HWND) -> Result<HWND> { shell::focus(); Ok(h) }
}

#[cfg(test)]
mod tests {
    use super::{keys::*, messages::*, *};
    #[test]
    fn messages_come_in_order_and_timers_after_them() { unsafe {
        let h = shell::HANDLE;
        SetTimer(h, 7, 10, None);
        for (m, w) in [(WM_APP + 1, 1), (WM_MOUSEMOVE, 0), (WM_MOUSEMOVE, 0), (WM_APP + 2, 2)] { PostMessageW(h, m, WPARAM(w), LPARAM(w as isize)).unwrap(); }
        std::thread::sleep(Duration::from_millis(30));
        let mut m = MSG::default();
        let mut seen = Vec::new();
        for _ in 0..5 { assert!(GetMessageW(&mut m, None, 0, 0).as_bool()); seen.push((m.message, m.wParam.0)); }
        // The two moves are one; the timer comes once nothing else waits, and again after its time.
        assert_eq!(seen, [(WM_APP + 1, 1), (WM_MOUSEMOVE, 0), (WM_APP + 2, 2), (WM_TIMER, 7), (WM_TIMER, 7)]);
        KillTimer(h, 7).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        assert!(!PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool());
        assert_eq!(VK_ESCAPE, VIRTUAL_KEY(27));
    } }
}
