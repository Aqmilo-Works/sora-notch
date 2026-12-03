//! What follows the pointer while files are dragged out of Sora: a small file card with the extension, and how many
//! files when more than one. Its own click-through window, so it shows over every app, Sora's panel included (the
//! shell's drag image only appears where the target draws it).
use windows::{core::{w, PCWSTR}, Win32::{Foundation::{COLORREF, HWND, POINT, RECT, SIZE}, Graphics::Gdi::*, UI::{HiDpi::GetDpiForSystem, WindowsAndMessaging::*}}};

/// The card as premultiplied BGRA: (width, height, pixels) at `k` times its 96-dpi size (pure but for GDI text). Two or
/// three files show as a small stack behind the front card; `locked` puts a lock on its corner.
pub(super) fn card(label: &str, count: usize, locked: bool, k: f32) -> (i32, i32, Vec<u8>) {
    let s = |v: f32| (v * k).round() as i32;
    let (w, h) = (s(68.0), s(86.0));
    let mut px = vec![0u8; (w * h * 4) as usize];
    // Rounded shapes with soft edges: coverage of a rounded box at each pixel centre.
    let mut fill = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32, rgb: [u8; 3]| {
        for y in 0..h {
            for x in 0..w {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let (dx, dy) = ((x0 + r - cx).max(cx - (x1 - r)).max(0.0), (y0 + r - cy).max(cy - (y1 - r)).max(0.0));
                let inside = cx >= x0 && cx <= x1 && cy >= y0 && cy <= y1;
                let a = if inside { (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) } else { 0.0 };
                if a <= 0.0 { continue; }
                let p = &mut px[((y * w + x) * 4) as usize..][..4];
                for (i, c) in [rgb[2], rgb[1], rgb[0], 255].into_iter().enumerate() { p[i] = (c as f32 * a + p[i] as f32 * (1.0 - a)).round() as u8; }
            }
        }
    };
    let mut shape = |x: f32, y: f32, wide: f32, tall: f32, r: f32, rgb: [u8; 3]| fill(x * k, y * k, (x + wide) * k, (y + tall) * k, r * k, rgb);
    // The cards behind peek out up and to the right, each a shade darker; a dark rim keeps the edges apart.
    for layer in (1..count.min(3)).rev() {
        let (x, y) = (layer as f32 * 4.5, 10.0 - layer as f32 * 4.5);
        shape(x - 1.0, y - 1.0, 58.0, 72.0, 12.0, [40, 40, 44]);
        shape(x, y, 56.0, 70.0, 11.0, if layer == 1 { [190, 190, 196] } else { [140, 140, 148] });
    }
    if count > 1 { shape(-1.0, 9.0, 58.0, 72.0, 12.0, [40, 40, 44]); }
    shape(0.0, 10.0, 56.0, 70.0, 11.0, [242, 242, 243]);
    if count > 3 { shape(44.0, 0.0, 22.0, 22.0, 11.0, [79, 157, 255]); }
    if locked {
        shape(41.0, 60.0, 24.0, 24.0, 12.0, [79, 157, 255]);
        shape(48.5, 65.0, 9.0, 11.0, 4.5, [255, 255, 255]);
        shape(50.5, 67.0, 5.0, 9.0, 2.5, [79, 157, 255]);
        shape(47.0, 71.0, 12.0, 8.5, 2.0, [255, 255, 255]);
    }
    text(&mut px, w, h, label, RECT { left: 0, top: s(48.0), right: s(56.0), bottom: s(72.0) }, s(13.0), [23, 23, 26]);
    // More than the stack can show: say how many.
    if count > 3 { text(&mut px, w, h, &count.min(99).to_string(), RECT { left: s(44.0), top: 0, right: s(66.0), bottom: s(22.0) }, s(11.0), [255, 255, 255]); }
    (w, h, px)
}
/// A ZIP whose files need a password.
fn locked_zip(path: &str) -> bool {
    // Not on a network share: opening a slow one would hold up the start of the drag.
    if path.starts_with(r"\\") || !path.to_ascii_lowercase().ends_with(".zip") { return false; }
    let Ok(file) = std::fs::File::open(path) else { return false };
    let Ok(mut zip) = zip::ZipArchive::new(std::io::BufReader::new(file)) else { return false };
    (0..zip.len().min(32)).any(|i| zip.by_index_raw(i).is_ok_and(|entry| entry.encrypted()))
}
/// Draws `label` centred in `area` over opaque pixels: GDI leaves alpha alone, so it is blended through a mask.
fn text(px: &mut [u8], w: i32, h: i32, label: &str, mut area: RECT, size: i32, rgb: [u8; 3]) {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(mask) = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { let _ = DeleteDC(dc); return };
        let old = SelectObject(dc, mask);
        let font = CreateFontW(-size, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET.0 as u32, OUT_DEFAULT_PRECIS.0 as u32, CLIP_DEFAULT_PRECIS.0 as u32, ANTIALIASED_QUALITY.0 as u32, 0, w!("Segoe UI"));
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00ff_ffff));
        let mut wide: Vec<u16> = label.encode_utf16().collect();
        DrawTextW(dc, &mut wide, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        let _ = GdiFlush();
        let drawn = std::slice::from_raw_parts(bits as *const u8, px.len());
        for (p, m) in px.chunks_exact_mut(4).zip(drawn.chunks_exact(4)) {
            let a = m[1] as f32 / 255.0;
            if a > 0.0 { for (i, c) in [rgb[2], rgb[1], rgb[0]].into_iter().enumerate() { p[i] = (c as f32 * a + p[i] as f32 * (1.0 - a)).round() as u8; } }
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old);
        let _ = DeleteObject(font);
        let _ = DeleteObject(mask);
        let _ = DeleteDC(dc);
    }
}
/// The label and count for the dragged paths (pure; tested).
pub(super) fn label_of(paths: &[String]) -> (String, usize) {
    let first = paths.first().map(std::path::Path::new);
    let ext = first.and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_uppercase()).filter(|e| e.chars().count() <= 5);
    let label = ext.unwrap_or_else(|| if first.is_some_and(|p| p.is_dir()) { "DIR".into() } else { "FILE".into() });
    (label, paths.len())
}

pub(super) struct Ghost(HWND);
impl Ghost {
    pub(super) fn new(paths: &[String]) -> Option<Ghost> {
        unsafe {
            let (label, count) = label_of(paths);
            let locked = paths.first().is_some_and(|p| locked_zip(p));
            let (w, h, px) = card(&label, count, locked, (GetDpiForSystem() as f32 / 96.0).max(1.0));
            let ghost = Ghost(CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), PCWSTR::null(), WS_POPUP, 0, 0, w, h, None, None, None, None).ok()?);
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(screen);
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0);
            if let Ok(bitmap) = bitmap {
                std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
                let old = SelectObject(dc, bitmap);
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 235, AlphaFormat: AC_SRC_ALPHA as u8 };
                let _ = UpdateLayeredWindow(ghost.0, screen, None, Some(&SIZE { cx: w, cy: h }), dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                SelectObject(dc, old);
                let _ = DeleteObject(bitmap);
            }
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            ghost.follow();
            let _ = ShowWindow(ghost.0, SW_SHOWNOACTIVATE);
            Some(ghost)
        }
    }
    /// Just below and right of the pointer, so it never hides what is pointed at.
    pub(super) fn follow(&self) {
        unsafe {
            let mut p = POINT::default();
            if GetCursorPos(&mut p).is_ok() { let _ = SetWindowPos(self.0, HWND_TOPMOST, p.x + 14, p.y + 10, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE); }
        }
    }
}
impl Drop for Ghost { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.0); } } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_names_the_files_and_is_clear_around_its_corners() {
        let paths = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(label_of(&paths(&[r"C:\x\Weekly sync.zip"])), ("ZIP".into(), 1));
        assert_eq!(label_of(&paths(&[r"C:\x\a.m4a", r"C:\x\b.pdf"])), ("M4A".into(), 2));
        assert_eq!(label_of(&paths(&[r"C:\x\noext"])), ("FILE".into(), 1));
        let (w, h, px) = card("ZIP", 3, true, 2.0);
        assert_eq!(px.len(), (w * h * 4) as usize);
        let at = |px: &[u8], x: i32, y: i32| px[((y * w + x) * 4) as usize..][..4].to_vec();
        assert_eq!(at(&px, 0, h - 1)[3], 0, "a rounded corner is clear");
        assert_eq!(at(&px, 40, 70), [243, 242, 242, 255], "the paper");
        assert!((96..144).flat_map(|y| (0..112).map(move |x| (x, y))).any(|(x, y)| at(&px, x, y)[0] < 120 && at(&px, x, y)[3] == 255), "the extension is written");
        assert_eq!(at(&px, 117, 80), [196, 190, 190, 255], "the second card peeks out");
        assert_eq!(at(&px, 106, 124), [255, 157, 79, 255], "the lock's blue disc");
        let one = card("PDF", 1, false, 2.0).2;
        assert_eq!(at(&one, 117, 80)[3], 0, "one file, no stack");
        assert_eq!(at(&one, 106, 124)[3], 255);
        // Only a password-protected ZIP earns the lock.
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str, password: Option<&str>| {
            let path = dir.path().join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            let mut options = zip::write::SimpleFileOptions::default();
            if let Some(p) = password { options = options.with_aes_encryption(zip::AesMode::Aes256, p); }
            z.start_file("a.txt", options).unwrap();
            std::io::Write::write_all(&mut z, b"hello").unwrap();
            z.finish().unwrap();
            path.to_string_lossy().to_string()
        };
        assert!(locked_zip(&make("locked.zip", Some("correct horse"))));
        assert!(!locked_zip(&make("open.zip", None)));
        assert!(!locked_zip(r"C:\no\such.zip") && !locked_zip(r"C:\x\a.pdf"));
        if let Some(out) = std::env::var_os("SORA_GHOST_DIR") {
            for (name, label, count, locked) in [("zip", "ZIP", 1, true), ("two", "M4A", 2, false), ("three", "M4A", 3, false)] {
                std::fs::write(std::path::Path::new(&out).join(format!("{name}.bgra")), card(label, count, locked, 2.0).2).unwrap();
            }
        }
    }
}
