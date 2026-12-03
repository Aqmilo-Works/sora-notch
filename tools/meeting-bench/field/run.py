"""python run.py LANG: copies LANG.wav to long.wav, runs the real pipeline (transcript, voices, summary) with sampling, then removes the test."""
import json, os, shutil, subprocess, sys, tempfile, threading, time
from pathlib import Path

here = Path(os.environ.get("SORA_BENCH_WORK") or Path(tempfile.gettempdir()) / "sora-meeting-bench") / "field"
project = Path(__file__).resolve().parents[3]
source = project / "src" / "meeting_qwen.rs"
original = source.read_bytes()
TEST = r'''
#[cfg(test)]
#[test]
#[ignore = "temporary benchmark"]
fn bench_long() {
    let root = PathBuf::from(std::env::var_os("SORA_MEETING_TEST_ROOT").unwrap());
    let here = PathBuf::from(std::env::var_os("SORA_BENCH_DIR").unwrap());
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default().any_thread().build(context).unwrap();
    let handle = app.handle();
    let folder = tempfile::tempdir_in(&root).unwrap();
    let dir = folder.path().join("Meeting");
    fs::create_dir_all(dir.join("data")).unwrap();
    let wav = dir.join("Meeting.wav");
    fs::rename(here.join("long.wav"), &wav).unwrap();
    begin("transcript", "Meeting").unwrap();
    let started = std::time::Instant::now();
    let lang = std::env::var("SORA_BENCH_LANG").unwrap();
    let t = run(handle, "Meeting", &wav, part(&std::env::var("SORA_BENCH_ASR").unwrap()).unwrap(), &engine_exe(handle, "speech-engine").unwrap(), &lang, &std::env::var("SORA_BENCH_MODE").unwrap());
    let asr = started.elapsed().as_secs_f64();
    end(handle);
    fs::rename(&wav, here.join("long.wav")).unwrap();
    let t = t.unwrap();
    fs::write(here.join("transcript.json"), serde_json::to_vec(&t).unwrap()).unwrap();
    fs::write(here.join("asr.txt"), format!("{asr}")).unwrap();
    begin("summary", "Meeting").unwrap();
    let started = std::time::Instant::now();
    let out = summarize(handle, "Meeting", &wav, &t, part(&std::env::var("SORA_BENCH_SUMMARY").unwrap()).unwrap(), &engine_exe(handle, "llama-engine").unwrap(), &std::env::var("SORA_BENCH_MODE").unwrap());
    let seconds = started.elapsed().as_secs_f64();
    end(handle);
    let result = json!({ "asr_s": asr, "summary_s": seconds, "summary": out.map(|v| v["summary"].clone()).unwrap_or_else(|e| json!({ "error": e })) });
    fs::write(here.join("result.json"), serde_json::to_vec_pretty(&result).unwrap()).unwrap();
}
'''
LANG = sys.argv[1]
shutil.copyfile(here / f"{LANG}.wav", here / "long.wav")
root = Path(os.environ["SORA_BENCH_ROOT"]) if os.environ.get("SORA_BENCH_ROOT") else here / "root"
models = Path(os.environ["APPDATA"]) / "com.nook.desktop" / "local-ai"
if not os.environ.get("SORA_BENCH_ROOT") and not root.exists():
    shutil.copytree(models, root, copy_function=os.link)
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sample import Sampler
try:
    source.write_bytes(original + TEST.encode())
    env = dict(os.environ, SORA_BENCH_ASR=os.environ.get("SORA_BENCH_ASR", "asr-1.7b"), SORA_BENCH_SUMMARY=os.environ.get("SORA_BENCH_SUMMARY", "qwen35-4b"), SORA_BENCH_MODE=os.environ.get("SORA_BENCH_MODE", "balanced"), SORA_MEETING_TEST_ROOT=str(root), SORA_BENCH_DIR=str(here), SORA_BENCH_LANG=LANG)
    build = subprocess.run(["cargo", "test", "--release", "--locked", "bench_long", "--no-run"], cwd=project, capture_output=True, text=True, errors="replace")
    assert build.returncode == 0, build.stderr[-1500:]
    # The test is compiled in; the source goes back at once so no other build picks it up.
    exe = next(w.strip("()") for w in build.stderr.split() if w.startswith("(target") and w.endswith(".exe)"))
    source.write_bytes(original)
    sampler = Sampler(); sampler.__enter__()
    started = time.time()
    done = subprocess.run([str(project / exe), "bench_long", "--ignored", "--nocapture"], cwd=project, env=env, capture_output=True, text=True, errors="replace")
    sampler.__exit__()
    for n in ("transcript.json", "result.json", "asr.txt"): shutil.copyfile(here / n, here / f"{LANG}.{n}")
    print("exit", done.returncode, "total_s", round(time.time() - started))
    print("\n".join(l for l in (done.stdout + done.stderr).splitlines() if "panicked" in l or "Err" in l or "test result" in l)[:1500])
    print(json.dumps(sampler.report()))
finally:
    source.write_bytes(original)
    if not os.environ.get("SORA_BENCH_ROOT"): shutil.rmtree(root, ignore_errors=True)
