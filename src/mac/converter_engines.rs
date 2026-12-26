//! The macOS side of converter_engines (converter_engines.rs), its `os` module. Everything else there is shared.
//! Pictures are read with ImageIO (every format macOS opens) and written in Rust, as ImageMagick writes them on Windows.
//! Audio and video go through the FFmpeg inside Sora (tools/mac-ci builds it), else Homebrew's; without either, a build
//! made by hand offers only what macOS's own `afconvert` and `avconvert` can make.
#![allow(unused_imports)]
use super::*;
use std::sync::{Mutex, OnceLock};

/// shortcut: macOS has no share modes, the file is only opened; upgrade with flock if a swapped engine matters.
pub(super) fn open_locked(path: &Path) -> io::Result<File> { OpenOptions::new().read(true).open(path) }
fn ffmpeg() -> Option<PathBuf> {
    static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    EXE.get_or_init(|| crate::whatsapp::module("ffmpeg").or_else(|| crate::platform::find_cli("ffmpeg"))).clone()
}
impl Engine {
    pub fn prepare(&self, _cache: &Path) -> AppResult<(PathBuf, Vec<File>)> {
        match self {
            Engine::Ffmpeg => ffmpeg().map(|p| (p, Vec::new())).ok_or_else(|| "This Sora was built without FFmpeg (brew install ffmpeg).".into()),
            _ => Err("This engine is not available on macOS.".into()),
        }
    }
}
/// The programs Sora started and that still run: macOS leaves them running when Sora quits, so end_all stops them.
static RUNNING: Mutex<Vec<i32>> = Mutex::new(Vec::new());
/// Ends its program when dropped, like the Windows job.
pub struct Job(i32);
impl Drop for Job {
    fn drop(&mut self) {
        if let Ok(mut r) = RUNNING.lock() { r.retain(|p| *p != self.0); }
        stop(self.0);
    }
}
/// Kills one of Sora's own children. Only a child that nobody has waited for yet still owns its number; looking leaves its
/// status for that wait.
fn stop(pid: i32) {
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        if libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, libc::WEXITED | libc::WNOHANG | libc::WNOWAIT) == 0 { libc::kill(pid, libc::SIGKILL); }
    }
}
pub fn spawn_jobbed(cmd: &mut Command) -> AppResult<(std::process::Child, Job)> {
    let child = cmd.spawn().map_err(err)?;
    let pid = child.id() as i32;
    if let Ok(mut r) = RUNNING.lock() { r.push(pid); }
    Ok((child, Job(pid)))
}
/// Sora quits: so does everything it started.
pub fn end_all() { if let Ok(r) = RUNNING.lock() { r.iter().for_each(|p| stop(*p)); } }

const PICTURES_IN: [&str; 14] = ["jpeg", "jpg", "jfif", "png", "gif", "bmp", "tiff", "tif", "heic", "heif", "webp", "avif", "jxl", "ico"];
const VIDEO_IN: [&str; 7] = ["mp4", "m4v", "mov", "wmv", "avi", "mkv", "webm"];
const AUDIO_IN: [&str; 9] = ["mp3", "m4a", "aac", "wav", "wma", "flac", "ogg", "oga", "opus"];
/// What differs from Mac to Mac.
#[derive(Clone, Copy, Default)]
struct Has { ffmpeg: bool, ffmpeg_avif: bool, sips_avif: bool }
fn has() -> Has {
    static HAS: OnceLock<Has> = OnceLock::new();
    *HAS.get_or_init(|| {
        let says = |cmd: &mut Command| cmd.output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        let ffmpeg_avif = ffmpeg().is_some_and(|exe| says(Command::new(exe).args(["-hide_banner", "-encoders"])).contains("libaom-av1"));
        Has { ffmpeg: ffmpeg().is_some(), ffmpeg_avif, sips_avif: !ffmpeg_avif && writes_avif(&says(Command::new("sips").arg("--formats"))) }
    })
}
/// From `sips --formats` ("public.avif   avif   Writable"): this macOS writes AVIF itself (pure; tested).
fn writes_avif(list: &str) -> bool { list.lines().any(|l| l.split_whitespace().any(|w| w == "avif") && l.contains("Writable")) }
/// Whether this Mac can turn a `.from` file into `to`.
pub(crate) fn can_make(from: &str, to: &str) -> bool { makes(from, to, has()) }
/// (pure; tested)
fn makes(from: &str, to: &str, has: Has) -> bool {
    let from = from.to_ascii_lowercase();
    let from = from.as_str();
    let (video, audio) = (VIDEO_IN.contains(&from), AUDIO_IN.contains(&from));
    let apple_video = ["mp4", "m4v", "mov"].contains(&from);
    let apple_audio = apple_video || ["mp3", "m4a", "aac", "wav", "flac"].contains(&from);
    match to {
        "jpeg" | "png" | "bmp" | "tiff" | "webp" | "pdf" => PICTURES_IN.contains(&from),
        "avif" => (has.ffmpeg_avif || has.sips_avif) && PICTURES_IN.contains(&from),
        "mp4" | "mov" => if has.ffmpeg { video } else { apple_video },
        "mkv" | "webm" | "wmv" => has.ffmpeg && video,
        "m4a" | "wav" | "flac" => if has.ffmpeg { video || audio } else { apple_audio },
        "mp3" | "ogg" | "opus" => has.ffmpeg && (video || audio),
        // PDF pages through CoreGraphics (convert_documents), DOCX text in plain Rust: both everywhere.
        "zip" => from == "pdf",
        "txt" => from == "docx",
        _ => false,
    }
}

mod imageio {
    //! The first frame of a picture as the viewer shows it: turned the right way up, in sRGB.
    use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
    use std::{ffi::c_void, path::Path, ptr::null};
    #[repr(C)] #[derive(Clone, Copy)] struct Rect { x: f64, y: f64, w: f64, h: f64 }
    #[link(name = "ImageIO", kind = "framework")]
    extern "C" {
        fn CGImageSourceCreateWithURL(url: *const c_void, options: *const c_void) -> *const c_void;
        fn CGImageSourceCreateThumbnailAtIndex(source: *const c_void, index: usize, options: *const c_void) -> *const c_void;
        static kCGImageSourceCreateThumbnailFromImageAlways: *const NSString;
        static kCGImageSourceCreateThumbnailWithTransform: *const NSString;
        static kCGImageSourceThumbnailMaxPixelSize: *const NSString;
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGImageGetWidth(image: *const c_void) -> usize;
        fn CGImageGetHeight(image: *const c_void) -> usize;
        fn CGImageRelease(image: *const c_void);
        fn CGColorSpaceCreateWithName(name: *const c_void) -> *mut c_void;
        fn CGColorSpaceRelease(space: *mut c_void);
        fn CGBitmapContextCreate(data: *mut c_void, width: usize, height: usize, bits: usize, row: usize, space: *mut c_void, info: u32) -> *mut c_void;
        fn CGContextDrawImage(ctx: *mut c_void, rect: Rect, image: *const c_void);
        fn CGContextRelease(ctx: *mut c_void);
        static kCGColorSpaceSRGB: *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" { fn CFRelease(cf: *const c_void); }
    /// RGBA with the alpha multiplied in, the only kind CoreGraphics draws into.
    const PREMULTIPLIED: u32 = 1;
    pub fn read(path: &Path) -> Option<image::RgbaImage> {
        unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
            let source = CGImageSourceCreateWithURL((&*url as *const NSURL).cast(), null());
            if source.is_null() { return None; }
            let (yes, most) = (NSNumber::new_bool(true), NSNumber::new_i32(60_000));
            let options = NSDictionary::from_slices(
                &[&*kCGImageSourceCreateThumbnailFromImageAlways, &*kCGImageSourceCreateThumbnailWithTransform, &*kCGImageSourceThumbnailMaxPixelSize],
                &[&*yes, &*yes, &*most]);
            let picture = CGImageSourceCreateThumbnailAtIndex(source, 0, (&*options as *const NSDictionary<NSString, NSNumber>).cast());
            CFRelease(source);
            if picture.is_null() { return None; }
            let (w, h) = (CGImageGetWidth(picture), CGImageGetHeight(picture));
            let mut px = vec![0u8; w * h * 4];
            let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            let ctx = CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, space, PREMULTIPLIED);
            CGColorSpaceRelease(space);
            if !ctx.is_null() { CGContextDrawImage(ctx, Rect { x: 0.0, y: 0.0, w: w as f64, h: h as f64 }, picture); CGContextRelease(ctx); }
            CGImageRelease(picture);
            if ctx.is_null() { return None; }
            super::straight(&mut px);
            image::RgbaImage::from_raw(w as u32, h as u32, px)
        }
    }
}
/// Takes the multiplied-in alpha out again, as picture files store it (pure; tested).
fn straight(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 { for c in &mut p[..3] { *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8; } }
    }
}
/// On white, for formats without transparency (pure; tested).
fn on_white(img: &image::RgbaImage) -> image::RgbImage {
    image::RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y).0;
        let over = |c: u8| ((c as u32 * p[3] as u32 + 255 * (255 - p[3] as u32) + 127) / 255) as u8;
        image::Rgb([over(p[0]), over(p[1]), over(p[2])])
    })
}
/// A picture in another format, first frame only (written to `output`).
pub fn image(_cache: &Path, source: &Path, mut output: File, format: &str, progress: crate::convert::Progress<'_>) -> AppResult<()> {
    use image::{codecs::{jpeg::JpegEncoder, webp::WebPEncoder}, ExtendedColorType, ImageEncoder, ImageFormat};
    progress(10, "Processing image");
    let img = imageio::read(source).ok_or("Conversion failed. Invalid or unsupported input.")?;
    progress(55, "Processing image");
    let (w, h) = img.dimensions();
    let mut out = Cursor::new(Vec::new());
    match format {
        "jpeg" => JpegEncoder::new_with_quality(&mut out, 92).write_image(&on_white(&img), w, h, ExtendedColorType::Rgb8).map_err(err)?,
        "webp" => WebPEncoder::new_lossless(&mut out).write_image(&img, w, h, ExtendedColorType::Rgba8).map_err(err)?,
        "png" => img.write_to(&mut out, ImageFormat::Png).map_err(err)?,
        // 24 bits, on white: macOS does not open the 32-bit kind this library writes for transparency.
        "bmp" => on_white(&img).write_to(&mut out, ImageFormat::Bmp).map_err(err)?,
        // TIFF by macOS itself: the library does not mark the fourth channel as transparency.
        "tiff" | "avif" => {
            let dir = tempfile::tempdir().map_err(err)?;
            let (png, made) = (dir.path().join("in.png"), dir.path().join(format!("out.{format}")));
            img.save(&png).map_err(err)?;
            let cmd = match ffmpeg().filter(|_| format == "avif" && has().ffmpeg_avif) {
                Some(exe) => { let mut c = Command::new(exe); c.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(&png).args(avif_args(img.pixels().any(|p| p.0[3] < 255))).arg(&made); c }
                None => { let mut c = Command::new("sips"); c.args(["-s", "format", format]).arg(&png).arg("--out").arg(&made); c }
            };
            tool(cmd, "Processing image", progress)?;
            out = Cursor::new(fs::read(&made).map_err(err)?);
        }
        _ => return Err("This picture format is not available on macOS.".into()),
    }
    io::copy(&mut Cursor::new(out.into_inner()), &mut output).map_err(err)?;
    progress(94, "Processing image");
    Ok(())
}
/// One AV1 still in full-range BT.709 colour; a picture with transparency carries it as a second, grey still, which must not
/// keep the RGB mark of its source: libaom refuses that (pure; tested).
fn avif_args(clear: bool) -> Vec<&'static str> {
    let mut a = if clear { vec!["-filter_complex", "[0:v]format=rgba,split[c][m];[c]scale=out_color_matrix=bt709:out_range=pc,format=yuv420p[color];[m]alphaextract,format=gray,setparams=colorspace=bt709:range=pc[alpha]", "-map", "[color]", "-map", "[alpha]"] }
        else { vec!["-vf", "scale=out_color_matrix=bt709:out_range=pc,format=yuv420p"] };
    a.extend(["-frames:v", "1", "-c:v", "libaom-av1", "-still-picture", "1", "-crf", "18", "-cpu-used", "6", "-row-mt", "1",
        "-color_range", "pc", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "iec61966-2-1", "-f", "avif"]);
    a
}
fn tool(mut cmd: Command, what: &str, progress: crate::convert::Progress<'_>) -> AppResult<()> {
    progress(30, what);
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| format!("macOS could not start the converter ({e})."))?;
    if out.status.success() { progress(94, what); return Ok(()); }
    let text = String::from_utf8_lossy(&out.stderr).lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("").chars().take(240).collect::<String>();
    Err(format!("Conversion failed. {}", if text.is_empty() { "Invalid or unsupported input." } else { &text }))
}
/// Audio or video in another format: FFmpeg, as on Windows; without it `afconvert` for audio files, `avconvert` for video
/// and audio out of a video.
pub fn media(_cache: &Path, source: &Path, output: &Path, format: &str, progress: crate::convert::Progress<'_>) -> AppResult<()> {
    if let Some(exe) = ffmpeg() { return ffmpeg_media(&exe, source, output, format, progress); }
    let video = VIDEO_IN.contains(&crate::convert::extension(source).as_str());
    let cmd = match format {
        "mp4" | "mov" => { let mut c = Command::new("avconvert"); c.args(["--preset", "PresetHighestQuality", "--replace", "--source"]).arg(source).arg("--output").arg(output); c }
        "m4a" if video => { let mut c = Command::new("avconvert"); c.args(["--preset", "PresetAppleM4A", "--replace", "--source"]).arg(source).arg("--output").arg(output); c }
        "m4a" | "wav" | "flac" => {
            let (file, data): (&str, &str) = match format { "m4a" => ("m4af", "aac"), "wav" => ("WAVE", "LEI16"), _ => ("flac", "flac") };
            let mut c = Command::new("afconvert");
            c.args(["-f", file, "-d", data]);
            if format == "m4a" { c.args(["-b", "192000"]); }
            c.arg(source).arg(output);
            c
        }
        _ => return Err("This format is not available on macOS.".into()),
    };
    tool(cmd, "Encoding", progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offers_only_what_the_mac_can_make() {
        let bare = Has::default();
        assert!(makes("heic", "jpeg", bare) && makes("png", "webp", bare) && makes("mov", "mp4", bare) && makes("mp3", "m4a", bare) && makes("mp4", "wav", bare) && makes("pdf", "zip", bare));
        assert!(!makes("png", "avif", bare) && makes("jxl", "png", bare) && !makes("wav", "mp3", bare) && !makes("mkv", "mp4", bare) && !makes("ogg", "wav", bare));
        // With the FFmpeg inside Sora: everything Windows offers.
        let full = Has { ffmpeg: true, ffmpeg_avif: true, sips_avif: false };
        for from in VIDEO_IN { for to in ["mp4", "mov", "mkv", "webm", "wmv", "mp3", "m4a", "wav", "flac", "ogg", "opus"] { assert!(makes(from, to, full), "{from} {to}"); } }
        for from in AUDIO_IN { for to in ["mp3", "m4a", "wav", "flac", "ogg", "opus"] { assert!(makes(from, to, full), "{from} {to}"); } }
        for to in ["jpeg", "png", "webp", "bmp", "tiff", "avif", "pdf"] { assert!(makes("jxl", to, full), "{to}"); }
        assert!(writes_avif("Supported Formats:\n  public.avif   avif   Writable\n  public.jpeg-xl   jxl\n"));
        assert!(!writes_avif("  public.avif   avif\n  public.png   png   Writable\n"));
    }
    /// The picture as macOS reads it. A virtual Mac may not decode AV1 (tools/mac-ci/check.sh tells): FFmpeg reads that one.
    fn back(file: &Path, format: &str, clear: bool) -> Option<image::RgbaImage> {
        if let Some(img) = imageio::read(file) { return Some(img); }
        if format != "avif" { return None; }
        let png = file.with_extension("back.png");
        let mut c = Command::new(ffmpeg().unwrap());
        c.args(["-nostdin", "-loglevel", "error", "-y", "-i"]).arg(file);
        if clear { c.args(["-filter_complex", "[0:v:0][0:v:1]alphamerge"]); }
        assert!(c.args(["-frames:v", "1"]).arg(&png).status().unwrap().success());
        println!("AVIF read by FFmpeg, not by macOS");
        imageio::read(&png)
    }
    #[test]
    fn pictures_keep_their_look() {
        let mut px = vec![64, 32, 0, 128, 10, 20, 30, 255];
        straight(&mut px);
        assert_eq!(px, [128, 64, 0, 128, 10, 20, 30, 255]);
        let clear = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 0]));
        assert_eq!(on_white(&clear).get_pixel(0, 0).0, [255, 255, 255]);
        // Through macOS: every format is written and read back with the same corner colours.
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("in.png");
        image::RgbaImage::from_fn(40, 20, |x, _| if x < 20 { image::Rgba([200, 40, 40, 255]) } else { image::Rgba([40, 40, 200, 255]) }).save(&png).unwrap();
        let avif = (has().ffmpeg_avif || has().sips_avif).then_some("avif");
        assert!(avif.is_some() || !cfg!(has_ffmpeg), "the FFmpeg inside Sora writes AVIF");
        let mut unread = Vec::new();
        for format in ["jpeg", "png", "webp", "bmp", "tiff"].into_iter().chain(avif) {
            let out = dir.path().join(format!("out.{format}"));
            image(dir.path(), &png, File::create(&out).unwrap(), format, &|_, _| {}).unwrap();
            let Some(seen) = back(&out, format, false) else { unread.push(format); continue };
            assert_eq!(seen.dimensions(), (40, 20), "{format}");
            let (l, r) = (seen.get_pixel(4, 10).0, seen.get_pixel(35, 10).0);
            assert!(l[0] > 180 && l[2] < 70 && r[2] > 180 && r[0] < 70, "{format}: {l:?} {r:?}");
        }
        // Transparency survives where the format has it.
        let glass = dir.path().join("clear.png");
        image::RgbaImage::from_fn(40, 20, |x, _| image::Rgba([200, 40, 40, if x < 20 { 255 } else { 0 }])).save(&glass).unwrap();
        for format in ["png", "webp", "tiff"].into_iter().chain(avif.filter(|_| has().ffmpeg_avif)) {
            let out = dir.path().join(format!("glass.{format}"));
            image(dir.path(), &glass, File::create(&out).unwrap(), format, &|_, _| {}).unwrap();
            let Some(seen) = back(&out, format, true) else { unread.push(format); continue };
            assert!(seen.get_pixel(4, 10).0[3] > 240 && seen.get_pixel(35, 10).0[3] < 15, "{format}");
        }
        assert!(unread.is_empty(), "macOS cannot read what Sora wrote: {unread:?}");
    }
    #[test]
    fn a_dropped_job_ends_its_program() {
        let (mut child, job) = spawn_jobbed(Command::new("/bin/sleep").arg("60")).unwrap();
        drop(job);
        assert!(!child.wait().unwrap().success());
    }
}
