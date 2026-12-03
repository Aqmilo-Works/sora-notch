"""Benchmark installed Sora ASR engines on the same labeled WAVs (Windows, no downloads)."""
import argparse
import csv
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time
import wave


class MemoryCounters(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
        (name, ctypes.c_size_t) for name in ("peak", "current", "peak_paged", "paged",
                                              "peak_nonpaged", "nonpaged", "pagefile", "peak_pagefile")]


def word_error(reference, actual):
    ref, hyp = [re.findall(r"[^\W_]+", text.casefold()) for text in (reference, actual)]
    costs = list(range(len(hyp) + 1))
    for i, word in enumerate(ref, 1):
        row = [i]
        for j, other in enumerate(hyp, 1):
            row.append(min(row[-1]+1, costs[j]+1, costs[j-1]+(word != other)))
        costs = row
    return round(100 * costs[-1] / max(1, len(ref)), 2)


def measure(args, cwd):
    started = time.perf_counter()
    with subprocess.Popen(args, cwd=cwd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, encoding="utf-8", errors="replace") as proc:
        out, err = proc.communicate()
        elapsed = time.perf_counter() - started
        if proc.returncode:
            raise RuntimeError(err[-400:])
        handle = wintypes.HANDLE(int(proc._handle))
        counters = MemoryCounters()
        counters.cb = ctypes.sizeof(counters)
        if not ctypes.windll.psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb):
            raise ctypes.WinError()
        times = [wintypes.FILETIME() for _ in range(4)]
        if not ctypes.windll.kernel32.GetProcessTimes(handle, *[ctypes.byref(t) for t in times]):
            raise ctypes.WinError()
        cpu = sum((t.dwHighDateTime << 32) + t.dwLowDateTime for t in times[2:]) / 1e7
        return out, err, round(elapsed, 3), round(cpu, 3), round(counters.peak / 2**20, 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--models", type=Path, required=True, help="Sora local-ai directory")
    parser.add_argument("--whisper-vulkan", type=Path, required=True, help="folder containing ggml-vulkan.dll")
    parser.add_argument("--sample", nargs=3, action="append", required=True, metavar=("LANG", "WAV", "REFERENCE_TXT"))
    parser.add_argument("--output", type=Path, required=True)
    cfg = parser.parse_args()
    models = cfg.models.resolve()
    speech = next((models/"speech-engine").rglob("speech.exe"))
    whisper = next((models/"whisper-engine").rglob("whisper-cli.exe"))
    with cfg.output.open("w", newline="", encoding="utf-8-sig") as f, tempfile.TemporaryDirectory() as tmp:
        writer = csv.writer(f)
        writer.writerow(["language", "model", "device_requested", "audio_s", "elapsed_s", "cpu_s",
                         "peak_process_working_set_MiB", "word_error_percent", "transcript"])
        for lang, source, truth in cfg.sample:
            audio = Path(source).resolve()
            with wave.open(str(audio)) as wav:
                seconds = wav.getnframes() / wav.getframerate()
            reference = Path(truth).read_text(encoding="utf-8-sig")
            for model in ("whisper-base-q5", "whisper-small", "whisper-turbo", "asr-0.6b", "asr-1.7b"):
                qwen = model.startswith("asr-")
                weights = models/(model + (".gguf" if qwen else ".bin"))
                if not weights.exists():
                    continue
                for device in ("cpu", "gpu"):
                    if qwen:
                        cmd = [speech, "asr", weights, "--device", device, "--threads", "4", "--language", lang,
                               "--format", "json", audio]
                        out, err, elapsed, cpu, peak = measure(cmd, speech.parent)
                        transcript = json.loads(out)["text"]
                    else:
                        dest = Path(tmp)/"transcript"
                        cmd = [whisper, "-m", weights, "-f", audio, "-l", lang, "-t", "4", "-otxt", "-of", dest]
                        if device == "cpu":
                            cmd.append("-ng")
                        _, err, elapsed, cpu, peak = measure(cmd, whisper.parent if device == "cpu" else cfg.whisper_vulkan.resolve())
                        if device == "gpu" and not re.search(r"using Vulkan|using Vulkan\d+ backend", err, re.I):
                            raise RuntimeError("Whisper did not confirm Vulkan: " + err[:900])
                        transcript = dest.with_suffix(".txt").read_text(encoding="utf-8").strip()
                    writer.writerow([lang, model, device, round(seconds, 3), elapsed, cpu, peak,
                                     word_error(reference, transcript), transcript])
                    f.flush()


if __name__ == "__main__":
    main()

