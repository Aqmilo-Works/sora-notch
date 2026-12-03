"""Samples the AI engines while a benchmark runs: CPU (% of the whole processor), RAM, GPU load and VRAM. Needs psutil."""
import subprocess, threading, time
import psutil

ENGINES = {"speech.exe": "speech", "llama-completion.exe": "llama", "sherpa-onnx-offline-speaker-diarization.exe": "voices"}

def gpu():
    try:
        out = subprocess.check_output(["nvidia-smi", "--query-gpu=memory.used,utilization.gpu", "--format=csv,noheader,nounits"], text=True)
        used, load = (int(x) for x in out.split(",")[:2])
        return used, load
    except Exception:
        return 0, 0

class Sampler:
    def __init__(self, every=0.5):
        self.every, self.stop, self.rows = every, threading.Event(), []
        self.base_vram = gpu()[0]
        self.cores = psutil.cpu_count()
        self.thread = threading.Thread(target=self.run, daemon=True)
    def __enter__(self):
        self.thread.start(); return self
    def __exit__(self, *_):
        self.stop.set(); self.thread.join()
    def run(self):
        seen = {}
        while not self.stop.is_set():
            row = {k: [0.0, 0.0] for k in ENGINES.values()}
            for p in psutil.process_iter(["name"]):
                kind = ENGINES.get((p.info["name"] or "").lower())
                if not kind: continue
                try:
                    proc = seen.setdefault(p.pid, p)
                    row[kind][0] += proc.cpu_percent(None) / self.cores
                    row[kind][1] += proc.memory_info().rss / 2**20
                except psutil.Error:
                    pass
            vram, load = gpu()
            self.rows.append((row, vram, load))
            time.sleep(self.every)
    def report(self):
        out = {"vram_added_MiB": max((r[1] for r in self.rows), default=0) - self.base_vram}
        for kind in ENGINES.values():
            busy = [r for r in self.rows if r[0][kind][1] > 0]
            if not busy: continue
            cpu = [r[0][kind][0] for r in busy]
            out[kind] = {"cpu_avg_pct": round(sum(cpu) / len(cpu)), "cpu_peak_pct": round(max(cpu)), "ram_peak_MiB": round(max(r[0][kind][1] for r in busy)),
                         "gpu_avg_pct": round(sum(r[2] for r in busy) / len(busy)), "seconds": round(len(busy) * self.every)}
        return out
