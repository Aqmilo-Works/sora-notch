//! The teleprompter window under the camera (`ui/prompter-overlay.html`) and the keys that steer it from any app.
//! The Meeting panel (`ui/prompter.js`) opens the window when the script starts reading and closes it when
//! reading stops; the two talk through the `prompter-state` and `prompter-cmd` events, so the script never passes
//! through Rust. The window is content-protected (Windows: SetWindowDisplayAffinity, excluded from capture), so Zoom,
//! Meet, Teams, OBS and screenshots do not get it; you still see it.
use std::sync::Mutex;
#[cfg(win)]
use tauri::PhysicalPosition;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "prompter";
/// Window size (dip) for the text sizes S, M, L of the panel: the dock the page draws fills it.
const DOCK: [(f64, f64); 3] = [(420.0, 224.0), (480.0, 254.0), (560.0, 284.0)];
/// The gap (dip) between the notch and the dock, as a notification has (notices.rs NOTICE_GAP).
const GAP: f64 = 6.0;
/// Without the native notch the dock starts this far (dip) below the top of the screen.
const TOP: f64 = 34.0;
/// Where the dock was placed, and where it was dragged to (kept while Sora runs; a double click puts it back).
static PLACED: Mutex<Option<(i32, i32)>> = Mutex::new(None);
static MOVED: Mutex<Option<(i32, i32)>> = Mutex::new(None);

/// Right under the notch as it is now (mini notch, open panel or floating capsule); while the notch is hidden, under where the
/// top bump is (bump on or off); else at the top middle of the screen. Physical px.
fn home(app: &AppHandle, window: &tauri::WebviewWindow, width_dip: f64) -> Result<(i32, i32), String> {
    let index = app.state::<crate::WindowState>().0.lock().map_err(crate::err)?.monitor;
    let monitor = window.available_monitors().map_err(crate::err)?.get(index).cloned()
        .or(window.primary_monitor().map_err(crate::err)?).ok_or("Monitor not found")?;
    #[cfg(win)]
    let scale = monitor.scale_factor();
    // On a Mac the display the notch is on (the other one may have another scale).
    #[cfg(not(win))]
    let scale = crate::shell::top().map_or(monitor.scale_factor(), |t| t.1);
    let width = (width_dip * scale).round() as i32;
    // Sliding away, the notch rises past the top bump: the dock rises with it only that far.
    let notch = match (crate::notch_ui::notch_geometry(), crate::notch_ui::bump_geometry()) {
        (Some(now), Some(bump)) if bump.1 > now.1 => Some(bump),
        (now, bump) => now.or(bump),
    };
    Ok(match (crate::notch_ui::enabled(), crate::notch_ui::capsule_rect(), notch) {
        (true, _, Some((cx, bottom))) => (cx - width / 2, bottom + (GAP * scale).round() as i32),
        (true, Some((cx, cy, cw, ch)), None) => (cx + cw / 2 - width / 2, cy + ch + (GAP * scale).round() as i32),
        _ => (monitor.position().x + (monitor.size().width as i32 - width) / 2,
              monitor.position().y + crate::platform::top_inset(&monitor) + (TOP * scale).round() as i32),
    })
}
/// Where the dock's window is, and moving it (physical px; on a Mac the notch's, whatever display the window was on).
#[cfg(win)]
fn at(window: &tauri::WebviewWindow) -> Result<(i32, i32), String> { window.outer_position().map(|p| (p.x, p.y)).map_err(crate::err) }
#[cfg(not(win))]
fn at(window: &tauri::WebviewWindow) -> Result<(i32, i32), String> { crate::shell::place_of(window).ok_or("The teleprompter is closed".into()) }
#[cfg(win)]
fn put(window: &tauri::WebviewWindow, to: (i32, i32)) -> Result<(), String> { window.set_position(PhysicalPosition::new(to.0, to.1)).map_err(crate::err) }
#[cfg(not(win))]
fn put(window: &tauri::WebviewWindow, to: (i32, i32)) -> Result<(), String> { crate::shell::put(window, to); Ok(()) }

/// Open (or resize) the window for text size `size` (0..=2), or close it. Closing remembers where it was dragged to.
// async: building a webview from a sync command (run on the main thread) hangs on Windows.
#[tauri::command]
pub async fn prompter_overlay(app: AppHandle, on: bool, size: Option<usize>) -> Result<(), String> {
    let existing = app.get_webview_window(LABEL);
    if !on {
        if let Some(window) = existing {
            let mut moved = MOVED.lock().map_err(crate::err)?;
            if moved.is_some() { if let Ok(at) = at(&window) { *moved = Some(at); } }
            window.destroy().map_err(crate::err)?;
        }
        return Ok(());
    }
    let (w, h) = DOCK[size.unwrap_or(1).min(2)];
    let window = match existing {
        Some(window) => { window.set_size(LogicalSize::new(w, h)).map_err(crate::err)?; window }
        None => WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("prompter-overlay.html".into()))
            .title("Sora teleprompter").inner_size(w, h).decorations(false).shadow(false).transparent(true).content_protected(std::env::var_os("SORA_PROMPTER_VISIBLE").is_none())
            .skip_taskbar(true).always_on_top(true).resizable(false).focused(false).focusable(false).accept_first_mouse(true).visible(false)
            .build().map_err(crate::err)?,
    };
    let to = match *MOVED.lock().map_err(crate::err)? { Some(at) => at, None => home(&app, &window, w)? };
    put(&window, to)?;
    *PLACED.lock().map_err(crate::err)? = Some(to);
    window.show().map_err(crate::err)?;
    crate::platform::show_on_top(&window);
    follow(app);
    Ok(())
}

/// Keep the dock under the notch while it opens, closes or moves; once it is dragged somewhere else it stays there.
fn follow(app: AppHandle) {
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if RUNNING.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }
    std::thread::spawn(move || {
        let mut tick = 0u32;
        while let Some(window) = app.get_webview_window(LABEL) {
            std::thread::sleep(std::time::Duration::from_millis(16));
            // The closed panel's window still covers the top of the screen; keep the dock above it so it takes clicks.
            tick = tick.wrapping_add(1);
            if tick % 15 == 1 { raise(&window); }
            let placed = PLACED.lock().ok().and_then(|p| *p);
            if MOVED.lock().ok().and_then(|m| *m).is_some() {
                // A press on the dock starts a drag: one let go where the dock was placed was only a click, so it keeps following.
                if mouse_down() { continue; }
                match at(&window) { Ok(p) if Some(p) == placed => { if let Ok(mut m) = MOVED.lock() { *m = None; } } _ => continue }
            }
            let (Ok(size), Ok(scale)) = (window.outer_size(), window.scale_factor()) else { break };
            let Ok(to) = home(&app, &window, size.width as f64 / scale) else { continue };
            if Some(to) != placed {
                if let Ok(mut p) = PLACED.lock() { *p = Some(to); }
                let _ = put(&window, to);
            }
        }
        RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

#[cfg(win)]
fn raise(window: &tauri::WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    if let Ok(h) = window.hwnd() { unsafe { let _ = SetWindowPos(windows::Win32::Foundation::HWND(h.0 as _), HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } }
}
#[cfg(not(win))]
fn raise(window: &tauri::WebviewWindow) { crate::shell::float(window); }

/// The main mouse button is held (as drag_out.rs reads it, swapped buttons included).
#[cfg(win)]
fn mouse_down() -> bool {
    use windows::Win32::UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON}, WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON}};
    unsafe { let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON }; GetAsyncKeyState(key.0 as i32) < 0 }
}
#[cfg(not(win))]
fn mouse_down() -> bool { crate::platform::mouse_down()[0] }

/// The page starts a drag: from now on the dock stays where it is put (closing remembers the spot), unless the press was
/// only a click (follow sees it let go where it was).
#[tauri::command]
pub fn prompter_dragged(app: AppHandle) -> Result<(), String> {
    let Some(window) = app.get_webview_window(LABEL) else { return Ok(()) };
    *MOVED.lock().map_err(crate::err)? = Some(at(&window)?);
    Ok(())
}

/// Put the dragged dock back under the notch (a double click on it).
#[tauri::command]
pub async fn prompter_home(app: AppHandle) -> Result<(), String> {
    *MOVED.lock().map_err(crate::err)? = None;
    let Some(window) = app.get_webview_window(LABEL) else { return Ok(()) };
    let width = window.outer_size().map_err(crate::err)?.width as f64 / window.scale_factor().map_err(crate::err)?;
    let to = home(&app, &window, width)?;
    *PLACED.lock().map_err(crate::err)? = Some(to);
    put(&window, to)
}

/// The keys that steer reading from any app (Ctrl+Alt, then the key), registered only while reading.
pub const KEYS: [(&str, u32); 8] = [("toggle", 0x50), ("back", 0x26), ("forward", 0x28), ("prev", 0x25), ("next", 0x27), ("faster", 0xBB), ("slower", 0xBD), ("close", 0x48)];
/// The thread that listens for them (on a Mac a number of its own, a new one each time).
static KEY_THREAD: Mutex<Option<u32>> = Mutex::new(None);
/// A script is being read (its keys are on). The panel page runs it, so the notch must not suspend or drop that page:
/// the dock's buttons and the keys would reach a page that no longer runs.
pub fn reading() -> bool { KEY_THREAD.lock().is_ok_and(|k| k.is_some()) }

#[tauri::command]
pub fn prompter_keys(app: AppHandle, on: bool) -> Result<(), String> {
    #[cfg(win)]
    {
        use windows::Win32::{Foundation::{LPARAM, WPARAM}, System::{Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED}, Threading::GetCurrentThreadId},
            UI::{Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT},
                 WindowsAndMessaging::{GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT}}};
        let mut current = KEY_THREAD.lock().map_err(crate::err)?;
        if let Some(id) = current.take() { unsafe { let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)); } }
        if !on { return Ok(()); }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let _ = tx.send(GetCurrentThreadId());
            // The screen stays awake while a script is read (the thread lives exactly as long as the reading).
            SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED);
            // A key another app holds is skipped; the others still work.
            for (i, (_, vk)) in KEYS.iter().enumerate() { let _ = RegisterHotKey(None, i as i32 + 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, *vk); }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_HOTKEY {
                    if let Some((cmd, _)) = KEYS.get(msg.wParam.0.wrapping_sub(1)) { let _ = app.emit("prompter-cmd", serde_json::json!({"cmd": cmd})); }
                }
            }
            for i in 0..KEYS.len() { let _ = UnregisterHotKey(None, i as i32 + 1); }
            SetThreadExecutionState(ES_CONTINUOUS);
        });
        *current = rx.recv_timeout(std::time::Duration::from_secs(2)).ok();
        Ok(())
    }
    #[cfg(not(win))]
    {
        // After the notch's own shortcut (1 and 2).
        const FIRST: u32 = 10;
        static ROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        // One listener at a time takes the keys or gives them back.
        static CHANGE: Mutex<()> = Mutex::new(());
        let round = ROUND.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        *KEY_THREAD.lock().map_err(crate::err)? = on.then_some(round);
        if !on { return Ok(()); }
        std::thread::spawn(move || {
            // The screen stays awake while a script is read.
            let _awake = crate::shell::Awake::new();
            // A key macOS will not give is skipped; the others still work. Ctrl (2) and Alt (1): Control and Option.
            { let _one = CHANGE.lock(); for (i, (_, vk)) in KEYS.iter().enumerate() { if let Some(key) = crate::hotkeys::key_code(*vk) { crate::hotkeys::register(FIRST + i as u32, 2 | 1, key); } } }
            let current = || KEY_THREAD.lock().is_ok_and(|k| *k == Some(round));
            while current() {
                std::thread::sleep(std::time::Duration::from_millis(30));
                for (i, (cmd, _)) in KEYS.iter().enumerate() { for _ in 0..crate::hotkeys::take(FIRST + i as u32) { let _ = app.emit("prompter-cmd", serde_json::json!({"cmd": cmd})); } }
            }
            // Unless a newer listener has them now.
            let _one = CHANGE.lock();
            if KEY_THREAD.lock().is_ok_and(|k| k.is_none()) { for i in 0..KEYS.len() { crate::hotkeys::unregister(FIRST + i as u32); } }
        });
        Ok(())
    }
}

/// What the script can be read from.
const TYPES: [&str; 8] = ["docx", "pdf", "txt", "md", "markdown", "text", "srt", "vtt"];

/// The system's file dialog for the script (None when it is closed). Sora's own dialog, so the panel stays open behind it.
#[tauri::command]
pub async fn prompter_pick() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let _aside = crate::Aside::new();
        rfd::FileDialog::new().set_title("Import a script").add_filter("Word, PDF or text", &TYPES).pick_file().map(|p| p.to_string_lossy().into_owned())
    }).await.map_err(crate::err)
}

/// The text of a picked or dropped file. A PDF is read by text recognition, so it takes a moment.
#[tauri::command]
pub async fn prompter_import(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || read(std::path::Path::new(&path))).await.map_err(crate::err)?
}

fn read(path: &std::path::Path) -> Result<String, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !TYPES.contains(&ext.as_str()) { return Err("Use a Word, PDF, text or Markdown file".into()); }
    let office = ext == "docx" || ext == "pdf";
    let size = std::fs::metadata(path).map_err(crate::err)?.len();
    if size > if office { 25 << 20 } else { 2_000_000 } { return Err("That file is too large".into()); }
    Ok(match ext.as_str() {
        // A PDF's lines are where the page wraps them; a Word file's lines are its paragraphs.
        "pdf" => tidy(&crate::convert::script_text(path)?, true),
        "docx" => tidy(&crate::convert::script_text(path)?, false),
        _ => String::from_utf8_lossy(&std::fs::read(path).map_err(crate::err)?).trim_start_matches('\u{feff}').replace("\r\n", "\n").trim().to_string(),
    })
}

/// Makes a document read like a script: odd characters and list marks go, and paragraphs are set apart by one empty line.
/// `wrapped` (a PDF): page numbers and running headers go, and lines cut by the page are joined back into paragraphs.
fn tidy(text: &str, wrapped: bool) -> String {
    let lines: Vec<String> = text.lines().map(|line| {
        let mut clean = String::new();
        for c in line.chars() {
            match c {
                '\u{fb00}' => clean.push_str("ff"), '\u{fb01}' => clean.push_str("fi"), '\u{fb02}' => clean.push_str("fl"),
                '\u{fb03}' => clean.push_str("ffi"), '\u{fb04}' => clean.push_str("ffl"),
                '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{feff}' | '\u{fffc}' | '\u{fffd}' | '\u{e000}'..='\u{f8ff}' => {}
                c if c.is_whitespace() || c.is_control() => clean.push(' '),
                c => clean.push(c),
            }
        }
        let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        clean.trim_start_matches(['•', '▪', '●', '◦', '‣', '■', '□', '➢', '❖']).trim_start().to_string()
    }).collect();
    if !wrapped { return lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n\n"); }
    let mut seen = std::collections::HashMap::new();
    for line in &lines { *seen.entry(line.as_str()).or_insert(0) += 1; }
    let page_number = |line: &str| {
        let low = line.to_lowercase();
        low.chars().any(|c| c.is_ascii_digit()) && low.split(|c: char| !c.is_alphanumeric()).all(|w| matches!(w, "" | "page" | "halaman" | "hal" | "of" | "dari") || (w.len() <= 4 && w.chars().all(|c| c.is_ascii_digit())))
    };
    let kept: Vec<&str> = lines.iter().map(String::as_str)
        .filter(|l| l.is_empty() || (!page_number(l) && !(seen[l] >= 3 && l.chars().count() < 60))).collect();
    // The width of a full line: a line much shorter than it ends a paragraph or is a title.
    let mut widths: Vec<usize> = kept.iter().map(|l| l.chars().count()).filter(|&n| n > 0).collect();
    widths.sort_unstable();
    let full = widths.get(widths.len() * 9 / 10).copied().unwrap_or(0);
    let mut out: Vec<String> = Vec::new();
    let (mut open, mut last) = (false, 0usize);
    for line in kept {
        if line.is_empty() { open = false; continue; }
        let width = line.chars().count();
        let first = line.chars().next().unwrap_or(' ');
        match out.last_mut() {
            Some(paragraph) if open => {
                let ended = paragraph.ends_with(['.', '!', '?', ':', '"', '”']);
                if (ended && last * 4 < full * 3) || (last * 5 < full * 3 && !first.is_lowercase()) || first == '#' {
                    out.push(line.to_string());
                } else if paragraph.ends_with('-') && first.is_lowercase() {
                    paragraph.pop();
                    paragraph.push_str(line);
                } else {
                    paragraph.push(' ');
                    paragraph.push_str(line);
                }
            }
            _ => out.push(line.to_string()),
        }
        open = true;
        last = width;
    }
    out.join("\n\n")
}

#[cfg(test)]
mod import_tests {
    /// A PDF with one line of text comes back with its words (from its text, or by text recognition).
    #[cfg(win)]
    #[test]
    fn a_one_line_pdf_is_read() {
        use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};
        let mut pdf = Pdf::new();
        let (catalog, tree, page, font, content) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4), Ref::new(5));
        pdf.catalog(catalog).pages(tree);
        pdf.pages(tree).kids([page]).count(1);
        let mut p = pdf.page(page);
        p.media_box(Rect::new(0.0, 0.0, 595.0, 200.0)).parent(tree).contents(content);
        p.resources().fonts().pair(Name(b"F1"), font);
        p.finish();
        pdf.type1_font(font).base_font(Name(b"Helvetica"));
        let mut draw = Content::new();
        draw.begin_text().set_font(Name(b"F1"), 36.0).next_line(30.0, 100.0).show(Str(b"Hello teleprompter world")).end_text();
        pdf.stream(content, &draw.finish());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("script.pdf");
        std::fs::write(&path, pdf.finish()).unwrap();
        match crate::convert::script_text(&path) {
            Ok(text) => assert!(text.to_lowercase().contains("teleprompter"), "got: {text}"),
            Err(e) => assert!(e.contains("text recognition"), "unexpected: {e}"),
        }
    }

    /// A PDF is read from its own text, and comes out as paragraphs: wrapped lines joined, the page number gone.
    #[cfg(win)]
    #[test]
    fn a_pdf_comes_out_as_paragraphs() {
        use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};
        let mut pdf = Pdf::new();
        let (catalog, tree, page, font, content) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4), Ref::new(5));
        pdf.catalog(catalog).pages(tree);
        pdf.pages(tree).kids([page]).count(1);
        let mut p = pdf.page(page);
        p.media_box(Rect::new(0.0, 0.0, 595.0, 842.0)).parent(tree).contents(content);
        p.resources().fonts().pair(Name(b"F1"), font);
        p.finish();
        pdf.type1_font(font).base_font(Name(b"Helvetica"));
        let mut draw = Content::new();
        for (y, line) in [(780.0, "Opening remarks"), (740.0, "Good morning everyone and thank you for joining us to-"), (726.0, "day. We have a lot to cover, so let us begin with the"), (712.0, "plan for the release."), (680.0, "Then we look at the risks."), (40.0, "1")] {
            draw.begin_text().set_font(Name(b"F1"), 12.0).next_line(60.0, y).show(Str(line.as_bytes())).end_text();
        }
        pdf.stream(content, &draw.finish());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lines.pdf");
        std::fs::write(&path, pdf.finish()).unwrap();
        assert_eq!(super::read(&path).unwrap(), "Opening remarks\n\nGood morning everyone and thank you for joining us today. We have a lot to cover, so let us begin with the plan for the release.\n\nThen we look at the risks.");
    }

    #[test]
    fn a_word_file_gives_its_paragraphs_and_a_pdf_is_refused_when_it_is_not_one() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("script.docx");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(br#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t># Open</w:t></w:r></w:p><w:p><w:r><w:t>Hello </w:t></w:r><w:r><w:t>there.</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
        zip.finish().unwrap();
        assert_eq!(crate::convert::script_text(&path).unwrap().replace("\r\n", "\n").trim(), "# Open\nHello there.");
        let other = dir.path().join("script.png");
        std::fs::write(&other, b"x").unwrap();
        assert!(crate::convert::script_text(&other).is_err());
        assert!(super::read(&other).is_err());
        let note = dir.path().join("note.TXT");
        std::fs::write(&note, "\u{feff}One\r\nTwo\r\n").unwrap();
        assert_eq!(super::read(&note).unwrap(), "One\nTwo");
        assert_eq!(super::tidy("\u{2022} \u{fb01}rst\u{ad}  item\n\n\nSecond\tone", false), "first item\n\nSecond one");
    }
}
