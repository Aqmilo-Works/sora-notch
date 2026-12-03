// Removes the temporary benchmark hooks, keeping the new rules, the promise rule and its test.
const fs = require('fs'), f = 'src/local_ai.rs';
let t = fs.readFileSync(f, 'utf8');
const nl = t.includes('\r\n') ? '\r\n' : '\n';
t = t.replace(/\r\n/g, '\n');
const sw = (a, b) => { if (t.split(a).length !== 2) throw new Error(a); t = t.replace(a, () => b); };
sw('    let rules = std::env::var("SORA_BENCH_RULES").ok().map(|p| fs::read_to_string(p).unwrap()).unwrap_or_else(|| SUMMARY_RULES.to_string());\n    format!("<|im_start|>system\\n{rules}<|im_end|>', '    format!("<|im_start|>system\\n{SUMMARY_RULES}<|im_end|>');
sw('\n            if let Ok(extra) = std::env::var("SORA_BENCH_ARGS") { cmd.args(extra.split_whitespace()); }', '');
let i = t.indexOf('#[ignore = "temporary benchmark"]'); if (i > 0) i = t.lastIndexOf('\n#[cfg(', t.lastIndexOf('#[test]', i));
if (i < 0) throw new Error('bench test');
t = t.slice(0, i);
fs.writeFileSync(f, t.replace(/\n/g, nl));
