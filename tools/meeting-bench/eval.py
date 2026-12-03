"""eval.py NAME CASES(abc|def|abcdef) [--model ID] [--rules FILE] [--args "..."]: run summaries, score, sample memory."""
import argparse, json, os, shutil, subprocess, tempfile, threading, time
from pathlib import Path
from cases import CASES

here = Path(__file__).parent
p = argparse.ArgumentParser()
p.add_argument("name"); p.add_argument("cases"); p.add_argument("--model", default="qwen35-4b"); p.add_argument("--rules"); p.add_argument("--args", default="")
cfg = p.parse_args()
out = Path(os.environ.get("SORA_BENCH_WORK") or Path(tempfile.gettempdir()) / "sora-meeting-bench") / "runs" / cfg.name
shutil.rmtree(out, ignore_errors=True); out.mkdir(parents=True)
for key in cfg.cases:
    lang, lines, _ = CASES[key]
    segs = [{"id": f"seg-{i+1}", "start": i * 6.0, "end": i * 6.0 + 5, "text": text, "speaker": who} for i, (who, text) in enumerate(lines)]
    names = {"p2": "Rina"} if False else {}
    if key == "c": names = {"p2": "Rina"}
    t = {"id": key, "model": "test", "language": lang, "created": 0, "audio_s": len(lines) * 6, "processing_s": 0, "segments": segs, "edited": False, "names": names}
    (out / f"{key}.transcript.json").write_text(json.dumps(t, ensure_ascii=False), encoding="utf-8")

from sample import Sampler
env = dict(os.environ, SORA_BENCH_DIR=str(out), SORA_BENCH_MODEL=cfg.model, SORA_BENCH_ARGS=cfg.args)
env.pop("SORA_MEETING_TEST_ROOT", None)
if cfg.rules: env["SORA_BENCH_RULES"] = str(Path(cfg.rules).resolve())
if os.environ.get("SORA_BENCH_ROOT"): env["SORA_MEETING_TEST_ROOT"] = os.environ["SORA_BENCH_ROOT"]
sampler = Sampler(0.25); sampler.__enter__()
run = subprocess.run(["cargo", "test", "--release", "--locked", "bench_summaries", "--", "--ignored"], env=env, cwd=here.parents[1], capture_output=True, text=True, errors="replace")
sampler.__exit__()
if run.returncode: print((run.stdout + run.stderr)[-1500:]); raise SystemExit(1)

low = lambda s: (s or "").lower()
def match(items, field, keys, used):
    for i, item in enumerate(items):
        if i not in used and all(k in low(item.get(field)) for k in keys):
            used.add(i); return item
    return None
totals = dict(d=0, d_all=0, a=0, a_all=0, owner=0, owner_all=0, due=0, due_all=0, q=0, q_all=0, extra=0, wrong_owner=0)
seconds = 0
for key in cfg.cases:
    r = json.loads((out / f"{key}.out.json").read_text(encoding="utf-8")); seconds += r["seconds"]
    s, gold = r["summary"], CASES[key][2]
    miss = []
    used_d, used_a, used_q = set(), set(), set()
    for keys in gold["decisions"]:
        totals["d_all"] += 1
        # A decision already listed as a task still reached the reader.
        got = match(s.get("decisions", []), "text", keys, used_d)
        if got: totals["d"] += 1
        else: miss.append("decision " + "+".join(keys))
    for keys, owner, due in gold["actions"]:
        totals["a_all"] += 1
        got = match(s.get("actionItems", []), "task", keys, used_a)
        if not got: miss.append("task " + "+".join(keys)); continue
        totals["a"] += 1
        if owner:
            totals["owner_all"] += 1
            if low(got.get("owner")) == low(owner): totals["owner"] += 1
            else: miss.append(f"owner {keys[0]}: {got.get('owner')} (want {owner})")
        if got.get("owner") and (not owner or low(got.get("owner")) != low(owner)): totals["wrong_owner"] += 1
        if due:
            totals["due_all"] += 1
            if due in low(got.get("deadline")): totals["due"] += 1
            else: miss.append(f"due {keys[0]}: {got.get('deadline')} (want {due})")
    for keys in gold.get("questions", []):
        totals["q_all"] += 1
        if match(s.get("openQuestions", []), "text", keys, used_q): totals["q"] += 1
        else: miss.append("question " + keys[0])
    extra = [x.get("text") or x.get("task") for k, u in (("decisions", used_d), ("actionItems", used_a)) for i, x in enumerate(s.get(k, [])) if i not in u]
    totals["extra"] += len(extra)
    print(f"  {key}: miss={miss}" + (f" extra={extra}" if extra else "") + (f" ERROR {s['error']}" if "error" in s else ""))
found = totals["d"] + totals["a"] + totals["q"] + totals["owner"] + totals["due"]
asked = totals["d_all"] + totals["a_all"] + totals["q_all"] + totals["owner_all"] + totals["due_all"]
print(json.dumps({"run": cfg.name, "score_percent": round(100 * found / asked, 1), "decisions": f"{totals['d']}/{totals['d_all']}", "tasks": f"{totals['a']}/{totals['a_all']}",
                  "owners": f"{totals['owner']}/{totals['owner_all']}", "deadlines": f"{totals['due']}/{totals['due_all']}", "questions": f"{totals['q']}/{totals['q_all']}",
                  "wrong_owner": totals["wrong_owner"], "extra_items": totals["extra"], "seconds_per_meeting": round(seconds / len(cfg.cases), 1), **sampler.report()}))
