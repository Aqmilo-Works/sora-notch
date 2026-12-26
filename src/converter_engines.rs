#![cfg_attr(not(win), allow(dead_code, unused_imports))]
use super::{err, AppResult};
use ring::digest::{Context, SHA256};
use serde::Deserialize;
use std::{
    collections::BTreeMap, fs::{self, File, OpenOptions}, io::{self, Cursor, Read},
    path::{Path, PathBuf}, process::{Command, Stdio},
};
// What differs per OS lives in win/converter_engines.rs and mac/converter_engines.rs (picked by cfg(win) from build.rs).
#[cfg(win)]
#[path = "win/converter_engines.rs"]
mod os;
#[cfg(not(win))]
#[path = "mac/converter_engines.rs"]
mod os;
#[allow(unused_imports)]
pub(crate) use os::*;

#[derive(Deserialize)]
struct Manifest { version: String, files: BTreeMap<String, String> }

pub enum Engine { Ffmpeg, Magick, WhisperGpu }

fn checked_file(path: &Path, expected: &str) -> io::Result<Option<File>> {
    // Keep the checked executable open without write/delete sharing through process startup.
    let mut file = match open_locked(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut digest = Context::new(&SHA256);
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 { break; }
        digest.update(&buf[..n]);
    }
    let hex: String = digest.finish().as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    Ok((hex == expected).then_some(file))
}



fn progress_line(line:&str,duration:&mut f64,progress:super::Progress<'_>){
    if let Some((_,tail))=line.split_once("Duration: "){
        let time=tail.split(',').next().unwrap_or("");let parts:Vec<f64>=time.split(':').filter_map(|s|s.trim().parse().ok()).collect();
        if parts.len()==3{*duration=parts[0]*3600.+parts[1]*60.+parts[2];}
    }else if let Some(us)=line.strip_prefix("out_time_us=").and_then(|s|s.parse::<f64>().ok()){
        if *duration>0.{progress(5+(89.*(us/1e6/ *duration).clamp(0.,1.))as u8,"Encoding")}
    }else if let Some((prefix,_))=line.split_once("%"){
        if let Some(n)=prefix.split_whitespace().last().and_then(|n|n.parse::<f64>().ok()){
            let (base,span)=if line.contains("Save/"){(68,26.)}else if line.contains("Load/"){(5,24.)}else{(30,37.)};
            progress(base+(span*n.clamp(0.,100.)/100.)as u8,"Processing image");
        }
    }
}
fn run(mut cmd: Command,progress:super::Progress<'_>) -> AppResult<()> {
    // Windows closes the job when Sora exits, including during a long encode.
    let (mut child, _job) = spawn_jobbed(cmd.stderr(Stdio::piped()))?;
    let mut stderr = child.stderr.take().ok_or("Could not read converter status.")?;
    let mut buf=[0;4096];let mut line=Vec::new();let mut duration=0.;let mut last_error=String::new();
    progress(5,"Processing");
    loop{let n=stderr.read(&mut buf).map_err(err)?;if n==0{break}
        for &b in &buf[..n]{if b==b'\n'||b==b'\r'{
            if !line.is_empty(){let text=String::from_utf8_lossy(&line);progress_line(text.trim(),&mut duration,progress);
                if !text.contains('=')&&!text.contains("%"){last_error=text.chars().take(240).collect()}line.clear();}
        }else if line.len()<4096{line.push(b)}}
    }
    if child.wait().map_err(err)?.success(){return Ok(())}
    Err(format!("Conversion failed. {}",if last_error.is_empty(){"Invalid or unsupported input."}else{&last_error}))

}
/// Audio or video in another format with FFmpeg: the same encoders and quality on both systems.
fn ffmpeg_media(exe: &Path, source: &Path, output: &Path, format: &str, progress:super::Progress<'_>) -> AppResult<()> {
    let mut cmd = Command::new(exe);
    let ext = super::extension(source);
    let demuxer = match ext.as_str() {
        "mp4" | "m4v" | "mov" | "m4a" => "mov",
        "mkv" | "webm" => "matroska",
        "wmv" | "wma" => "asf",
        "opus" | "ogg" | "oga" => "ogg",
        _ => &ext,
    };
    cmd.current_dir(exe.parent().unwrap()).stdin(Stdio::null()).stdout(Stdio::null())
        .args(["-nostdin", "-hide_banner", "-loglevel", "info", "-nostats", "-progress", "pipe:2", "-xerror", "-y",
               "-protocol_whitelist", "file", "-f", demuxer, "-i"]).arg(source)
        .args(["-sn", "-dn", "-map_chapters", "-1"]);
    match format {
        "mp4" | "mov" | "mkv" | "webm" | "wmv" => {
            cmd.args(["-map", "0:V:0", "-map", "0:a:0?", "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2", "-pix_fmt", "yuv420p"]);
            match format {
                "wmv" => cmd.args(["-c:v","wmv2","-q:v","4","-c:a","wmav2","-b:a","160k","-ar","44100","-ac","2"]),
                // Apple's MOV: HEVC tagged hvc1 so QuickTime, iPhone and Mac play it.
                "mov" => cmd.args(["-c:v","libx265","-preset","veryfast","-crf","24","-tag:v","hvc1","-c:a","aac","-b:a","192k"]),
                "webm" => cmd.args(["-c:v","libvpx-vp9","-crf","32","-b:v","0","-cpu-used","4","-c:a","libopus","-b:a","128k"]),
                _ => cmd.args(["-c:v","libx264","-preset","veryfast","-crf","20","-c:a","aac","-b:a","192k"]),
            };
            if matches!(format, "mp4" | "mov") { cmd.args(["-movflags","+faststart"]); }
        }
        _ => {
            cmd.args(["-map", "0:a:0", "-vn"]);
            let preset: &[&str] = match format {
                "mp3" => &["-c:a","libmp3lame","-q:a","2"],
                "m4a" => &["-c:a","aac","-b:a","192k"],
                "wav" => &["-c:a","pcm_s16le"],
                "flac" => &["-c:a","flac"],
                "opus" => &["-c:a","libopus","-b:a","128k"],
                "ogg" => &["-c:a","libvorbis","-q:a","5"],
                _ => return Err("Unknown audio format.".into()),
            };
            cmd.args(preset);
        }
    }
    cmd.arg(output);
    run(cmd,progress)
}
