//! The Windows side of converter_engines (converter_engines.rs), its `os` module. Everything else there is shared.
#![allow(unused_imports)]
use super::*;

use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt};
use windows::Win32::{Foundation::{CloseHandle, HANDLE}, System::JobObjects::*};
/// Opens a file for reading that nothing may write or delete while it is open (share mode read only).
pub(super) fn open_locked(path: &Path) -> io::Result<File> { OpenOptions::new().read(true).share_mode(1).open(path) }
impl Engine {
    pub fn prepare(&self, cache: &Path) -> AppResult<(PathBuf, Vec<File>)> {
        let (stem, bytes, meta): (&str, &[u8], &str) = match self {
            Self::Ffmpeg => ("ffmpeg", include_bytes!("../../data/converter/ffmpeg.zip"), include_str!("../../data/converter/ffmpeg.json")),
            Self::Magick => ("magick", include_bytes!("../../data/converter/magick.zip"), include_str!("../../data/converter/magick.json")),
            // ggml-vulkan.dll for meeting transcripts (local_ai::gpu_dir): a library, so its folder is what counts.
            Self::WhisperGpu => ("whisper-gpu", include_bytes!("../../data/converter/whisper-gpu.zip"), include_str!("../../data/converter/whisper-gpu.json")),
        };
        let manifest: Manifest = serde_json::from_str(meta).map_err(err)?;
        let folder = cache.join(stem).join(manifest.version);
        fs::create_dir_all(&folder).map_err(err)?;
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
        let mut locks = Vec::new();
        for (name, hash) in manifest.files {
            let path = folder.join(&name);
            if let Some(file) = checked_file(&path, &hash).map_err(err)? {
                locks.push(file);
                continue;
            }
            let mut member = archive.by_name(&name).map_err(err)?;
            let mut temp = tempfile::NamedTempFile::new_in(&folder).map_err(err)?;
            io::copy(&mut member, &mut temp).map_err(err)?;
            drop(temp.persist(&path).map_err(err)?);
            locks.push(checked_file(&path, &hash).map_err(err)?.ok_or("Bundled converter failed its integrity check.")?);
        }
        Ok((folder.join(format!("{stem}.exe")), locks))
    }
}
pub struct Job(HANDLE);
impl Drop for Job { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }
/// Starts a child that Windows ends when Sora does (or when the returned job is dropped), with no console window.
pub fn spawn_jobbed(cmd: &mut Command) -> AppResult<(std::process::Child, Job)> {
    let job = unsafe { Job(CreateJobObjectW(None, None).map_err(err)?) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    unsafe {
        SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32).map_err(err)?;
    }
    let mut child = cmd.creation_flags(0x08000000).spawn().map_err(err)?;
    if let Err(e) = unsafe { AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())) } {
        let _ = child.kill();
        let _ = child.wait();
        return Err(err(e));
    }
    Ok((child, job))
}
/// Every conversion the bundled engines (ImageMagick, FFmpeg) offer is available on Windows.
pub(crate) fn can_make(_from: &str, _to: &str) -> bool { true }
pub fn image(cache: &Path, source: &Path, output: File, format: &str, progress:crate::convert::Progress<'_>) -> AppResult<()> {
    let (exe, _locks) = Engine::Magick.prepare(cache)?;
    let dir = exe.parent().ok_or("Converter folder missing")?;
    let coder = match crate::convert::extension(source).as_str() {
        "jpg" | "jpeg" | "jfif" => "JPEG".to_owned(),
        "tif" => "TIFF".to_owned(),
        "heif" => "HEIC".to_owned(),
        ext => ext.to_ascii_uppercase(),
    };
    let mut cmd = Command::new(&exe);
    // File handles keep brackets, percent signs and other filename syntax out of ImageMagick's parser.
    cmd.current_dir(dir).env("MAGICK_CONFIGURE_PATH", dir).env_remove("MAGICK_HOME")
        .stdin(File::open(source).map_err(err)?).stdout(output)
        .arg("-monitor").arg(format!("{coder}:-[0]")).arg("-auto-orient");
    if format == "jpeg" {
        cmd.args(["-background", "white", "-alpha", "remove", "-alpha", "off", "-colorspace", "sRGB", "-type", "TrueColor", "-quality", "92"]);
    } else if format == "webp" {
        cmd.args(["-define", "webp:lossless=true"]);
    }
    cmd.arg(format!("{}:-", format.to_ascii_uppercase()));
    run(cmd,progress)
}

pub fn media(cache: &Path, source: &Path, output: &Path, format: &str, progress:crate::convert::Progress<'_>) -> AppResult<()> {
    let (exe, _locks) = Engine::Ffmpeg.prepare(cache)?;
    ffmpeg_media(&exe, source, output, format, progress)
}
