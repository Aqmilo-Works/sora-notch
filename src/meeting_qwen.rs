//! Qwen ASR. Silero supplies real time bounds for each utterance.
use super::*;

fn error(e: impl std::fmt::Display) -> String { e.to_string() }


// Query device availability once, and again only after a failure or low memory.
pub(super) struct DeviceChoice { check: bool, available: bool }
fn device_fits(devices: &Value, model_bytes: u64, host_free: u64) -> Option<bool> {
    let gpu = devices["devices"].as_array()?.iter().find(|d| {
        d["kind"].as_str().is_some_and(|k| k.contains("gpu") || k.contains("integrated"))
    })?;
    let shared = gpu["kind"] != "gpu";
    let needed = model_bytes.saturating_add(model_bytes / 4).saturating_add(512_000_000);
    let free = gpu["memory_free"].as_u64().unwrap_or(0);
    Some((free == 0 || free >= needed) && host_free >= if shared { needed } else { 750_000_000 })
}
impl DeviceChoice {
    pub(super) fn new() -> Self { Self { check: true, available: true } }
    pub(super) fn gpu(&mut self, app: &AppHandle, bytes: u64) -> bool {
        if !self.check || !self.available { return self.available; }
        let Some(exe) = engine_exe(app, "speech-engine") else { return false };
        let mut cmd = Command::new(exe);
        cmd.args(["devices","--json"]);
        let Ok(output) = run_worker(app, cmd, threads_for("balanced", 2).1, &|_| {}) else { return false };
        let Ok(devices) = serde_json::from_str(&output) else { return false };
        let host_free = (hardware(app).free_ram_gb * 1073741824.0) as u64;
        match device_fits(&devices,bytes,host_free) {
            None => { self.available = false; return false; }
            Some(false) => return false,
            Some(true) => {}
        }
        self.check = false;
        true
    }
    pub(super) fn run<T>(&mut self, on_gpu: bool, mut worker: impl FnMut(bool) -> Result<T,String>) -> Result<T,String> {
        if on_gpu {
            match worker(true) {
                Ok(result) => return Ok(result),
                Err(e) if job_cancelled() => return Err(e),
                Err(_) => self.check = true,
            }
        }
        worker(false)
    }
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Checkpoint { signature: String, completed: usize, segments: Vec<Segment>, languages: std::collections::BTreeMap<String,usize> }

#[derive(serde::Deserialize)]
struct Detection { regions: Vec<Region> }
#[derive(serde::Deserialize)]
#[derive(Clone, Copy)]
struct Region { start: f64, end: f64 }

fn voice_number(seg: &Segment) -> Option<usize> { seg.speaker.strip_prefix('p')?.parse().ok() }
fn last_voice(segments: &[Segment]) -> usize { segments.iter().filter_map(voice_number).max().unwrap_or(0) }

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct LiveDraft {
    model: String, language: String, mic: bool, seconds: u64, segments: Vec<Segment>,
    languages: std::collections::BTreeMap<String,usize>,
}
pub(crate) fn live_transcript(app: &AppHandle, id: &str, wav: &Path, mic: bool, caption: &Mutex<String>, stopped: impl Fn() -> bool) {
    let show = |text: &str| { if let Ok(mut line) = caption.lock() { *line = text.to_owned(); } };
    let prefs = crate::desktop::preferences(app);
    let Some(model) = active_asr(app, &prefs) else { show("Install a transcript model for live transcription."); return };
    let Some(exe) = engine_exe(app, "speech-engine") else { return };
    if begin("live", id).is_err() { show("AI is busy. Transcription will run after the meeting."); return; }
    show("Waiting for recorded speech…");
    let lang = prefs.meeting_language.as_str();
    let mut draft = LiveDraft { model:model.id.into(), language:lang.into(), mic, ..Default::default() };
    let path = crate::meeting::artifact(wav,id,"live.json");
    let result = (|| -> Result<(), String> {
        while !stopped() && !job_cancelled() {
            let work = tempfile::tempdir().map_err(error)?;
            let slice = work.path().join("window.wav");
            let ready = crate::meeting::live_window(wav,draft.seconds,&slice).map_err(error)?
                && (!mic || crate::meeting::live_mic_window(&wav.with_file_name(format!("{id} (mic).wav")),draft.seconds,&work.path().join("window (mic).wav")).map_err(error)?);
            if !ready { std::thread::sleep(Duration::from_millis(750)); continue; }
            let partial = run(app,"window",&slice,model,&exe,lang,"eco")?;
            let offset = draft.seconds as f64;
            let previous_voices = last_voice(&draft.segments);
            for mut seg in partial.segments {
                seg.start += offset; seg.end += offset;
                if let Some(n) = voice_number(&seg) { seg.speaker = format!("p{}",previous_voices+n); }
                draft.segments.push(seg);
            }
            draft.seconds += 20;
            *draft.languages.entry(partial.language).or_default() += draft.segments.iter().rev().take_while(|s| s.start >= offset).map(|s| s.text.len()).sum::<usize>();
            atomic_save(&path,&serde_json::to_vec(&draft).map_err(error)?)?;
            if let Some(last) = draft.segments.last() { show(&last.text); }
        }
        Ok(())
    })();
    if result.is_err() || job_cancelled() { show("Live transcription stopped. Remaining audio will be processed after the meeting."); }
    end(app);
}

pub(super) fn run(app: &AppHandle, id: &str, wav: &Path, model: &Part, exe: &Path, language: &str, mode: &str) -> Result<Transcript, String> {
    let started = Instant::now();
    let work = tempfile::tempdir().map_err(error)?;
    let model_file = file_of(app, model)?;
    let vad = file_of(app, part("speech-vad").ok_or("Missing voice detector.")?)?;
    let dir = wav.parent().ok_or("Missing recording folder.")?;
    let cache = app.path().app_cache_dir().map_err(error)?.join("converter");
    #[cfg(test)] let cache = std::env::var_os("SORA_MEETING_TEST_ROOT").map(PathBuf::from).unwrap_or(cache);
    let ffmpeg = crate::convert::engines::Engine::Ffmpeg.prepare(&cache)?;
    let (threads, priority) = threads_for(mode, hardware(app).cores);
    let words = crate::desktop::preferences(app).meeting_words;
    let mut tracks = vec![("others", wav.to_path_buf())];
    if let Some(mic) = crate::meeting::audio_of(dir, &format!("{id} (mic)")) { tracks.push(("me", mic)); }
    let mut device = DeviceChoice::new();
    let mut audio_s = 0.0_f64;
    let progress = crate::meeting::artifact(wav, id, "progress.json");
    let stamps: Vec<_> = tracks.iter().map(|(_,p)| fs::metadata(p).map(|m| (m.len(), m.modified().ok())).ok()).collect();
    let live_path = crate::meeting::artifact(wav,id,"live.json");
    let draft: LiveDraft = fs::read(&live_path).ok().and_then(|b| serde_json::from_slice::<LiveDraft>(&b).ok())
        .filter(|d| d.model == model.id && d.language == language && d.mic == (tracks.len() == 2)).unwrap_or_default();
    let prefix = draft.seconds;
    let prefix_voices = last_voice(&draft.segments);
    let weights = fs::metadata(&model_file).map_err(error)?;
    let signature = format!("5:{prefix}:{}:{}:{:?}:{language}:{words:?}:{stamps:?}", model.id,weights.len(),weights.modified().ok());
    let mut checkpoint: Checkpoint = fs::read(&progress).ok().and_then(|b| serde_json::from_slice::<Checkpoint>(&b).ok()).filter(|c| c.signature == signature).unwrap_or_else(|| Checkpoint { segments:draft.segments, languages:draft.languages, ..Default::default() });
    checkpoint.signature = signature;
    let mut batch = 0;
    for (speaker, track) in tracks {
        let mut offset = prefix as f64;
        // Voices are told apart over the whole track at once: window by window, one person got a new number in each.
        let turns = match (speaker, voice_parts(app)) {
            ("others", Some((exe, seg, emb))) => {
                job_set(app, 30, "Telling voices apart");
                let whole = work.path().join("voices.wav");
                let mut convert = Command::new(&ffmpeg.0);
                convert.args(["-nostdin", "-loglevel", "error", "-y", "-i"]).arg(&track).args(["-vn", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"]).arg(&whole);
                run_worker(app, convert, priority, &|_| {})?;
                let turns = diarize(app, &exe, &seg, &emb, &whole, threads, priority);
                let _ = fs::remove_file(&whole);
                turns
            }
            _ => Vec::new(),
        };
        let mut voices: Vec<_> = turns.iter().map(|turn| turn.2).collect();
        voices.sort_unstable();
        voices.dedup();
        loop {
            if job_cancelled() { return Err("Cancelled.".into()); }
            let chunk = tempfile::tempdir_in(work.path()).map_err(error)?;
            let input = chunk.path().join("part.wav");
            let mut convert = Command::new(&ffmpeg.0);
            convert.args(["-nostdin", "-loglevel", "error", "-ss", &format!("{offset:.6}"), "-i"]).arg(&track)
                 .args(["-t", "630", "-vn", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le", "-fflags", "+bitexact"]).arg(&input);
            run_worker(app, convert, priority, &|_| {})?;
            let bytes = fs::metadata(&input).map_err(error)?.len().saturating_sub(44);
            if bytes == 0 { break; }
            let duration = bytes as f64 / 32000.0;
            let clips = chunk.path().join("speech");
            fs::create_dir(&clips).map_err(error)?;
            let mut detect = Command::new(exe);
            detect.arg("vad").arg(&vad).args(["--format", "json", "--device", "cpu", "--min-silence-duration-ms", "500", "--max-speech-duration-s", "28", "--split"]).arg(&clips).arg(&input);
            let detection: Detection = serde_json::from_str(run_worker(app, detect, priority, &|_| {})?.trim()).map_err(error)?;
            let mut files = fs::read_dir(&clips).map_err(error)?.map(|f| f.map(|e| e.path())).collect::<Result<Vec<_>, _>>().map_err(error)?;
            files.sort();
            if files.len() != detection.regions.len() { return Err("Speech regions do not match the audio clips.".into()); }
            // Decode 30 seconds past the nominal boundary. A crossing utterance is heard whole in
            // the next window; its absolute start is reused as that window's offset.
            let more = duration >= 629.999;
            let count = if more { detection.regions.partition_point(|r| r.end <= 600.0) } else { files.len() };
            let advance = if more { detection.regions.get(count).map_or(600.0, |r| r.start.min(600.0)) } else { duration };
            if advance <= 0.0 { return Err("Speech detector could not advance the timeline.".into()); }
            // A region where the voice changes (people answer each other with no pause) is cut there, so one line holds one person.
            let mut pieces: Vec<(PathBuf, Region)> = Vec::with_capacity(count);
            for (n, (path, r)) in files[..count].iter().zip(&detection.regions[..count]).enumerate() {
                let cuts = crate::local_ai::turn_changes(&turns, offset + r.start, offset + r.end);
                if cuts.is_empty() { pieces.push((path.clone(), *r)); continue; }
                let bounds: Vec<f64> = std::iter::once(r.start).chain(cuts.iter().map(|c| c - offset)).chain(std::iter::once(r.end)).collect();
                for (i, w) in bounds.windows(2).enumerate() {
                    let out = clips.join(format!("cut-{n:05}-{i}.wav"));
                    let mut cut = Command::new(&ffmpeg.0);
                    cut.args(["-nostdin", "-loglevel", "error", "-y", "-ss", &format!("{:.3}", w[0]), "-to", &format!("{:.3}", w[1]), "-i"]).arg(&input).args(["-c:a", "pcm_s16le"]).arg(&out);
                    run_worker(app, cut, priority, &|_| {})?;
                    pieces.push((out, Region { start: w[0], end: w[1] }));
                }
            }
            let (files, regions): (Vec<PathBuf>, Vec<Region>) = pieces.into_iter().unzip();
            for (paths, regions) in files.chunks(32).zip(regions.chunks(32)) {
                batch += 1;
                if batch <= checkpoint.completed { continue; }
                job_set(app, 35, &format!("Transcribing at {}", mmss(offset + regions[0].start)));
                let recognize = |device: &str| {
                    let mut cmd = Command::new(exe);
                    cmd.arg("asr").arg(&model_file).args(["--device", device, "--format", "json", "--threads", &threads.to_string()]);
                    if language != "auto" { cmd.args(["--language", language]); }
                    if !words.trim().is_empty() { cmd.args(["--prompt", &words]); }
                    cmd.args(paths);
                    run_worker(app, cmd, priority, &|_| {})
                };
                let on_gpu = device.gpu(app, weights.len());
                let output = device.run(on_gpu, |gpu| recognize(if gpu { "gpu" } else { "cpu" }))?;
                let rows = output.lines().filter(|s| !s.trim().is_empty()).map(serde_json::from_str::<Value>).collect::<Result<Vec<_>, _>>().map_err(error)?;
                if rows.len() != regions.len() { return Err("Incomplete transcript batch.".into()); }
                for (row, r) in rows.iter().zip(regions) {
                    let text = row["text"].as_str().ok_or("Missing transcript text.")?.trim();
                    if text.is_empty() { continue; }
                    if let Some(lang) = row["languages"].get(0).and_then(Value::as_str) { *checkpoint.languages.entry(lang.into()).or_default() += text.len(); }
                    let label = if voices.len() > 1 {
                        voice_at(&turns,offset+r.start,offset+r.end).and_then(|v| voices.iter().position(|x| *x == v)).map(|i| format!("p{}", prefix_voices + i + 1))
                    } else { None };
                    checkpoint.segments.push(Segment { id: String::new(), start: offset+r.start, end: offset+r.end, text: text.into(), speaker: label.unwrap_or_else(||speaker.into()) });
                }
                checkpoint.completed = batch;
                atomic_save(&progress, &serde_json::to_vec(&checkpoint).map_err(error)?)?;
            }
            offset += advance;
            if !more { break; }
        }
        audio_s = audio_s.max(offset);
    }
    let Checkpoint { mut segments, languages, .. } = checkpoint;
    segments.sort_by(|a,b| a.start.total_cmp(&b.start));
    for (i,s) in segments.iter_mut().enumerate() { s.id = format!("seg-{}", i+1); }
    let language = if language == "auto" { languages.into_iter().max_by_key(|x| x.1).map(|x| x.0).unwrap_or_else(|| "auto".into()) } else { language.into() };
    let t = Transcript { id: id.into(), model: model.id.into(), language, created: now_ms(), audio_s, processing_s: started.elapsed().as_secs_f64(), segments, edited: false, names: Default::default() };
    save_transcript(wav, &t)?;
    let _ = fs::remove_file(progress);
    let _ = fs::remove_file(live_path);
    Ok(t)
}


#[cfg(test)]
#[test]
fn integrated_gpu_checks_shared_memory() {
    let devices = json!({"devices":[{"kind":"igpu","memory_free":6000000000u64}]});
    assert_eq!(device_fits(&devices,2000000000,1900000000),Some(false));
    assert_eq!(device_fits(&devices,2000000000,4000000000),Some(true));
    assert_eq!(device_fits(&json!({"devices":[{"kind":"cpu"}]}),100,4000000000),None);
}
#[cfg(test)]
#[test]
fn gpu_failure_retries_only_the_current_batch() {
    STOP_JOB.store(false, Ordering::SeqCst);
    let mut device = DeviceChoice::new();
    let mut calls = Vec::new();
    for batch in 1..=3 {
        device.run(true, |gpu| {
            calls.push((batch,gpu));
            if batch == 2 && gpu { Err("out of memory".into()) } else { Ok(()) }
        }).unwrap();
    }
    assert_eq!(calls,[(1,true),(2,true),(2,false),(3,true)]);
}
#[cfg(all(test, win))]
#[test]
#[ignore = "needs SORA_MEETING_TEST_ROOT with verified model files and SORA_MEETING_TEST_WAV"]
fn actual_meeting_packages() {
    let root = PathBuf::from(std::env::var_os("SORA_MEETING_TEST_ROOT").expect("isolated test folder"));
    let audio = PathBuf::from(std::env::var_os("SORA_MEETING_TEST_WAV").expect("test audio"));
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default().any_thread().build(context).unwrap();
    let handle = app.handle();
    let test_model = std::env::var("SORA_MEETING_TEST_MODEL").unwrap();
    let model = part(&test_model).unwrap();
    // Exercise Sora's HTTP stack and Range resume on a real pinned model, isolated from installed packs.
    let check = tempfile::tempdir_in(&root).unwrap();
    let vad = part("speech-vad").unwrap();
    let bytes = fs::read(file_of(handle, vad).unwrap()).unwrap();
    let dest = check.path().join("detector.gguf");
    fs::write(dest.with_extension("part"), &bytes[..32768]).unwrap();
    tauri::async_runtime::block_on(fetch(handle, vad, &dest)).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), bytes);
    fs::rename(&dest, dest.with_extension("part")).unwrap();
    tauri::async_runtime::block_on(fetch(handle, vad, &dest)).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), bytes);
    let engine = engine_exe(handle, "speech-engine").unwrap();
    let folder = tempfile::tempdir_in(root).unwrap();
    let id = "Meeting";
    let dir = folder.path().join(id);
    fs::create_dir_all(dir.join("data")).unwrap();
    let wav = dir.join("Meeting.wav");
    fs::copy(audio, &wav).unwrap();
    begin("transcript", id).unwrap();
    let t = run(handle,id,&wav,model,&engine,"auto","balanced").unwrap();
    end(handle);
    assert!(t.segments.iter().any(|s| s.text.to_lowercase().contains("country")));
    assert!(t.segments.windows(2).all(|ss| ss[1].start >= ss[0].start));
    assert!(dir.join("Transkrip.txt").is_file());
    if t.audio_s > 7100.0 { assert!(t.segments.iter().any(|s| s.start > 590.0 && s.start < 630.0 && s.text.to_lowercase().contains("virtual")), "Indonesian utterance across file boundary"); assert!(t.segments.iter().any(|s| s.start > 7189.0 && s.text.to_lowercase().contains("country")), "last utterance survived"); }
    let summary = if model.id == "asr-0.6b" { "qwen35-2b" } else { "qwen35-4b" };
    begin("summary", id).unwrap();
    let out = summarize(handle,id,&wav,&t,part(summary).unwrap(),&engine_exe(handle,"llama-engine").unwrap(),"balanced").unwrap();
    end(handle);
    assert!(out["summary"].is_object());
    assert!(dir.join("Notulen.md").is_file());
    assert!(dir.join("data/transcript.json").is_file() && dir.join("data/summary.json").is_file());
    if t.audio_s < 60.0 {
        let tools = crate::convert::engines::Engine::Ffmpeg.prepare(&std::env::var_os("SORA_MEETING_TEST_ROOT").map(PathBuf::from).unwrap()).unwrap();
        let archive = crate::meeting::compress_file(&tools.0,&wav).unwrap();
        assert_eq!(archive,dir.join("Rekaman.opus"));
        assert_eq!(crate::meeting::audio_of(&dir,id).unwrap(),archive);
    }
    eprintln!("{}: {} segments, {:.1}s audio, {:.2}s ASR, summary {}", model.id,t.segments.len(),t.audio_s,t.processing_s,summary);
}

#[cfg(all(test, win))]
#[test]
#[ignore = "needs isolated SORA_MEETING_TEST_ROOT and SORA_MEETING_TEST_FILES containing downloaded artifacts"]
fn installs_verified_meeting_downloads() {
    let sources = PathBuf::from(std::env::var_os("SORA_MEETING_TEST_FILES").unwrap());
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default().any_thread().build(context).unwrap();
    let handle = app.handle();
    assert!(std::env::var_os("SORA_MEETING_TEST_ROOT").is_some());
    for (id, name) in [
        ("speech-engine", "speech.zip"), ("speech-vad", "vad.gguf"),
        ("speaker-engine","speaker-engine"), ("speaker-seg","speaker-seg"), ("speaker-voice","speaker-voice"),
        ("asr-0.6b","Qwen3-ASR-0.6B-Q8_0.gguf"), ("asr-1.7b","Qwen3-ASR-1.7B-Q8_0.gguf"),
        ("llama-engine","llama-engine"), ("llama-vulkan","llama-vulkan"),
        ("qwen35-2b","qwen35-2b"), ("qwen35-4b","qwen35-4b"),
    ] {
        let p = part(id).unwrap();
        let dest = file_of(handle,p).unwrap();
        fs::copy(sources.join(name), dest.with_extension("part")).unwrap();
        tauri::async_runtime::block_on(fetch(handle,p,&dest)).unwrap();
        if p.kind == "engine" { unpack(handle,p,&dest).unwrap(); }
        assert!(installed(handle,p), "{}", id);
    }
}

#[cfg(all(test, win))]
#[test]
#[ignore = "requires SORA_MEETING_TEST_ROOT and a 48 kHz stereo fixture with speech before and after 20s"]
fn live_preview_and_tail_with_real_asr() {
    let root = PathBuf::from(std::env::var_os("SORA_MEETING_TEST_ROOT").unwrap());
    let input = fs::read(std::env::var_os("SORA_MEETING_TEST_WAV").unwrap()).unwrap();
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default().any_thread().build(context).unwrap();
    let handle = app.handle();
    let work = tempfile::tempdir_in(root).unwrap();
    let dir = work.path().join("Meeting");
    fs::create_dir_all(dir.join("data")).unwrap();
    let wav = dir.join("Meeting.wav");
    let mut writer = crate::meeting::WavWriter::create(&wav).unwrap();
    let frame = 48000 * 4;
    writer.write(&input[44..44+20*frame]).unwrap();
    let caption = Mutex::new(String::new());
    let draft_path = dir.join("data/live.json");
    let start = Instant::now();
    live_transcript(handle,"Meeting",&wav,false,&caption, || draft_path.exists() || start.elapsed() > Duration::from_secs(120));
    let draft: LiveDraft = serde_json::from_slice(&fs::read(&draft_path).unwrap()).unwrap();
    assert_eq!(draft.seconds,20);
    assert!(caption.lock().unwrap().to_lowercase().contains("country"));
    assert!(!wav.exists(), "caption arrived before recording finished");
    writer.write(&input[44+20*frame..]).unwrap();
    writer.finish().unwrap();
    let exe = engine_exe(handle,"speech-engine").unwrap();
    begin("transcript","Meeting").unwrap();
    let t = run(handle,"Meeting",&wav,part("asr-0.6b").unwrap(),&exe,"auto","eco").unwrap();
    end(handle);
    assert_eq!(t.segments.iter().filter(|s| s.start < 20.0).count(),draft.segments.len());
    assert!(t.segments.iter().any(|s| s.start >= 20.0 && s.text.to_lowercase().contains("country")));
    assert!(dir.join("Transkrip.txt").is_file() && !draft_path.exists());
}
