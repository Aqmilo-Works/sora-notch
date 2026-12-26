//! Unpacks Poppins (ui/fonts/*.woff2) to the TTF files the Mac build carries, and prints how DirectWrite lays it out.
use windows::{core::*, Win32::Graphics::DirectWrite::*};
fn main() { unsafe {
    let out = std::env::args().nth(1).expect("folder");
    let dw: IDWriteFactory5 = DWriteCreateFactory::<IDWriteFactory5>(DWRITE_FACTORY_TYPE_SHARED).unwrap();
    let loader = dw.CreateInMemoryFontFileLoader().unwrap();
    dw.RegisterFontFileLoader(&loader).unwrap();
    let builder = dw.CreateFontSetBuilder().unwrap();
    for name in ["Regular", "Medium", "SemiBold"] {
        let data = std::fs::read(format!("../../ui/fonts/Poppins-{name}.woff2")).unwrap();
        let s = dw.UnpackFontFile(DWRITE_CONTAINER_TYPE_WOFF2, data.as_ptr() as _, data.len() as u32).unwrap();
        let size = s.GetFileSize().unwrap();
        let (mut p, mut c) = (std::ptr::null_mut(), std::ptr::null_mut());
        s.ReadFileFragment(&mut p, 0, size, &mut c).unwrap();
        let bytes = std::slice::from_raw_parts(p as *const u8, size as usize).to_vec();
        s.ReleaseFileFragment(c);
        std::fs::write(format!("{out}/Poppins-{name}.ttf"), &bytes).unwrap();
        println!("{name}: woff2 {} -> ttf {}", data.len(), bytes.len());
        builder.AddFontFile(&loader.CreateInMemoryFontFileReference(&dw, bytes.as_ptr() as _, bytes.len() as u32, None).unwrap()).unwrap();
    }
    let fonts: IDWriteFontCollection = dw.CreateFontCollectionFromFontSet(&builder.CreateFontSet().unwrap()).unwrap().cast().unwrap();
    for (size, weight) in [(10.0, 400), (15.0, 600), (20.0, 500)] {
        for text in ["Hxg 11:42", "你好 hi", "😀 ok", "مرحبا"] {
            let f = dw.CreateTextFormat(w!("Poppins"), &fonts, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us")).unwrap();
            let t: Vec<u16> = text.encode_utf16().collect();
            let l = dw.CreateTextLayout(&t, &f, 1000.0, 40.0).unwrap();
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m).unwrap();
            let mut lm = [DWRITE_LINE_METRICS::default(); 2];
            let mut n = 0;
            l.GetLineMetrics(Some(&mut lm), &mut n).unwrap();
            println!("{size} {weight} {text:?}: width {} height {} baseline {} (em: {} {})", m.width, m.height, lm[0].baseline, m.height / size, lm[0].baseline / size);
        }
    }
} }
