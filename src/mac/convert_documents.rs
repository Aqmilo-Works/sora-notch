//! The macOS side of convert_documents (convert_documents.rs), its `os` module. Everything else there is shared.
//! PDF pages are drawn with CoreGraphics' own PDF renderer (what Preview uses), on white, then written as PNG.
#![allow(unused_imports)]
use super::*;
use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint { x: f64, y: f64 }
#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize { width: f64, height: f64 }
#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect { origin: CGPoint, size: CGSize }
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(alloc: *const c_void, buffer: *const u8, len: isize, is_dir: bool) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPDFDocumentCreateWithURL(url: *const c_void) -> *mut c_void;
    fn CGPDFDocumentRelease(doc: *mut c_void);
    fn CGPDFDocumentIsEncrypted(doc: *mut c_void) -> bool;
    fn CGPDFDocumentIsUnlocked(doc: *mut c_void) -> bool;
    fn CGPDFDocumentGetNumberOfPages(doc: *mut c_void) -> usize;
    fn CGPDFDocumentGetPage(doc: *mut c_void, number: usize) -> *mut c_void;
    fn CGPDFPageGetBoxRect(page: *mut c_void, kind: i32) -> CGRect;
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGBitmapContextCreate(data: *mut c_void, width: usize, height: usize, bits: usize, row: usize, space: *mut c_void, info: u32) -> *mut c_void;
    fn CGContextRelease(ctx: *mut c_void);
    fn CGContextSetRGBFillColor(ctx: *mut c_void, r: f64, g: f64, b: f64, a: f64);
    fn CGContextFillRect(ctx: *mut c_void, rect: CGRect);
    fn CGContextScaleCTM(ctx: *mut c_void, sx: f64, sy: f64);
    fn CGContextTranslateCTM(ctx: *mut c_void, tx: f64, ty: f64);
    fn CGContextDrawPDFPage(ctx: *mut c_void, page: *mut c_void);
}
/// kCGPDFCropBox: the page as a viewer shows it. kCGImageAlphaPremultipliedLast: RGBA bytes.
const CROP_BOX: i32 = 1;
const RGBA: u32 = 1;

/// One page as PNG, the long side at most 2400 px and at most twice its size (as on Windows).
fn render_png(page: *mut c_void) -> Option<Vec<u8>> {
    unsafe {
        let b = CGPDFPageGetBoxRect(page, CROP_BOX);
        let scale = (2400.0 / b.size.width.max(b.size.height).max(1.0)).min(2.0);
        let (w, h) = ((b.size.width * scale).round().max(1.0) as usize, (b.size.height * scale).round().max(1.0) as usize);
        let mut px = vec![0u8; w * h * 4];
        let space = CGColorSpaceCreateDeviceRGB();
        let ctx = CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, space, RGBA);
        CGColorSpaceRelease(space);
        if ctx.is_null() { return None; }
        CGContextSetRGBFillColor(ctx, 1.0, 1.0, 1.0, 1.0);
        CGContextFillRect(ctx, CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w as f64, height: h as f64 } });
        CGContextScaleCTM(ctx, scale, scale);
        CGContextTranslateCTM(ctx, -b.origin.x, -b.origin.y);
        CGContextDrawPDFPage(ctx, page);
        CGContextRelease(ctx);
        let img = image::RgbaImage::from_raw(w as u32, h as u32, px)?;
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).ok()?;
        Some(png.into_inner())
    }
}

struct Doc(*mut c_void);
impl Drop for Doc { fn drop(&mut self) { unsafe { CGPDFDocumentRelease(self.0) } } }
/// A PDF that can be read, and its number of pages.
fn open(source: &Path) -> AppResult<(Doc, usize)> {
    use std::os::unix::ffi::OsStrExt;
    let bytes = source.as_os_str().as_bytes();
    unsafe {
        let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, false);
        if url.is_null() { return Err("macOS could not open this PDF.".into()); }
        let doc = CGPDFDocumentCreateWithURL(url);
        CFRelease(url);
        if doc.is_null() { return Err("macOS could not open this PDF.".into()); }
        let doc = Doc(doc);
        if CGPDFDocumentIsEncrypted(doc.0) && !CGPDFDocumentIsUnlocked(doc.0) { return Err("This PDF needs a password.".into()); }
        let pages = CGPDFDocumentGetNumberOfPages(doc.0);
        if pages == 0 { return Err("This PDF has no pages.".into()); }
        Ok((doc, pages))
    }
}
/// The text of a PDF, as on Windows: its own text first (no misread letters); a scan has none, so its pages are read by
/// text recognition.
pub(in crate::convert) fn pdf_text(source: &Path) -> AppResult<String> {
    let (doc, pages) = open(source)?;
    let own = text_layer(source).unwrap_or_default();
    if own.chars().filter(|c| c.is_alphabetic()).count() >= 20 { return Ok(own); }
    let mut out = String::new();
    for i in 1..=pages.min(40) {
        let page = unsafe { CGPDFDocumentGetPage(doc.0, i) };
        let png = if page.is_null() { None } else { render_png(page) }.ok_or("A page could not be drawn.")?;
        let img = image::load_from_memory(&png).map_err(err)?;
        out.push_str(&crate::board::ocr(&img).ok_or("macOS could not read this PDF.")?);
        out.push_str("\n\n");
    }
    Ok(out)
}
/// The text a PDF carries, through PDFKit (what Preview copies).
fn text_layer(source: &Path) -> Option<String> {
    use objc2::{msg_send, rc::{Allocated, Retained}, runtime::AnyClass};
    use objc2_foundation::{NSObject, NSString, NSURL};
    #[link(name = "PDFKit", kind = "framework")]
    extern "C" { #[link_name = "OBJC_CLASS_$_PDFDocument"] static PDF_DOCUMENT: AnyClass; }
    const LIMIT: usize = 400_000; // characters: a script is far shorter than this
    let url = NSURL::fileURLWithPath(&NSString::from_str(source.to_str()?));
    unsafe {
        let empty: Allocated<NSObject> = msg_send![&PDF_DOCUMENT, alloc];
        let doc: Option<Retained<NSObject>> = msg_send![empty, initWithURL: &*url];
        let text: Option<Retained<NSString>> = msg_send![&*doc?, string];
        Some(text?.to_string().chars().take(LIMIT).collect())
    }
}

pub(in crate::convert) fn pdf_pages(source: &Path, dest: &Path, progress: crate::convert::Progress<'_>) -> AppResult<()> {
    let (doc, pages) = open(source)?;
    unsafe {
        let mut zip = ZipWriter::new(BufWriter::new(File::create(dest).map_err(err)?));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for i in 1..=pages {
            let page = CGPDFDocumentGetPage(doc.0, i);
            let png = if page.is_null() { None } else { render_png(page) }.ok_or("A page could not be drawn.")?;
            zip.start_file(format!("page-{i:04}.png"), options).map_err(err)?;
            zip.write_all(&png).map_err(err)?;
            progress((5 + 90 * i / pages) as u8, "Rendering pages");
        }
        zip.finish().map_err(err)?.flush().map_err(err)
    }
}
