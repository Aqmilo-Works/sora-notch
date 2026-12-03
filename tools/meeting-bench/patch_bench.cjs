// Temporary: lets the benchmark swap the rules and add llama args, and adds the summary benchmark test.
const fs = require('fs'), f = 'src/local_ai.rs';
let t = fs.readFileSync(f, 'utf8').replace(/\r\n/g, '\n');
const sw = (a, b) => { if (t.split(a).length !== 2) throw new Error(a); t = t.replace(a, () => b); };
sw('    format!("<|im_start|>system\\n{SUMMARY_RULES}<|im_end|>', '    let rules = std::env::var("SORA_BENCH_RULES").ok().map(|p| fs::read_to_string(p).unwrap()).unwrap_or_else(|| SUMMARY_RULES.to_string());\n    format!("<|im_start|>system\\n{rules}<|im_end|>');
sw('            if gpu { cmd.args(["-ngl", "auto"]); }', '            if gpu { cmd.args(["-ngl", "auto"]); }\n            if let Ok(extra) = std::env::var("SORA_BENCH_ARGS") { cmd.args(extra.split_whitespace()); }');
t += `
#[cfg(test)]
#[test]
#[ignore = "temporary benchmark"]
fn bench_summaries() {
    let dir = PathBuf::from(std::env::var_os("SORA_BENCH_DIR").unwrap());
    let mut context = tauri::generate_context!();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default().any_thread().build(context).unwrap();
    let handle = app.handle();
    let model = part(&std::env::var("SORA_BENCH_MODEL").unwrap()).unwrap();
    for entry in fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".transcript.json")) {
        let t: Transcript = serde_json::from_slice(&fs::read(entry.path()).unwrap()).unwrap();
        let work = tempfile::tempdir().unwrap();
        let wav = work.path().join("x.wav");
        begin("summary", &t.id).unwrap();
        let started = std::time::Instant::now();
        let out = summarize(handle, &t.id, &wav, &t, model, &engine_exe(handle, "llama-engine").unwrap(), "balanced");
        let seconds = started.elapsed().as_secs_f64();
        end(handle);
        let result = json!({ "seconds": seconds, "summary": out.map(|v| v["summary"].clone()).unwrap_or_else(|e| json!({ "error": e })) });
        fs::write(dir.join(format!("{}.out.json", t.id)), serde_json::to_vec_pretty(&result).unwrap()).unwrap();
    }
}
`;
fs.writeFileSync(f, t);
