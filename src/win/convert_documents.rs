//! The Windows side of convert_documents (convert_documents.rs), its `os` module. Everything else there is shared.
#![allow(unused_imports)]
use super::*;

use crate::convert::{apartment, storage_file};
use windows::{Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions}, Graphics::Imaging::BitmapEncoder, Storage::Streams::{DataReader, InMemoryRandomAccessStream}};
pub(super) fn render_png(page: &PdfPage) -> windows::core::Result<Vec<u8>> {
    let size = page.Size()?;
    let options = PdfPageRenderOptions::new()?;
    let scale = (2400.0 / size.Width.max(size.Height)).min(2.0);
    options.SetDestinationWidth((size.Width * scale).round().max(1.0) as u32)?;
    options.SetDestinationHeight((size.Height * scale).round().max(1.0) as u32)?;
    options.SetBitmapEncoderId(BitmapEncoder::PngEncoderId()?)?;
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &options)?.get()?;
    let bytes = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let loaded = reader.LoadAsync(bytes)?.get()?;
    let mut png = vec![0; loaded as usize];
    reader.ReadBytes(&mut png)?;
    Ok(png)
}
pub(in crate::convert) fn pdf_pages(source: &Path, dest: &Path,progress:crate::convert::Progress<'_>) -> AppResult<()> {
    let _apartment = apartment().map_err(err)?;
    let file = storage_file(source).map_err(err)?;
    let pdf = PdfDocument::LoadFromFileAsync(&file).map_err(err)?.get().map_err(|_| "Windows could not open this PDF. Check whether it needs a password.")?;
    let pages = pdf.PageCount().map_err(err)?;
    if pages == 0 { return Err("This PDF has no pages.".into()); }
    let mut zip = ZipWriter::new(BufWriter::new(File::create(dest).map_err(err)?));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for i in 0..pages {
        let page = pdf.GetPage(i).map_err(err)?;
        let png = render_png(&page).map_err(err)?;
        page.Close().map_err(err)?;
        zip.start_file(format!("page-{:04}.png", i + 1), options).map_err(err)?;
        zip.write_all(&png).map_err(err)?;progress((5+90*(i as u64+1)/pages as u64)as u8,"Rendering pages");
    }
    zip.finish().map_err(err)?.flush().map_err(err)
}
/// The text of a PDF for the teleprompter: each page is drawn and read by Windows text recognition (so a scan works too).
/// shortcut: at most 40 pages; raise it if long scripts matter.
pub(in crate::convert) fn pdf_text(source: &Path) -> AppResult<String> {
    let _apartment = apartment().map_err(err)?;
    // The PDF's own text first (no pictures, no misread letters). A scan has none: its pages are read by text recognition.
    let own = text_layer(source).unwrap_or_default();
    if own.chars().filter(|c| c.is_alphabetic()).count() >= 20 { return Ok(own); }
    let file = storage_file(source).map_err(err)?;
    let pdf = PdfDocument::LoadFromFileAsync(&file).map_err(err)?.get().map_err(|_| "Windows could not open this PDF. Check whether it needs a password.")?;
    let pages = pdf.PageCount().map_err(err)?.min(40);
    if pages == 0 { return Err("This PDF has no pages.".into()); }
    let mut out = String::new();
    for i in 0..pages {
        let page = pdf.GetPage(i).map_err(err)?;
        let png = render_png(&page).map_err(err)?;
        page.Close().map_err(err)?;
        let img = image::load_from_memory(&png).map_err(err)?;
        let text = crate::board::ocr(&img).ok_or("Windows has no text recognition for your language. Add one in Settings > Time & language > Language.")?;
        out.push_str(&text); out.push_str("\n\n");
    }
    Ok(out)
}

/// The text a PDF carries, through Windows' own PDF search filter (Windows.Data.Pdf).
fn text_layer(source: &Path) -> windows_core::Result<String> {
    use windows::Win32::Storage::IndexServer::{IFilter, LoadIFilter, CHUNK_EOW, CHUNK_NO_BREAK, CHUNK_TEXT, IFILTER_INIT_CANON_HYPHENS, IFILTER_INIT_CANON_PARAGRAPHS, IFILTER_INIT_CANON_SPACES, IFILTER_INIT_HARD_LINE_BREAKS, STAT_CHUNK};
    use windows_core::{Interface, HSTRING, PWSTR};
    const LIMIT: usize = 400_000; // UTF-16 units: a script is far shorter than this
    let mut raw = std::ptr::null_mut();
    let mut out: Vec<u16> = Vec::new();
    unsafe {
        LoadIFilter(&HSTRING::from(source), None::<&windows_core::IUnknown>, &mut raw)?;
        let filter = IFilter::from_raw(raw);
        let mut flags = 0u32;
        let init = IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_HARD_LINE_BREAKS.0 | IFILTER_INIT_CANON_HYPHENS.0 | IFILTER_INIT_CANON_SPACES.0;
        windows_core::HRESULT(filter.Init(init as u32, &[], &mut flags)).ok()?;
        let mut buf = [0u16; 4096];
        while out.len() < LIMIT {
            let mut chunk: STAT_CHUNK = std::mem::zeroed();
            if filter.GetChunk(&mut chunk) < 0 { break; }
            if chunk.flags != CHUNK_TEXT { continue; }
            if !out.is_empty() && chunk.breakType != CHUNK_NO_BREAK { out.push(if chunk.breakType == CHUNK_EOW { b' ' } else { b'\n' } as u16); }
            while out.len() < LIMIT {
                let mut n = buf.len() as u32;
                if filter.GetText(&mut n, PWSTR(buf.as_mut_ptr())) < 0 { break; }
                out.extend_from_slice(&buf[..(n as usize).min(buf.len())]);
            }
        }
    }
    Ok(String::from_utf16_lossy(&out))
}
