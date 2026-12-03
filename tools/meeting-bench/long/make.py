"""A one-hour Indonesian meeting: varied small talk about work, with points planted at known places."""
import asyncio, itertools, os, random, subprocess, sys, tempfile, wave
from pathlib import Path
import edge_tts

here = Path(os.environ.get("SORA_BENCH_WORK") or Path(tempfile.gettempdir()) / "sora-meeting-bench") / "long"
here.mkdir(parents=True, exist_ok=True)
ffmpeg = sys.argv[1]
VOICES = ["id-ID-ArdiNeural", "id-ID-GadisNeural"]
topics = ["laporan penjualan", "tampilan aplikasi", "keluhan pelanggan", "stok gudang", "jadwal tim", "kontrak pemasok", "pelatihan karyawan baru",
          "materi promosi", "kinerja server", "proses pengiriman", "dokumen pajak", "rencana pameran", "survei kepuasan", "sistem kasir", "anggaran operasional"]
shapes = ["Soal {t}, minggu lalu kondisinya masih mirip dengan sebelumnya.", "Menurut saya {t} perlu kita pantau sedikit lebih sering.",
          "Saya sudah lihat {t}, secara umum tidak ada hal yang mendesak.", "Ada beberapa catatan kecil tentang {t} dari tim lapangan.",
          "Untuk {t}, angkanya naik turun tetapi masih wajar.", "Kemarin kami sempat berdiskusi panjang mengenai {t}.",
          "Kalau dilihat dari {t}, polanya hampir sama dengan bulan lalu.", "Beberapa orang bertanya kenapa {t} terasa lambat belakangan ini."]
pool = [s.format(t=t) for s in shapes for t in topics]
# (position 0..1, [(speaker, line)]): what a summary must keep.
PLANTS = [
    (0.02, [(0, "Kita mulai dari hal penting. Sudah diputuskan, acara tahunan perusahaan diadakan di Bandung.")]),
    (0.05, [(0, "Rina, tolong kirim undangan ke semua cabang paling lambat hari Senin."), (1, "Baik, saya kirim.")]),
    (0.30, [(0, "Kita putuskan harga paket dasar naik menjadi seratus ribu rupiah."), (1, "Setuju.")]),
    (0.48, [(1, "Laporan keuangan kuartal ini belum lengkap."), (0, "Kapan bisa selesai?"), (1, "Hari Jumat, saya yang akan mengerjakannya.")]),
    (0.62, [(0, "Apakah kantor cabang Surabaya jadi dibuka tahun depan?"), (1, "Itu belum ada keputusan, kita tunggu direksi.")]),
    (0.80, [(0, "Setelah dihitung ulang, lokasi acara tahunan kita ganti ke Bogor, bukan Bandung."), (1, "Oke, Bogor.")]),
    (0.93, [(0, "Satu hal lagi, tolong catat perbaikan sistem pembayaran sebagai prioritas utama."), (0, "Budi, tolong siapkan daftar peserta besok.")]),
    (0.98, [(1, "Anggaran acara maksimal lima puluh juta, itu sudah final.")]),
]

async def say(text, voice, out):
    for attempt in range(4):
        try:
            await edge_tts.Communicate(text, VOICES[voice]).save(str(out)); return
        except Exception:
            await asyncio.sleep(3 * (attempt + 1))
    raise RuntimeError(text)

def wav_of(mp3):
    out = mp3.with_suffix(".wav")
    if not out.exists():
        subprocess.run([ffmpeg, "-loglevel", "error", "-y", "-i", str(mp3), "-ar", "48000", "-ac", "2", "-c:a", "pcm_s16le", str(out)], check=True)
    with wave.open(str(out)) as w:
        return w.readframes(w.getnframes())

async def main():
    clips = here / "clips"; clips.mkdir(exist_ok=True)
    jobs = [(f"p{i}", line, i % 2) for i, line in enumerate(pool)] + [(f"g{i}-{j}", line, who) for i, (_, lines) in enumerate(PLANTS) for j, (who, line) in enumerate(lines)]
    for k in range(0, len(jobs), 6):
        await asyncio.gather(*[say(line, who, clips / f"{name}.mp3") for name, line, who in jobs[k:k + 6] if not (clips / f"{name}.mp3").exists()])
    audio = {name: wav_of(clips / f"{name}.mp3") for name, _, _ in jobs}
    random.seed(7)
    gap = b"\0" * (48000 * 4)
    target, rate = 3600, 48000 * 4
    order = itertools.chain.from_iterable(random.sample(range(len(pool)), len(pool)) for _ in itertools.count())
    plants, length, lines = list(PLANTS), 0, 0
    with wave.open(str(here / "long.wav"), "wb") as out:
        out.setnchannels(2); out.setsampwidth(2); out.setframerate(48000)
        index = 0
        while length / rate < target:
            if plants and length / rate >= plants[0][0] * target:
                for j, _ in enumerate(plants[0][1]):
                    data = audio[f"g{index}-{j}"] + gap; out.writeframes(data); length += len(data); lines += 1
                plants.pop(0); index += 1
                continue
            data = audio[f"p{next(order)}"] + gap; out.writeframes(data); length += len(data); lines += 1
        assert not plants
    print("ok", round(length / rate / 60, 1), "min", lines, "lines")

asyncio.run(main())
