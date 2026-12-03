//! Send > Sora Contact: files from one Sora to another over the internet, peer to peer (iroh: QUIC, TLS 1.3 between the
//! two computers' own keys). Off until turned on.
//!
//! * A contact is the other computer's public key, added once with an invite code (single use, 10 minutes) and a click
//!   on Match on both sides after comparing six digits from that very connection. Anyone else is turned away unread.
//! * Direct or nothing: public servers only help the two find each other; file bytes go over a direct IP path only.
//! * Every transfer asks the receiver (Accept / Decline). Nothing is queued: an offline contact is just "Offline".
//! * A transfer that broke off continues from where it was when sent again; the whole file is checked (SHA-256).
//!
//! Contacts and this computer's key are sealed like chat history (sealed.rs). The protocol is one bidirectional stream:
//! a JSON message (u32 length), JSON answers, then raw file bytes followed by their SHA-256.
use iroh::{endpoint::{presets, Connection, RecvStream, SendStream}, Endpoint, EndpointAddr, EndpointId, SecretKey};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, fs::File, io::{Read, Seek, Write}, path::PathBuf,
    sync::{atomic::{AtomicBool, AtomicUsize, Ordering}, Arc, Mutex}, time::{Duration, Instant, UNIX_EPOCH}};
use tauri::{Emitter, Manager};
use tokio::sync::oneshot;

type Res<T> = Result<T, String>;
const ALPN: &[u8] = b"sora/send/1";
const CHUNK: usize = 64 * 1024;
const MAX_FILES: usize = crate::folders::MAX_PARTS;
const MAX_FILE: u64 = 50 << 30;
const MAX_MESSAGE: usize = 256 * 1024;
const MAX_INCOMING: usize = 8;
const INVITE_LIFE: Duration = Duration::from_secs(600);
const ASK_FOR: Duration = Duration::from_secs(60);
const DIRECT_WITHIN: Duration = Duration::from_secs(15);
const DIAL_WITHIN: Duration = Duration::from_secs(12);
const QUIET: Duration = Duration::from_secs(30);
const OFFLINE: &str = "Offline. Try again when both are ready.";
const NOT_DIRECT: &str = "No direct connection between the two networks. Nothing more was sent.";

#[derive(Serialize, Deserialize, Clone, Default)]
struct Book { on: bool, contacts: Vec<Contact> }
#[derive(Serialize, Deserialize, Clone)]
pub struct Contact { pub id: String, pub name: String }
#[derive(Serialize, Deserialize, Clone)]
struct Offered { name: String, size: u64, stamp: u64 }

type Notify = Box<dyn Fn(&str, Value) + Send + Sync>;

pub struct Node {
    dir: PathBuf,
    downloads: PathBuf,
    name: String,
    book: Mutex<Book>,
    notify: Notify,
    endpoint: Mutex<Option<Endpoint>>,
    invite: Mutex<Option<(String, Instant)>>,
    asking: Mutex<HashMap<String, oneshot::Sender<bool>>>,
    /// The pairing question waiting for an answer: the panel may have been asleep when it was asked.
    pairing: Mutex<Option<Value>>,
    receiving: AtomicBool,
    sending: AtomicBool,
    cancel: AtomicBool,
    incoming: AtomicUsize,
    /// Tests dial each other by address, without any public server.
    #[cfg(test)]
    known: Mutex<HashMap<String, EndpointAddr>>,
}

fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    let _ = SystemRandom::new().fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn hex(bytes: &[u8]) -> String { bytes.iter().map(|x| format!("{x:02x}")).collect() }
fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0 }
/// A name the other side chose, fit to show: no control or direction characters, not long.
fn shown_name(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| !c.is_control() && !crate::lan_receive::turns_text(*c)).take(32).collect();
    let clean = clean.trim();
    if clean.is_empty() { "Sora".into() } else { clean.to_string() }
}

/// "sora1.<their key>.<one-time secret>"
fn read_invite(code: &str) -> Res<(EndpointId, String)> {
    let bad = || "That is not a Sora invite code.".to_string();
    let mut parts = code.trim().split('.');
    let (Some("sora1"), Some(id), Some(secret), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return Err(bad()) };
    if secret.len() != 32 || !secret.bytes().all(|b| b.is_ascii_hexdigit()) { return Err(bad()); }
    Ok((id.parse().map_err(|_| bad())?, secret.to_string()))
}

async fn say(out: &mut SendStream, v: &Value) -> Res<()> {
    let body = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    out.write_all(&(body.len() as u32).to_be_bytes()).await.map_err(|_| OFFLINE.to_string())?;
    out.write_all(&body).await.map_err(|_| OFFLINE.to_string())
}
async fn hear(back: &mut RecvStream, within: Duration) -> Res<Value> {
    tokio::time::timeout(within, async {
        let mut len = [0u8; 4];
        back.read_exact(&mut len).await.map_err(|_| "The other side stopped.".to_string())?;
        let len = u32::from_be_bytes(len) as usize;
        if len > MAX_MESSAGE { return Err("The other side sent something unexpected.".to_string()); }
        let mut body = vec![0u8; len];
        back.read_exact(&mut body).await.map_err(|_| "The other side stopped.".to_string())?;
        serde_json::from_slice(&body).map_err(|_| "The other side sent something unexpected.".to_string())
    }).await.map_err(|_| "No answer.".to_string())?
}

fn is_direct(conn: &Connection) -> bool {
    let paths = conn.paths();
    let found = paths.iter().any(|p| p.is_selected() && p.is_ip());
    found
}
async fn wait_direct(conn: &Connection) -> Res<()> {
    let from = Instant::now();
    while !is_direct(conn) {
        if from.elapsed() > DIRECT_WITHIN { return Err(NOT_DIRECT.into()); }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(())
}
/// Six digits both ends get from this connection: they match only if nobody sits between them.
fn digits(conn: &Connection) -> Res<String> {
    let mut b = [0u8; 4];
    conn.export_keying_material(&mut b, b"sora pairing", b"").map_err(|_| "No pairing number.".to_string())?;
    Ok(format!("{:06}", u32::from_be_bytes(b) % 1_000_000))
}
/// Keeps the sender's stream open until the other side has read the last answer.
async fn linger(conn: &Connection) { let _ = tokio::time::timeout(Duration::from_secs(10), conn.closed()).await; }

/// Reads exactly `len` bytes of `file` into the hash (what the other side already has).
fn hash_prefix(file: &mut File, len: u64, hash: &mut ring::digest::Context) -> Res<()> {
    let mut buf = vec![0u8; CHUNK];
    let mut left = len;
    while left > 0 {
        let n = file.read(&mut buf[..left.min(CHUNK as u64) as usize]).map_err(|e| e.to_string())?;
        if n == 0 { return Err("The file changed.".into()); }
        hash.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(())
}

/// Keeps the computer awake while a transfer runs.
struct Awake { #[allow(dead_code)] done: std::sync::mpsc::Sender<()> }
impl Awake {
    fn new() -> Self {
        let (done, wait) = std::sync::mpsc::channel::<()>();
        // A thread of its own: Windows ties the request to the thread that made it.
        std::thread::spawn(move || {
            #[cfg(win)]
            unsafe {
                use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
                let _ = wait.recv();
                SetThreadExecutionState(ES_CONTINUOUS);
            }
            #[cfg(not(win))]
            {
                let child = std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]).spawn();
                let _ = wait.recv();
                if let Ok(mut child) = child { let _ = child.kill(); let _ = child.wait(); }
            }
        });
        Awake { done }
    }
}

/// Clears a "busy" flag however the transfer ends.
struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> { fn drop(&mut self) { self.0.store(false, Ordering::SeqCst); } }
fn take_turn(flag: &AtomicBool) -> Option<Busy<'_>> { (!flag.swap(true, Ordering::SeqCst)).then(|| Busy(flag)) }

impl Node {
    pub fn new(dir: PathBuf, downloads: PathBuf, name: String, notify: Notify) -> Arc<Self> {
        let book = crate::sealed::key(&dir.join("peer-data.key")).ok()
            .and_then(|k| std::fs::read(dir.join("peer.dat")).ok().and_then(|b| crate::sealed::open(&k, &b, b"peer-book")))
            .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Arc::new(Node { dir, downloads, name: shown_name(&name), book: Mutex::new(book), notify, endpoint: Default::default(), invite: Default::default(), asking: Default::default(), pairing: Default::default(),
            receiving: Default::default(), sending: Default::default(), cancel: Default::default(), incoming: Default::default(),
            #[cfg(test)] known: Default::default() })
    }
    fn change(&self, f: impl FnOnce(&mut Book)) -> Res<()> {
        let mut book = self.book.lock().map_err(|_| "Contacts are unavailable.".to_string())?;
        f(&mut book);
        let key = crate::sealed::key(&self.dir.join("peer-data.key"))?;
        let sealed = crate::sealed::seal(&key, &serde_json::to_vec(&*book).map_err(|e| e.to_string())?, b"peer-book").ok_or("Could not protect the contacts.")?;
        let tmp = self.dir.join("peer.dat.tmp");
        std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(&tmp, sealed)).and_then(|_| std::fs::rename(&tmp, self.dir.join("peer.dat"))).map_err(|e| format!("Could not save the contacts ({e})."))?;
        drop(book);
        (self.notify)("state", Value::Null);
        Ok(())
    }
    pub fn state(&self) -> Value {
        let book = self.book.lock().map(|b| b.clone()).unwrap_or_default();
        json!({ "on": book.on, "name": self.name, "contacts": book.contacts, "pair": self.pairing.lock().ok().and_then(|p| p.clone()) })
    }
    fn contact(&self, id: &str) -> Option<Contact> { self.book.lock().ok()?.contacts.iter().find(|c| c.id == id).cloned() }
    pub fn remove(&self, id: &str) -> Res<()> { self.change(|b| b.contacts.retain(|c| c.id != id)) }

    /// Turns the feature on (listen) or off (close everything).
    pub async fn enable(self: &Arc<Self>, on: bool) -> Res<()> {
        self.change(|b| b.on = on)?;
        if on { return self.start().await; }
        let old = self.endpoint.lock().ok().and_then(|mut e| e.take());
        if let Some(e) = old { e.close().await; }
        if let Ok(mut i) = self.invite.lock() { *i = None; }
        Ok(())
    }
    pub async fn start(self: &Arc<Self>) -> Res<()> {
        if !self.book.lock().is_ok_and(|b| b.on) || self.endpoint.lock().is_ok_and(|e| e.is_some()) { return Ok(()); }
        let key = crate::sealed::key(&self.dir.join("peer-identity.key"))?;
        let key = SecretKey::from_bytes(&key.try_into().map_err(|_| "This computer's key is damaged.".to_string())?);
        #[cfg(not(test))]
        let builder = Endpoint::builder(presets::N0);
        #[cfg(test)]
        let builder = Endpoint::builder(presets::Minimal);
        let endpoint = builder.secret_key(key).alpns(vec![ALPN.to_vec()]).bind().await.map_err(|e| format!("Could not start Direct Transfer ({e})."))?;
        if let Ok(mut slot) = self.endpoint.lock() { *slot = Some(endpoint.clone()); }
        let node = self.clone();
        tauri::async_runtime::spawn(async move {
            while let Some(incoming) = endpoint.accept().await {
                if node.incoming.load(Ordering::SeqCst) >= MAX_INCOMING { incoming.refuse(); continue; }
                node.incoming.fetch_add(1, Ordering::SeqCst);
                let node = node.clone();
                tauri::async_runtime::spawn(async move {
                    if let Ok(Ok(conn)) = tokio::time::timeout(DIAL_WITHIN, async { incoming.await }).await {
                        if node.serve(&conn).await.is_err() { conn.close(1u32.into(), b"no"); }
                    }
                    node.incoming.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        Ok(())
    }
    fn endpoint(&self) -> Res<Endpoint> { self.endpoint.lock().ok().and_then(|e| e.clone()).ok_or_else(|| "Turn Direct Transfer on first.".to_string()) }
    async fn dial(&self, id: EndpointId) -> Res<Connection> {
        let endpoint = self.endpoint()?;
        let addr: EndpointAddr = id.into();
        #[cfg(test)]
        let addr = self.known.lock().ok().and_then(|k| k.get(&id.to_string()).cloned()).unwrap_or(addr);
        tokio::time::timeout(DIAL_WITHIN, endpoint.connect(addr, ALPN)).await.ok().and_then(Result::ok).ok_or_else(|| OFFLINE.to_string())
    }

    /// A new single-use code for one computer to pair with this one.
    pub fn invite(&self) -> Res<Value> {
        let id = self.endpoint()?.id();
        let secret = random_hex(16);
        if let Ok(mut i) = self.invite.lock() { *i = Some((secret.clone(), Instant::now())); }
        Ok(json!({ "code": format!("sora1.{id}.{secret}"), "seconds": INVITE_LIFE.as_secs() }))
    }
    /// True once, for the code on screen and still fresh.
    fn spend_invite(&self, secret: &str) -> bool {
        let Ok(mut slot) = self.invite.lock() else { return false };
        let good = slot.as_ref().is_some_and(|(s, at)| at.elapsed() < INVITE_LIFE && same(s, secret));
        if good { *slot = None; }
        good
    }

    /// The person's answer to a question shown by `ask`.
    pub fn decide(&self, id: &str, yes: bool) {
        if let Some(tx) = self.asking.lock().ok().and_then(|mut a| a.remove(id)) { let _ = tx.send(yes); }
    }
    async fn ask(&self, kind: &str, mut data: Value) -> bool {
        let id = random_hex(16);
        let (tx, rx) = oneshot::channel();
        if let Ok(mut a) = self.asking.lock() { a.insert(id.clone(), tx); }
        data["id"] = Value::String(id.clone());
        if kind == "pair" { if let Ok(mut p) = self.pairing.lock() { *p = Some(data.clone()); } }
        (self.notify)(kind, data);
        let yes = matches!(tokio::time::timeout(ASK_FOR, rx).await, Ok(Ok(true)));
        if let Ok(mut a) = self.asking.lock() { a.remove(&id); }
        if kind == "pair" { if let Ok(mut p) = self.pairing.lock() { *p = None; } }
        yes
    }

    /// Both sides show the same number; each says Match, then each hears the other's answer.
    async fn confirm(&self, conn: &Connection, out: &mut SendStream, back: &mut RecvStream, theirs: &str, name: &str) -> Res<()> {
        let mine = self.ask("pair", json!({ "code": digits(conn)?, "name": name })).await;
        say(out, &json!({ "ok": mine })).await?;
        let other = hear(back, ASK_FOR + Duration::from_secs(5)).await.map(|v| v["ok"].as_bool() == Some(true)).unwrap_or(false);
        let ok = mine && other;
        if ok {
            let (id, name) = (theirs.to_string(), name.to_string());
            self.change(|b| { b.contacts.retain(|c| c.id != id); b.contacts.push(Contact { id, name }); })?;
        }
        (self.notify)("paired", json!({ "ok": ok, "name": name }));
        Ok(())
    }
    /// Pairs with the computer whose invite code this is.
    pub async fn add(&self, code: &str) -> Res<()> {
        let (id, secret) = read_invite(code)?;
        if id == self.endpoint()?.id() { return Err("That is this computer's own code.".into()); }
        let conn = self.dial(id).await?;
        let (mut out, mut back) = conn.open_bi().await.map_err(|_| OFFLINE.to_string())?;
        say(&mut out, &json!({ "t": "pair", "token": secret, "name": self.name })).await?;
        let hello = hear(&mut back, QUIET).await.map_err(|_| "That code was already used or has expired.".to_string())?;
        let name = shown_name(hello["name"].as_str().unwrap_or(""));
        self.confirm(&conn, &mut out, &mut back, &id.to_string(), &name).await?;
        let _ = out.finish();
        linger(&conn).await;
        Ok(())
    }

    pub async fn online(&self, id: &str) -> bool {
        let Ok(key) = id.parse::<EndpointId>() else { return false };
        if self.contact(id).is_none() { return false; }
        let reply: Res<()> = async {
            let conn = self.dial(key).await?;
            let (mut out, mut back) = conn.open_bi().await.map_err(|_| OFFLINE.to_string())?;
            say(&mut out, &json!({ "t": "ping" })).await?;
            hear(&mut back, Duration::from_secs(8)).await?;
            conn.close(0u32.into(), b"done");
            Ok(())
        }.await;
        reply.is_ok()
    }

    pub fn cancel(&self) { self.cancel.store(true, Ordering::SeqCst); }
    fn progress(&self, way: &str, name: &str, sent: u64, total: u64) { (self.notify)("progress", json!({ "way": way, "name": name, "sent": sent, "total": total })); }

    /// Offers `files` to a contact and sends them once accepted. Returns the Send entries that arrived whole.
    pub async fn send(&self, id: &str, files: Vec<crate::folders::Part>) -> Res<Vec<String>> {
        let _turn = take_turn(&self.sending).ok_or("A transfer is already running.")?;
        self.cancel.store(false, Ordering::SeqCst);
        let key: EndpointId = id.parse().map_err(|_| "Choose a contact.".to_string())?;
        let contact = self.contact(id).ok_or("Choose a contact.")?;
        if files.is_empty() || files.len() > MAX_FILES { return Err(format!("Choose 1–{MAX_FILES} files to send.")); }
        let mut batch = Vec::new();
        for part in &files {
            let name = part.name.clone();
            let file = File::open(&part.path).map_err(|_| format!("Cannot open {name}."))?;
            let meta = file.metadata().map_err(|e| e.to_string())?;
            if !meta.is_file() || meta.len() > MAX_FILE { return Err(format!("{name} cannot be sent.")); }
            let stamp = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            batch.push((part.source.clone(), file, Offered { name, size: meta.len(), stamp }));
        }
        let conn = self.dial(key).await?;
        wait_direct(&conn).await?;
        let _awake = Awake::new();
        let (mut out, mut back) = conn.open_bi().await.map_err(|_| OFFLINE.to_string())?;
        say(&mut out, &json!({ "t": "offer", "files": batch.iter().map(|b| &b.2).collect::<Vec<_>>() })).await?;
        (self.notify)("waiting", json!({ "name": contact.name }));
        // Cancel is heard while the other side is still deciding, too.
        let answer = {
            let wait = hear(&mut back, ASK_FOR + Duration::from_secs(10));
            tokio::pin!(wait);
            loop {
                if self.cancel.load(Ordering::SeqCst) { conn.close(2u32.into(), b"cancelled"); return Err("Cancelled. Nothing was sent.".into()); }
                if let Ok(answer) = tokio::time::timeout(Duration::from_millis(100), &mut wait).await { break answer?; }
            }
        };
        match answer["t"].as_str() {
            Some("accept") => {}
            Some("busy") => return Err(format!("{} is receiving something else.", contact.name)),
            _ => return Err(format!("{} declined.", contact.name)),
        }
        let offsets: Vec<u64> = answer["offsets"].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
        if offsets.len() != batch.len() { return Err("The other side sent something unexpected.".into()); }
        let total: u64 = batch.iter().map(|b| b.2.size).sum();
        let (mut done, mut sent, mut shown) = (Vec::new(), 0u64, Instant::now());
        for ((original, mut file, offer), offset) in batch.into_iter().zip(offsets) {
            if offset > offer.size { return Err("The other side sent something unexpected.".into()); }
            let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
            file.rewind().map_err(|e| e.to_string())?;
            hash_prefix(&mut file, offset, &mut hash)?;
            sent += offset;
            let mut left = offer.size - offset;
            let mut buf = vec![0u8; CHUNK];
            while left > 0 {
                if self.cancel.load(Ordering::SeqCst) { conn.close(2u32.into(), b"cancelled"); return Err("Cancelled. Send again to continue from here.".into()); }
                if !is_direct(&conn) { conn.close(3u32.into(), b"not direct"); return Err(NOT_DIRECT.into()); }
                let n = file.read(&mut buf[..left.min(CHUNK as u64) as usize]).map_err(|e| e.to_string())?;
                if n == 0 { return Err(format!("{} changed while sending.", offer.name)); }
                hash.update(&buf[..n]);
                tokio::time::timeout(QUIET, out.write_all(&buf[..n])).await.ok().and_then(Result::ok).ok_or("The connection was lost. Send again to continue from here.")?;
                left -= n as u64;
                sent += n as u64;
                if shown.elapsed() >= Duration::from_millis(200) { shown = Instant::now(); self.progress("out", &offer.name, sent, total); }
            }
            out.write_all(hash.finish().as_ref()).await.map_err(|_| "The connection was lost.".to_string())?;
            self.progress("out", &offer.name, sent, total);
            if hear(&mut back, ASK_FOR).await?["ok"].as_bool() != Some(true) { return Err(format!("{} could not save {}.", contact.name, offer.name)); }
            done.push(original);
        }
        let _ = out.finish();
        conn.close(0u32.into(), b"done");
        Ok(crate::folders::whole(&files, &done))
    }

    /// One connection from outside.
    async fn serve(self: &Arc<Self>, conn: &Connection) -> Res<()> {
        let from = conn.remote_id().to_string();
        let contact = self.contact(&from);
        // A stranger is only listened to while an invite code is out.
        let inviting = self.invite.lock().is_ok_and(|i| i.as_ref().is_some_and(|(_, at)| at.elapsed() < INVITE_LIFE));
        if contact.is_none() && !inviting { return Err("unknown".into()); }
        let (mut out, mut back) = tokio::time::timeout(DIAL_WITHIN, conn.accept_bi()).await.map_err(|_| "quiet".to_string())?.map_err(|e| e.to_string())?;
        let hello = hear(&mut back, DIAL_WITHIN).await?;
        match (hello["t"].as_str(), contact) {
            (Some("pair"), _) => {
                if !self.spend_invite(hello["token"].as_str().unwrap_or("")) { return Err("bad code".into()); }
                let name = shown_name(hello["name"].as_str().unwrap_or(""));
                say(&mut out, &json!({ "name": self.name })).await?;
                self.confirm(conn, &mut out, &mut back, &from, &name).await?;
            }
            (Some("ping"), Some(_)) => say(&mut out, &json!({ "t": "pong" })).await?,
            (Some("offer"), Some(contact)) => self.receive(conn, &mut out, &mut back, &from, &contact.name, &hello["files"]).await?,
            _ => return Err("unknown".into()),
        }
        let _ = out.finish();
        linger(conn).await;
        Ok(())
    }

    async fn receive(&self, conn: &Connection, out: &mut SendStream, back: &mut RecvStream, from: &str, who: &str, files: &Value) -> Res<()> {
        let files: Vec<Offered> = serde_json::from_value(files.clone()).map_err(|e| e.to_string())?;
        if files.is_empty() || files.len() > MAX_FILES || files.iter().any(|f| f.size > MAX_FILE) { return Err("unexpected".into()); }
        let Some(_turn) = take_turn(&self.receiving) else { return say(out, &json!({ "t": "busy" })).await };
        wait_direct(conn).await?;
        let total: u64 = files.iter().map(|f| f.size).sum();
        // Each name as safe path parts: a folder's files carry "Folder/sub/file".
        let places: Vec<Vec<String>> = files.iter().map(|f| crate::folders::inbox_parts(&f.name)).collect();
        let names: Vec<String> = places.iter().map(|p| p.join("/")).collect();
        let folder = places.len() > 1 && places.iter().all(|p| p.len() > 1 && p[0] == places[0][0]);
        let shown = if folder { &places[0][0] } else { &names[0] };
        if !self.ask("offer", json!({ "from": who, "count": files.len(), "name": shown, "folder": folder, "total": total })).await {
            return say(out, &json!({ "t": "decline" })).await;
        }
        let _awake = Awake::new();
        std::fs::create_dir_all(&self.downloads).map_err(|e| e.to_string())?;
        // What an earlier, broken transfer of the same file from the same contact left behind.
        let parts: Vec<PathBuf> = files.iter().zip(&names).zip(&places).map(|((f, name), place)| {
            let mark = ring::digest::digest(&ring::digest::SHA256, format!("{from}\n{name}\n{}\n{}", f.size, f.stamp).as_bytes());
            self.downloads.join(format!("{}.sora-{}.part", place[place.len() - 1], &hex(mark.as_ref())[..16]))
        }).collect();
        let offsets: Vec<u64> = parts.iter().zip(&files).map(|(p, f)| std::fs::symlink_metadata(p).ok().filter(|m| m.is_file() && m.len() <= f.size).map_or(0, |m| m.len())).collect();
        say(out, &json!({ "t": "accept", "offsets": offsets })).await?;
        let (mut got, mut saved, mut shown) = (0u64, Vec::new(), Instant::now());
        // Where each incoming folder goes ("Folder", or "Folder (2)" when taken), and how many files were saved.
        let (mut roots, mut count) = (HashMap::<String, PathBuf>::new(), 0usize);
        let result: Res<()> = async {
            for ((((offer, name), part), offset), place) in files.iter().zip(&names).zip(&parts).zip(&offsets).zip(&places) {
                let mut file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(*offset == 0).open(part).map_err(|e| format!("Cannot write {name} ({e})."))?;
                let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
                hash_prefix(&mut file, *offset, &mut hash)?;
                file.set_len(*offset).map_err(|e| e.to_string())?;
                got += offset;
                let mut left = offer.size - offset;
                let mut buf = vec![0u8; CHUNK];
                while left > 0 {
                    if !is_direct(conn) { return Err(NOT_DIRECT.into()); }
                    let want = left.min(CHUNK as u64) as usize;
                    let n = tokio::time::timeout(QUIET, back.read(&mut buf[..want])).await.ok().and_then(Result::ok).flatten().ok_or("The connection was lost.")?;
                    file.write_all(&buf[..n]).map_err(|e| format!("Cannot write {name} ({e})."))?;
                    hash.update(&buf[..n]);
                    left -= n as u64;
                    got += n as u64;
                    if shown.elapsed() >= Duration::from_millis(200) { shown = Instant::now(); self.progress("in", name, got, total); }
                }
                let mut theirs = [0u8; 32];
                tokio::time::timeout(QUIET, back.read_exact(&mut theirs)).await.ok().and_then(Result::ok).ok_or("The connection was lost.")?;
                file.sync_all().map_err(|e| e.to_string())?;
                drop(file);
                if hash.finish().as_ref() != theirs {
                    let _ = std::fs::remove_file(part);
                    say(out, &json!({ "ok": false })).await?;
                    return Err(format!("{name} arrived damaged and was thrown away."));
                }
                let (last, above) = place.split_last().ok_or("unexpected")?;
                let (dir, top) = match above.split_first() {
                    None => (self.downloads.clone(), None),
                    Some((root, below)) => {
                        let root = roots.entry(root.clone()).or_insert_with(|| crate::lan_receive::unique(&self.downloads, root)).clone();
                        (below.iter().fold(root.clone(), |dir, part| dir.join(part)), Some(root))
                    }
                };
                std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot save {name} ({e})."))?;
                let target = crate::lan_receive::unique(&dir, last);
                std::fs::rename(part, &target).map_err(|e| format!("Cannot save {name} ({e})."))?;
                crate::lan_receive::mark_from_outside(&target);
                // The Tray gets the folder, not each file in it.
                let kept = top.unwrap_or(target).to_string_lossy().into_owned();
                if !saved.contains(&kept) { saved.push(kept); }
                count += 1;
                self.progress("in", name, got, total);
                say(out, &json!({ "ok": true })).await?;
            }
            Ok(())
        }.await;
        (self.notify)("received", json!({ "from": who, "paths": saved, "count": files.len(), "saved": count, "error": result.as_ref().err() }));
        result
    }
}

// ----- Sora's side: one node, its commands and notices -----

static NODE: std::sync::OnceLock<Arc<Node>> = std::sync::OnceLock::new();
/// What the notice under the notch shows while files come in.
static STATUS: Mutex<(String, f32)> = Mutex::new((String::new(), 0.0));
#[cfg_attr(not(win), allow(dead_code))]
pub fn status() -> (String, f32) { STATUS.lock().map(|s| s.clone()).unwrap_or_default() }
pub fn active() -> bool { NODE.get().is_some_and(|n| n.receiving.load(Ordering::SeqCst)) }
/// Accept or Decline clicked on a notice.
pub fn decide(id: &str, yes: bool) { if let Some(n) = NODE.get() { n.decide(id, yes); } }

fn on_event(app: &tauri::AppHandle, kind: &str, data: &Value) {
    let size = |b: u64| crate::lan_receive::size_text(b);
    match kind {
        "offer" => {
            let count = data["count"].as_u64().unwrap_or(1);
            let name = data["name"].as_str().unwrap_or("a file");
            let what = if data["folder"] == true { format!("{name} ({count} files)") } else if count == 1 { name.to_string() } else { format!("{count} files") };
            crate::notices::receive(app, "ask", data["id"].as_str().unwrap_or(""), &format!("{} wants to send", data["from"].as_str().unwrap_or("A contact")), &format!("{what} · {}", size(data["total"].as_u64().unwrap_or(0))));
        }
        // Pairing needs both people at their Send view.
        "pair" => crate::notch_ui::show_send(),
        "progress" if data["way"] == "in" => {
            let (got, total) = (data["sent"].as_u64().unwrap_or(0), data["total"].as_u64().unwrap_or(0));
            let line = format!("{} of {}", size(got), size(total));
            let first = STATUS.lock().is_ok_and(|s| s.0.is_empty());
            if let Ok(mut s) = STATUS.lock() { *s = (line.clone(), if total == 0 { 1.0 } else { (got as f64 / total as f64) as f32 }); }
            if first { crate::notices::receive(app, "busy", "", "Receiving", &line); }
            crate::notch_ui::receive_progress();
        }
        "received" => {
            if let Ok(mut s) = STATUS.lock() { *s = Default::default(); }
            crate::notch_ui::receive_progress();
            let paths: Vec<PathBuf> = data["paths"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(PathBuf::from).collect()).unwrap_or_default();
            let (title, detail) = match (data["saved"].as_u64().unwrap_or(0), data["error"].as_str()) {
                (0, e) => ("Nothing received".to_string(), e.unwrap_or("The transfer stopped.").to_string()),
                (n, Some(e)) => (format!("{n} received"), e.to_string()),
                (n, None) => (if n == 1 { "1 file received".to_string() } else { format!("{n} files received") }, "In Downloads and Tray".to_string()),
            };
            if !paths.is_empty() { crate::add_received(app, paths); }
            crate::notices::receive(app, "done", "", &title, &detail);
        }
        _ => {}
    }
}

/// At startup: listens only if the person turned it on.
pub fn start(app: &tauri::AppHandle) {
    let (Ok(dir), Ok(downloads)) = (app.path().app_data_dir(), app.path().download_dir()) else { return };
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok().filter(|h| !h.is_empty()).unwrap_or_else(|| if cfg!(win) { "PC".into() } else { "Mac".into() });
    let handle = app.clone();
    let node = Node::new(dir, downloads, name, Box::new(move |kind, data| {
        on_event(&handle, kind, &data);
        let _ = handle.emit("peer", json!({ "kind": kind, "data": data }));
    }));
    if NODE.set(node.clone()).is_ok() { tauri::async_runtime::spawn(async move { let _ = node.start().await; }); }
}

fn node() -> Res<Arc<Node>> { NODE.get().cloned().ok_or_else(|| "Direct Transfer is not ready.".to_string()) }
#[tauri::command]
pub fn peer_state() -> Res<Value> { Ok(node()?.state()) }
#[tauri::command]
pub async fn peer_enable(on: bool) -> Res<()> { node()?.enable(on).await }
#[tauri::command]
pub async fn peer_invite() -> Res<Value> { node()?.invite() }
#[tauri::command]
pub async fn peer_add(code: String) -> Res<()> { node()?.add(&code).await }
#[tauri::command]
pub fn peer_confirm(id: String, yes: bool) { decide(&id, yes) }
#[tauri::command]
pub fn peer_remove(id: String) -> Res<()> { node()?.remove(&id) }
#[tauri::command]
pub async fn peer_online(id: String) -> Res<bool> { Ok(node()?.online(&id).await) }
#[tauri::command]
pub fn peer_cancel() -> Res<()> { node()?.cancel(); Ok(()) }
/// Only files that are in Send can be sent.
#[tauri::command]
pub async fn peer_send(app: tauri::AppHandle, id: String, paths: Vec<String>) -> Res<Vec<String>> {
    {
        let queue = app.state::<crate::SendQueue>();
        let queue = queue.0.lock().map_err(|e| e.to_string())?;
        if paths.iter().any(|path| !queue.iter().any(|s| s.path == *path)) { return Err("A selected file is no longer in Send.".into()); }
    }
    node()?.send(&id, crate::folders::expand(&paths)?).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::Path, sync::mpsc};

    /// A node on this computer that answers its own questions with `answer` and keeps what it was told.
    fn node(dir: &Path, name: &str, answer: Arc<AtomicBool>) -> (Arc<Node>, mpsc::Receiver<(String, Value)>) {
        let (tx, rx) = mpsc::channel();
        let slot: Arc<std::sync::OnceLock<Arc<Node>>> = Default::default();
        let (back, tx) = (slot.clone(), Mutex::new(tx));
        let node = Node::new(dir.join(name), dir.join(format!("{name}-downloads")), name.into(), Box::new(move |kind, data| {
            let _ = tx.lock().unwrap().send((kind.to_string(), data.clone()));
            if kind == "pair" || (kind == "offer" && data["from"] != "Quiet") {
                let (n, id, yes) = (back.get().unwrap().clone(), data["id"].as_str().unwrap().to_string(), answer.load(Ordering::SeqCst));
                n.decide(&id, yes);
            }
        }));
        let _ = slot.set(node.clone());
        (node, rx)
    }
    async fn introduce(a: &Arc<Node>, b: &Arc<Node>) {
        for (from, to) in [(a, b), (b, a)] {
            let endpoint = to.endpoint().unwrap();
            let port = endpoint.bound_sockets().iter().find(|s| s.is_ipv4()).unwrap().port();
            let addr = EndpointAddr::new(endpoint.id()).with_ip_addr(([127, 0, 0, 1], port).into());
            from.known.lock().unwrap().insert(endpoint.id().to_string(), addr);
        }
    }
    fn seen(rx: &mpsc::Receiver<(String, Value)>, kind: &str) -> Value {
        loop { let (k, v) = rx.recv_timeout(Duration::from_secs(20)).expect(kind); if k == kind { return v; } }
    }

    #[test]
    fn invite_codes_are_read_strictly() {
        let id = SecretKey::generate().public();
        let good = format!("sora1.{id}.{}", "a".repeat(32));
        assert_eq!(read_invite(&format!("  {good}\n")).unwrap().0, id);
        for bad in ["", "sora1.x.y", &format!("sora2.{id}.{}", "a".repeat(32)), &format!("{good}.more"), &format!("sora1.{id}.{}", "g".repeat(32))] {
            assert!(read_invite(bad).is_err(), "{bad}");
        }
        assert_eq!(shown_name("  a\u{202e}\n "), "a");
    }

    #[test]
    fn two_soras_pair_send_resume_and_refuse() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let (yes_a, yes_b) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(true)));
            let (a, _ra) = node(dir.path(), "A", yes_a.clone());
            let (b, rb) = node(dir.path(), "B", yes_b.clone());
            assert!(a.invite().is_err(), "off until turned on");
            a.enable(true).await.unwrap();
            b.enable(true).await.unwrap();
            introduce(&a, &b).await;
            let (a_id, b_id) = (a.endpoint().unwrap().id().to_string(), b.endpoint().unwrap().id().to_string());

            // A stranger is not even answered.
            assert!(!a.online(&b_id).await);
            assert!(a.send(&b_id, vec![]).await.is_err());

            // Pairing: once with the code, and the code is spent.
            let code = b.invite().unwrap()["code"].as_str().unwrap().to_string();
            a.add(&code).await.unwrap();
            assert!(seen(&rb, "paired")["ok"].as_bool().unwrap());
            assert_eq!((a.contact(&b_id).unwrap().name, b.contact(&a_id).unwrap().name), ("B".to_string(), "A".to_string()));
            assert!(a.add(&code).await.is_err(), "a code works once");
            assert!(a.online(&b_id).await);

            // Declined: nothing is written.
            let source = dir.path().join("video.bin");
            let content: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
            std::fs::write(&source, &content).unwrap();
            let part = || crate::folders::Part { source: "original".into(), name: "video.bin".into(), path: source.clone(), size: 3_000_000 };
            let files = || vec![part()];
            yes_b.store(false, Ordering::SeqCst);
            assert!(a.send(&b_id, files()).await.unwrap_err().contains("declined"));
            let inbox = dir.path().join("B-downloads");
            assert!(!inbox.exists() || std::fs::read_dir(&inbox).unwrap().next().is_none());

            // Accepted: whole, under its own name.
            yes_b.store(true, Ordering::SeqCst);
            assert_eq!(a.send(&b_id, files()).await.unwrap(), ["original"]);
            assert_eq!(std::fs::read(inbox.join("video.bin")).unwrap(), content);
            #[cfg(win)]
            assert!(std::fs::read_to_string(inbox.join("video.bin:Zone.Identifier")).is_ok_and(|m| m.contains("ZoneId=3")), "marked as from outside");

            // A transfer that broke off continues from its part; a wrong part is thrown away, not kept.
            let stamp = std::fs::metadata(&source).unwrap().modified().unwrap().duration_since(UNIX_EPOCH).unwrap().as_secs();
            let mark = ring::digest::digest(&ring::digest::SHA256, format!("{a_id}\nvideo.bin\n{}\n{stamp}", content.len()).as_bytes());
            let part = inbox.join(format!("video.bin.sora-{}.part", &hex(mark.as_ref())[..16]));
            std::fs::write(&part, &content[..1_000_000]).unwrap();
            while rb.try_recv().is_ok() {}
            a.send(&b_id, files()).await.unwrap();
            assert_eq!(std::fs::read(inbox.join("video (2).bin")).unwrap(), content);
            assert!(!part.exists());
            std::fs::write(&part, vec![9u8; 1_000_000]).unwrap();
            assert!(a.send(&b_id, files()).await.is_err());
            assert!(!part.exists(), "a damaged part is removed");

            // A folder arrives as a folder, whatever the other side puts in the names.
            let tree = dir.path().join("Trip");
            std::fs::create_dir_all(tree.join("day 1")).unwrap();
            std::fs::write(tree.join("map.txt"), b"map").unwrap();
            std::fs::write(tree.join("day 1").join("photo.bin"), b"photo").unwrap();
            let folder = tree.to_string_lossy().into_owned();
            let mut batch = crate::folders::expand(std::slice::from_ref(&folder)).unwrap();
            assert_eq!(a.send(&b_id, batch.clone()).await.unwrap(), [folder.clone()]);
            assert_eq!(std::fs::read(inbox.join("Trip").join("day 1").join("photo.bin")).unwrap(), b"photo");
            assert_eq!(std::fs::read(inbox.join("Trip").join("map.txt")).unwrap(), b"map");
            batch.truncate(1);
            batch[0].name = "../../escape.txt".into();
            a.send(&b_id, batch).await.unwrap();
            assert!(inbox.join("escape.txt").exists() && !dir.path().join("escape.txt").exists());

            // Cancel also ends the wait for an answer.
            let (q, _rq) = node(dir.path(), "Quiet", Arc::new(AtomicBool::new(true)));
            q.enable(true).await.unwrap();
            introduce(&q, &b).await;
            let code = b.invite().unwrap()["code"].as_str().unwrap().to_string();
            q.add(&code).await.unwrap();
            while rb.try_recv().is_ok() {}
            let (waiting, source_id) = (q.clone(), b_id.clone());
            let file = source.clone();
            let sending = tauri::async_runtime::spawn(async move { waiting.send(&source_id, vec![crate::folders::Part { source: "original".into(), name: "video.bin".into(), path: file, size: 3_000_000 }]).await });
            let asked = std::time::Instant::now();
            seen(&rb, "offer");
            q.cancel();
            assert!(sending.await.unwrap().unwrap_err().starts_with("Cancelled"));
            assert!(asked.elapsed() < Duration::from_secs(5), "cancel is heard while waiting");
            q.enable(false).await.unwrap();

            // Removed contacts and a switched-off Sora are refused.
            b.remove(&a_id).unwrap();
            assert!(!a.online(&b_id).await);
            b.enable(false).await.unwrap();
            assert!(a.send(&b_id, files()).await.unwrap_err().starts_with("Offline"));
            a.enable(false).await.unwrap();
        });
    }
}
