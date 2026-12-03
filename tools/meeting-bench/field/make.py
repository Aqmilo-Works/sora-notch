"""Field-like meetings: five voices with accents, uneven loudness, interjections over speech, room echo, cafe noise
and a call codec. Writes <lang>.wav (48 kHz stereo), <lang>.ref.json (lines with speaker) for WER and the summary key."""
import asyncio, json, os, random, subprocess, sys, tempfile, wave
from pathlib import Path
import edge_tts

here = Path(os.environ.get("SORA_BENCH_WORK") or Path(tempfile.gettempdir()) / "sora-meeting-bench") / "field"
here.mkdir(parents=True, exist_ok=True)
ffmpeg = sys.argv[1]
MEETINGS = {
  # Indonesian text read by Javanese and Sundanese voices gives a regional accent; code-switching as in Jakarta offices.
  "id": (["id-ID-ArdiNeural", "jv-ID-SitiNeural", "su-ID-JajangNeural", "id-ID-GadisNeural", "jv-ID-DimasNeural"], [
    (0, "Oke, kita mulai ya. Eh, hari ini kita bahas persiapan pameran dagang bulan depan."),
    (1, "Iya. Jadi, um, booth kita sudah dapat di hall B, ukurannya enam kali enam meter."),
    (2, "Kemarin vendor dekorasi kirim penawaran, tapi harganya agak tinggi sih."),
    (0, "Berapa totalnya?"),
    (2, "Sekitar tiga puluh lima juta, belum termasuk listrik."),
    (3, "Menurut saya itu masih masuk akal, soalnya tahun lalu kita bayar lebih mahal."),
    (0, "Oke, kita putuskan pakai vendor dekorasi itu, anggarannya maksimal empat puluh juta."),
    (4, "Terus untuk brosur gimana? Yang lama masih pakai logo lama."),
    (0, "Pak Wahyu, tolong cetak brosur baru paling lambat hari Kamis."),
    (4, "Siap, saya urus."),
    (1, "Satu lagi, siapa yang jaga booth di hari pertama?"),
    (3, "Saya bisa, nanti saya ajak satu orang dari tim sales."),
    (2, "Apakah kita perlu bawa produk demo yang besar juga?"),
    (0, "Itu belum diputuskan, nanti kita cek dulu ukuran pintu hall-nya."),
    (1, "Oh iya, kemarin banyak customer nanya kenapa pengiriman telat."),
    (3, "Itu karena gudang lagi pindahan, sekarang sudah normal lagi kok."),
    (0, "Jadwal pameran tetap tanggal dua belas sampai empat belas, tidak berubah."),
    (4, "Oke, nanti saya kirim rangkuman ke grup WhatsApp setelah rapat ini."),
    (0, "Sip, terima kasih semuanya."),
  ], {"decisions": [["vendor"], ["dua belas"]], "actions": [(["brosur"], "Pak Wahyu", "kamis"), (["booth"], "Person 4", None), (["rangkuman"], "Person 5", None)], "questions": [["demo"]]}),
  # English with Indian, British, Australian, Nigerian voices and an Indonesian voice speaking English.
  "en": (["en-IN-PrabhatNeural", "en-GB-SoniaNeural", "en-AU-WilliamMultilingualNeural", "en-NG-EzinneNeural", "id-ID-ArdiNeural"], [
    (0, "Okay, let's get started. Um, today is about the trade show next month."),
    (1, "Right. So we got a booth in hall B, it's six by six metres."),
    (2, "The decoration vendor sent a quote yesterday, but it's a bit pricey."),
    (0, "What's the total?"),
    (2, "About thirty five hundred dollars, not including power."),
    (3, "I think that's fair, we paid more last year."),
    (0, "Okay, we'll go with that vendor, with a cap of four thousand dollars."),
    (4, "And the brochures? The old ones still have the old logo."),
    (0, "Ahmed, please print the new brochures by Thursday."),
    (4, "Sure, I'll take care of it."),
    (1, "One more thing, who's covering the booth on the first day?"),
    (3, "I can do that, I'll bring someone from sales."),
    (2, "Do we need to bring the big demo unit as well?"),
    (0, "That's not decided yet, we need to check the size of the hall doors."),
    (1, "Oh, and a lot of customers asked why deliveries were late."),
    (3, "That was the warehouse move, it's back to normal now."),
    (0, "The show dates stay the same, the twelfth to the fourteenth."),
    (4, "Okay, I'll send a recap to the group chat after this call."),
    (0, "Great, thanks everyone."),
  ], {"decisions": [["vendor"], ["twelfth"]], "actions": [(["brochure"], "Ahmed", "thursday"), (["booth"], "Person 4", None), (["recap"], "Person 5", None)], "questions": [["demo"]]}),
}
BACKCHANNEL = {"id": ["iya", "hmm", "oke"], "en": ["yeah", "mm-hmm", "right"]}

async def say(text, voice, out):
    for attempt in range(4):
        try:
            await edge_tts.Communicate(text, voice).save(str(out))
            if out.stat().st_size > 0: return
        except Exception:
            pass
        out.unlink(missing_ok=True); await asyncio.sleep(3 * (attempt + 1))
    raise RuntimeError(text)

def pcm(mp3):
    wav = mp3.with_suffix(".wav")
    subprocess.run([ffmpeg, "-loglevel", "error", "-y", "-i", str(mp3), "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le", str(wav)], check=True)
    with wave.open(str(wav)) as w:
        return w.readframes(w.getnframes())

async def main():
    random.seed(11)
    clips = here / "clips"; clips.mkdir(exist_ok=True)
    import array
    for lang, (voices, lines, key) in MEETINGS.items():
        jobs = [(f"{lang}-{i:02}", text, voices[who]) for i, (who, text) in enumerate(lines)]
        jobs += [(f"{lang}-bc{j}", w, voices[(j + 1) % len(voices)]) for j, w in enumerate(BACKCHANNEL[lang])]
        for n, t, v in jobs:
            f = clips / f"{n}.mp3"
            if not f.exists() or f.stat().st_size == 0: await say(t, v, f)
        audio = {n: array.array("h", pcm(clips / f"{n}.mp3")) for n, _, _ in jobs}
        rate, track, pos, times = 16000, array.array("h"), 0, []
        gain = [1.0, 0.55, 1.25, 0.75, 0.9]                     # people sit at different distances from the mic
        for i, (who, _) in enumerate(lines):
            a = audio[f"{lang}-{i:02}"]
            # Next speaker often starts a little early (overlap) or after a pause.
            start = max(0, pos - int(rate * random.uniform(0.0, 0.35))) if i and random.random() < 0.4 else pos + int(rate * random.uniform(0.2, 0.9))
            end = start + len(a)
            times.append((start / rate, end / rate))
            if len(track) < end: track.extend([0] * (end - len(track)))
            for k, s in enumerate(a):
                v = track[start + k] + int(s * gain[who]); track[start + k] = max(-32768, min(32767, v))
            # A short "iya"/"yeah" from someone else over the middle of a long line.
            if len(a) > rate * 3 and random.random() < 0.5:
                bc = audio[f"{lang}-bc{random.randrange(3)}"]; at = start + len(a) // 2
                if len(track) < at + len(bc): track.extend([0] * (at + len(bc) - len(track)))
                for k, s in enumerate(bc):
                    track[at + k] = max(-32768, min(32767, track[at + k] + int(s * 0.5)))
            pos = end
        raw = here / f"{lang}-dry.wav"
        with wave.open(str(raw), "wb") as w:
            w.setnchannels(1); w.setsampwidth(2); w.setframerate(rate); w.writeframes(track.tobytes())
        # Babble: the other language's meeting, quiet, as people talking at the next table.
        other = "en" if lang == "id" else "id"
        babble = here / f"{other}-dry.wav"
        inputs = ["-i", str(raw)] + (["-stream_loop", "-1", "-i", str(babble)] if babble.exists() else []) + ["-f", "lavfi", "-i", "anoisesrc=color=pink:amplitude=0.03:sample_rate=16000"]
        mix = "[0:a]aecho=0.8:0.6:40|70:0.3|0.2,highpass=f=150,lowpass=f=3600[v];" + ("[1:a]volume=0.12,aecho=0.8:0.7:60:0.4[b];[v][b][2:a]amix=inputs=3" if babble.exists() else "[v][1:a]amix=inputs=2") + ":duration=first:normalize=0[o]"
        mid = here / f"{lang}.opus"
        subprocess.run([ffmpeg, "-hide_banner", "-loglevel", "error", "-y", *inputs, "-filter_complex", mix, "-map", "[o]", "-ac", "1", "-c:a", "libopus", "-b:a", "16k", str(mid)], check=True)
        subprocess.run([ffmpeg, "-hide_banner", "-loglevel", "error", "-y", "-i", str(mid), "-ac", "2", "-ar", "48000", "-c:a", "pcm_s16le", str(here / f"{lang}.wav")], check=True)
        (here / f"{lang}.ref.json").write_text(json.dumps({"lines": lines, "times": times, "key": key}, ensure_ascii=False), encoding="utf-8")
        print(lang, round(len(track) / rate), "s")

asyncio.run(main())
