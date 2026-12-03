"""python score.py LANG: word error rate, speakers found and summary key score for a field run."""
import json, os, re, sys, tempfile
from pathlib import Path

here = Path(os.environ.get("SORA_BENCH_WORK") or Path(tempfile.gettempdir()) / "sora-meeting-bench") / "field"
lang = sys.argv[1]
ref = json.loads((here / f"{lang}.ref.json").read_text(encoding="utf-8"))
t = json.loads((here / f"{lang}.transcript.json").read_text(encoding="utf-8"))
res = json.loads((here / f"{lang}.result.json").read_text(encoding="utf-8"))
words = lambda s: re.findall(r"[^\W_]+", s.casefold())

def wer(r, h):
    row = list(range(len(h) + 1))
    for i, w in enumerate(r, 1):
        new = [i]
        for j, o in enumerate(h, 1):
            new.append(min(new[-1] + 1, row[j] + 1, row[j - 1] + (w != o)))
        row = new
    return row[-1] / max(1, len(r))

r = words(" ".join(text for _, text in ref["lines"]))
h = words(" ".join(s["text"] for s in t["segments"]))
speakers = sorted({s.get("speaker") for s in t["segments"]})
s, key = res["summary"], ref["key"]
low = lambda x: (x or "").lower()
found = asked = 0; miss = []
used = set()
for keys in key["decisions"]:
    asked += 1
    hit = next((i for i, d in enumerate(s.get("decisions", [])) if i not in used and all(k in low(d.get("text")) for k in keys)), None)
    if hit is None: miss.append("decision " + keys[0])
    else: used.add(hit); found += 1
used = set()
for keys, owner, due in key["actions"]:
    asked += 1 + bool(owner) + bool(due)
    hit = next((a for i, a in enumerate(s.get("actionItems", [])) if i not in used and all(k in low(a.get("task")) for k in keys) and not used.add(i)), None)
    if hit is None: miss.append("task " + keys[0]); continue
    found += 1
    if owner:
        # Voice numbers depend on diarization; any Person N counts for an unnamed speaker, a name must match.
        ok = low(hit.get("owner")) == low(owner) or (owner.startswith("Person") and low(hit.get("owner")).startswith("person"))
        found += ok
        if not ok: miss.append(f"owner {keys[0]}: {hit.get('owner')} (want {owner})")
    if due:
        ok = due in low(hit.get("deadline")); found += ok
        if not ok: miss.append(f"due {keys[0]}: {hit.get('deadline')}")
for keys in key.get("questions", []):
    asked += 1
    if any(all(k in low(q.get("text")) for k in keys) for q in s.get("openQuestions", [])): found += 1
    else: miss.append("question " + keys[0])
extra = len(s.get("decisions", [])) + len(s.get("actionItems", [])) - len(key["decisions"]) - len(key["actions"])
print(json.dumps({"lang": lang, "wer_percent": round(100 * wer(r, h), 1), "speakers_found": len(speakers), "speakers_real": 5,
                  "summary_percent": round(100 * found / asked, 1), "miss": miss, "extra_items": extra,
                  "asr_s": round(res.get("asr_s", 0), 1), "summary_s": round(res.get("summary_s", 0), 1)}, ensure_ascii=False))
