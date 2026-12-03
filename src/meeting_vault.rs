//! Recordings at rest: every file of a meeting (sound, microphone, transcript, summary, notes) is kept only encrypted in
//! the recordings folder. AES-256-GCM in 1 MiB records with a key sealed for this Windows account (sealed.rs), so a
//! copied, synced or stolen file opens nowhere else. File and folder names are keyed hashes: they say nothing about
//! the meeting.
//!
//! One sealed file: MAGIC, an 8-byte random nonce prefix, then records. Record 0 holds the file's path inside its
//! recording (padded to a fixed size); the others hold the content, the last one marked as last, so a cut or reordered
//! file does not open. Record i uses the nonce prefix + i.
use std::{fs::File, io::{BufReader, BufWriter, Read, Write}, path::{Path, PathBuf}};
use ring::{aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM}, digest, hmac, rand::{SecureRandom, SystemRandom}};

const MAGIC: &[u8; 8] = b"SORAMV1\n";
const CHUNK: usize = 1 << 20;
const TAG: usize = 16;
/// Record 0: a u16 length, the path, zeros.
const NAME_RECORD: usize = 512;
pub const EXT: &str = "sora";

pub struct Vault { aead: LessSafeKey, names: hmac::Key }
impl Vault {
    pub fn new(key: &[u8]) -> Result<Self, String> {
        let aead = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).map_err(|_| "Bad recording key.")?);
        let names = hmac::Key::new(hmac::HMAC_SHA256, digest::digest(&digest::SHA256, &[key, b"sora-meeting-names"].concat()).as_ref());
        Ok(Self { aead, names })
    }
    /// A name that hides what it stands for (pure; tested).
    pub fn name(&self, what: &str) -> String {
        hmac::sign(&self.names, what.as_bytes()).as_ref()[..12].iter().map(|b| format!("{b:02x}")).collect()
    }
    pub fn file_name(&self, rel: &str) -> String { format!("{}.{EXT}", self.name(&format!("file\0{rel}"))) }
    pub fn folder_name(&self, id: &str) -> String { self.name(&format!("rec\0{id}")) }

    /// Encrypts `src` into `dst` (written next to it, then renamed). Returns the SHA-256 of the plain content.
    pub fn seal_file(&self, rel: &str, src: &Path, dst: &Path) -> Result<Vec<u8>, String> {
        self.seal_from(rel, &mut BufReader::new(File::open(src).map_err(|e| e.to_string())?), dst)
    }
    pub fn seal_bytes(&self, rel: &str, plain: &[u8], dst: &Path) -> Result<(), String> { self.seal_from(rel, &mut &plain[..], dst).map(|_| ()) }
    fn seal_from(&self, rel: &str, src: &mut dyn Read, dst: &Path) -> Result<Vec<u8>, String> {
        if rel.len() > NAME_RECORD - 2 { return Err("Name too long.".into()); }
        let tmp = dst.with_extension("part");
        let result = (|| -> std::io::Result<Vec<u8>> {
            let mut out = BufWriter::new(File::create(&tmp)?);
            let mut prefix = [0u8; 8];
            SystemRandom::new().fill(&mut prefix).map_err(|_| std::io::Error::other("no random numbers"))?;
            out.write_all(MAGIC)?;
            out.write_all(&prefix)?;
            let mut head = vec![0u8; NAME_RECORD];
            head[..2].copy_from_slice(&(rel.len() as u16).to_le_bytes());
            head[2..2 + rel.len()].copy_from_slice(rel.as_bytes());
            self.record(&prefix, 0, 2, &mut head, &mut out)?;
            let mut sum = digest::Context::new(&digest::SHA256);
            let (mut buf, mut index) = (vec![0u8; CHUNK], 1u32);
            // The last record always holds less than CHUNK, an empty one when the content fills whole records.
            loop {
                let n = fill(src, &mut buf)?;
                sum.update(&buf[..n]);
                let last = n < CHUNK;
                let mut body = buf[..n].to_vec();
                self.record(&prefix, index, last as u8, &mut body, &mut out)?;
                if last { break; }
                index = index.checked_add(1).ok_or_else(|| std::io::Error::other("file too large"))?;
            }
            out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
            Ok(sum.finish().as_ref().to_vec())
        })();
        match result {
            Ok(sum) => { std::fs::rename(&tmp, dst).map_err(|e| { let _ = std::fs::remove_file(&tmp); e.to_string() })?; Ok(sum) }
            Err(e) => { let _ = std::fs::remove_file(&tmp); Err(e.to_string()) }
        }
    }
    fn record(&self, prefix: &[u8; 8], index: u32, flag: u8, body: &mut Vec<u8>, out: &mut dyn Write) -> std::io::Result<()> {
        self.aead.seal_in_place_append_tag(nonce(prefix, index), aad(flag), body).map_err(|_| std::io::Error::other("encryption failed"))?;
        out.write_all(body)
    }

    /// Decrypts a sealed file into `out`; returns its path inside the recording. Fails on any change, cut or other key.
    pub fn open_to(&self, src: &Path, out: &mut dyn Write) -> Result<(String, Vec<u8>), String> {
        let len = std::fs::metadata(src).map_err(|e| e.to_string())?.len();
        let mut file = BufReader::new(File::open(src).map_err(|e| e.to_string())?);
        let bad = || "This recording file is damaged or belongs to another PC.".to_string();
        let mut head = [0u8; 16];
        file.read_exact(&mut head).map_err(|_| bad())?;
        if &head[..8] != MAGIC { return Err(bad()); }
        let prefix: [u8; 8] = head[8..].try_into().unwrap();
        let mut name = vec![0u8; NAME_RECORD + TAG];
        file.read_exact(&mut name).map_err(|_| bad())?;
        let plain = self.aead.open_in_place(nonce(&prefix, 0), aad(2), &mut name).map_err(|_| bad())?;
        let n = u16::from_le_bytes([plain[0], plain[1]]) as usize;
        let rel = String::from_utf8(plain.get(2..2 + n).ok_or_else(bad)?.to_vec()).map_err(|_| bad())?;
        // The content's length fixes where each record ends, the last one included (see `seal_from`).
        let body = len.checked_sub((16 + NAME_RECORD + TAG) as u64).ok_or_else(bad)?;
        let (full, rest) = (body / (CHUNK + TAG) as u64, body % (CHUNK + TAG) as u64);
        if rest < TAG as u64 { return Err(bad()); }
        let mut sum = digest::Context::new(&digest::SHA256);
        let mut buf = vec![0u8; CHUNK + TAG];
        for i in 0..=full {
            let size = if i == full { rest as usize } else { CHUNK + TAG };
            file.read_exact(&mut buf[..size]).map_err(|_| bad())?;
            let index = u32::try_from(i + 1).map_err(|_| bad())?;
            let plain = self.aead.open_in_place(nonce(&prefix, index), aad((i == full) as u8), &mut buf[..size]).map_err(|_| bad())?;
            sum.update(plain);
            out.write_all(plain).map_err(|e| e.to_string())?;
        }
        Ok((rel, sum.finish().as_ref().to_vec()))
    }
    pub fn open_bytes(&self, src: &Path) -> Result<(String, Vec<u8>), String> {
        let mut out = Vec::new();
        let (rel, _) = self.open_to(src, &mut out)?;
        Ok((rel, out))
    }
    /// Decrypts into a new plain file (written next to it, then renamed); returns the path inside the recording.
    pub fn open_file(&self, src: &Path, dst: &Path) -> Result<String, String> {
        let tmp = dst.with_extension("opening");
        let mut out = BufWriter::new(File::create(&tmp).map_err(|e| e.to_string())?);
        let result = self.open_to(src, &mut out).and_then(|r| { out.flush().map_err(|e| e.to_string())?; Ok(r) });
        drop(out);
        match result { Ok((rel, _)) => { std::fs::rename(&tmp, dst).map_err(|e| e.to_string())?; Ok(rel) }, Err(e) => { shred(&tmp); Err(e) } }
    }
    /// The path inside the recording, read from record 0 only.
    pub fn rel_of(&self, src: &Path) -> Option<String> {
        let mut f = File::open(src).ok()?;
        let mut buf = vec![0u8; 16 + NAME_RECORD + TAG];
        f.read_exact(&mut buf).ok()?;
        if &buf[..8] != MAGIC { return None; }
        let prefix: [u8; 8] = buf[8..16].try_into().ok()?;
        let plain = self.aead.open_in_place(nonce(&prefix, 0), aad(2), &mut buf[16..]).ok()?;
        let n = u16::from_le_bytes([plain[0], plain[1]]) as usize;
        String::from_utf8(plain.get(2..2 + n)?.to_vec()).ok()
    }
}
fn nonce(prefix: &[u8; 8], index: u32) -> Nonce {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(prefix);
    n[8..].copy_from_slice(&index.to_be_bytes());
    Nonce::assume_unique_for_key(n)
}
fn aad(flag: u8) -> Aad<[u8; 9]> { let mut a = [0u8; 9]; a[..8].copy_from_slice(MAGIC); a[8] = flag; Aad::from(a) }
/// Reads until `buf` is full or the source ends.
fn fill(src: &mut dyn Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() { match src.read(&mut buf[n..])? { 0 => break, k => n += k } }
    Ok(n)
}
/// Overwrites a plain file with zeros, then deletes it. Best effort: an SSD may keep old blocks.
pub fn shred(path: &Path) {
    if let Ok(m) = std::fs::metadata(path) {
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(path) {
            let zeros = vec![0u8; 1 << 20];
            let mut left = m.len();
            while left > 0 { let n = left.min(zeros.len() as u64) as usize; if f.write_all(&zeros[..n]).is_err() { break; } left -= n as u64; }
            let _ = f.sync_all();
        }
    }
    let _ = std::fs::remove_file(path);
}
/// Shreds every file under `dir`, then removes it.
pub fn shred_dir(dir: &Path) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    for e in list.flatten() { let p = e.path(); if p.is_dir() { shred_dir(&p); } else { shred(&p); } }
    let _ = std::fs::remove_dir(dir);
}
/// Every file under `dir` as (path inside it with '/', full path).
pub fn files_under(dir: &Path) -> Vec<(String, PathBuf)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
        let Ok(list) = std::fs::read_dir(dir) else { return };
        for e in list.flatten() {
            let p = e.path();
            if p.is_dir() { walk(base, &p, out); }
            else if let Ok(rel) = p.strip_prefix(base) { out.push((rel.to_string_lossy().replace('\\', "/"), p)); }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_files_open_only_whole_and_with_their_key() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::new(&[3u8; 32]).unwrap();
        for size in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK + 7] {
            let plain: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
            let (src, dst) = (dir.path().join("plain"), dir.path().join(format!("{size}.sora")));
            std::fs::write(&src, &plain).unwrap();
            let sum = v.seal_file("data/transcript.json", &src, &dst).unwrap();
            let sealed = std::fs::read(&dst).unwrap();
            assert!(size < 64 || !sealed.windows(64).any(|w| w == &plain[..64]), "plain text visible at {size}");
            let (rel, back) = v.open_bytes(&dst).unwrap();
            assert_eq!((rel.as_str(), back.len()), ("data/transcript.json", size));
            assert!(back == plain, "content at {size}");
            assert_eq!(sum, digest::digest(&digest::SHA256, &plain).as_ref());
            assert_eq!(v.rel_of(&dst).as_deref(), Some("data/transcript.json"));
            if size > CHUNK {
                std::fs::write(&dst, &sealed[..sealed.len() - CHUNK / 2]).unwrap();
                assert!(v.open_bytes(&dst).is_err(), "a cut file at {size}");
            }
            let mut bent = sealed.clone();
            bent[16 + NAME_RECORD + TAG + 3] ^= 1;
            std::fs::write(&dst, &bent).unwrap();
            assert!(v.open_bytes(&dst).is_err(), "a changed byte at {size}");
            std::fs::write(&dst, &sealed).unwrap();
            assert!(Vault::new(&[4u8; 32]).unwrap().open_bytes(&dst).is_err(), "another key");
        }
        // Dropping the last record of a file that ends on a record boundary is found too.
        let src = dir.path().join("plain");
        std::fs::write(&src, vec![9u8; CHUNK]).unwrap();
        let dst = dir.path().join("edge.sora");
        v.seal_file("a", &src, &dst).unwrap();
        let sealed = std::fs::read(&dst).unwrap();
        std::fs::write(&dst, &sealed[..sealed.len() - TAG]).unwrap();
        assert!(v.open_bytes(&dst).is_err());
        assert!(!dir.path().join("edge.part").exists());
    }

    #[test]
    fn names_say_nothing_and_stay_the_same() {
        let v = Vault::new(&[3u8; 32]).unwrap();
        let a = v.folder_name("2026-11-17 20-00 Zoom");
        assert_eq!(a.len(), 24);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(a, v.folder_name("2026-11-17 20-00 Zoom"));
        assert_ne!(a, v.folder_name("2026-11-17 20-30 Zoom"));
        assert_ne!(v.file_name("Rekaman.opus"), Vault::new(&[4u8; 32]).unwrap().file_name("Rekaman.opus"));
    }

    #[test]
    fn shredding_removes_plain_files() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("rec");
        std::fs::create_dir_all(inner.join("data")).unwrap();
        std::fs::write(inner.join("data/transcript.json"), b"secret").unwrap();
        std::fs::write(inner.join("Rekaman.opus"), b"sound").unwrap();
        assert_eq!(files_under(&inner).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["Rekaman.opus", "data/transcript.json"]);
        shred_dir(&inner);
        assert!(!inner.exists());
    }
}
