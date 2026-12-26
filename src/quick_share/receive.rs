//! Quick Share receive: an Android phone on the same network picks "Sora" in its share sheet. The files land in Downloads
//! (and the Tray) only after Accept on the notice, which shows the same 4-digit code as the phone. The other direction of
//! quick_share.rs, with the same messages and keys; lan_receive.rs does the asking and the progress notice.
use super::*;
use std::{net::{Ipv4Addr, TcpListener}, path::PathBuf, sync::{atomic::{AtomicUsize, Ordering}, mpsc, Arc, OnceLock}};
use crate::lan_receive::{mark_from_outside, part_of, safe_name, turns_text, unique};

/// What a phone wants to send. The names are already safe to use as file names.
pub(crate) struct Offer { pub from: String, pub code: String, pub files: Vec<(String, u64)> }
/// How a transfer the user was asked about ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum End { Complete, Declined, Stopped }
/// The user's side of a transfer. `end` is called exactly once after `ask` answered Some.
pub(crate) trait Desk {
    /// Puts the question up; None while another transfer is being asked about or running.
    fn ask(&mut self, offer: &Offer) -> Option<mpsc::Receiver<bool>>;
    fn start(&mut self);
    fn got(&mut self, bytes: u64);
    fn file(&mut self, index: usize, path: PathBuf);
    fn end(&mut self, how: End);
}

const MAX_FILES: usize = 500;
/// How long the question waits for Accept or Deny (the notice holds as long).
const ASK_FOR: Duration = Duration::from_secs(60);
/// Silence longer than this ends a transfer, keep-alives or not.
const STALL: Duration = Duration::from_secs(90);
/// Handshakes served at once; only one transfer can be asked about or running (Desk::ask).
const MAX_CONNECTIONS: usize = 4;

/// This PC's Quick Share endpoint id, once it is announced: the Send tab leaves it out of its own search.
static ENDPOINT: OnceLock<String> = OnceLock::new();
pub(super) fn our_endpoint() -> Option<&'static str> { ENDPOINT.get().map(String::as_str) }

/// Announces this PC to phones and serves them, one thread per connection, for as long as Sora runs.
pub(crate) fn listen<D: Desk + Send + 'static>(name: &str, dir: PathBuf, desk: impl Fn() -> D + Send + 'static) {
    let Ok(listener) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)) else { return };
    let Ok(port) = listener.local_addr().map(|a| a.port()) else { return };
    let rng = SystemRandom::new();
    let endpoint = ENDPOINT.get_or_init(|| endpoint_id(&rng));
    if !advertise(endpoint, name, port, &rng) { eprintln!("Sora receive: Quick Share cannot announce this PC"); return; }
    std::thread::spawn(move || {
        let busy = Arc::new(AtomicUsize::new(0));
        for tcp in listener.incoming().flatten() {
            // Only the local network: never a request from the internet that got through a forwarded port.
            if !tcp.peer_addr().is_ok_and(|a| crate::lan_receive::local_peer(a.ip())) || busy.load(Ordering::SeqCst) >= MAX_CONNECTIONS { continue; }
            busy.fetch_add(1, Ordering::SeqCst);
            let (mut desk, dir, busy) = (desk(), dir.clone(), busy.clone());
            std::thread::spawn(move || {
                if let Err(e) = serve(tcp, &dir, &mut desk) { eprintln!("Sora receive: {e}"); }
                busy.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
}

/// UKEY2 as the server: returns the auth string, then the phone's keys and ours.
fn server_handshake(s: &mut TcpStream, rng: &SystemRandom) -> AppResult<(Vec<u8>, Keys, Keys)> {
    let bad = || "Quick Share: the secure handshake failed.".to_string();
    let init = read_frame(s)?;
    let hello = Fields::parse(&init).filter(|m| m.int(1) == Some(2)).and_then(|m| m.msg(2)).ok_or_else(bad)?;
    if hello.int(1) != Some(1) || hello.bytes(4) != Some(NEXT_PROTOCOL.as_bytes()) { return Err(bad()); }
    // The phone's promise of the key it will show next (P-256, SHA-512).
    let offers: Vec<Fields> = hello.all(3);
    let promise = offers.iter().find(|c| c.int(1) == Some(100)).and_then(|c| c.bytes(2)).ok_or_else(bad)?;
    let private = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, rng).map_err(|_| bad())?;
    let public = private.compute_public_key().map_err(|_| bad())?;
    let mut random = [0u8; 32];
    rng.fill(&mut random).map_err(|_| bad())?;
    let reply = Pb::new().int(1, 3).msg(2, Pb::new().int(1, 1).bytes(2, &random).int(3, 100).msg(4, key_proto(public.as_ref()))).0;
    write_frame(s, &reply)?;
    let finish = read_frame(s)?;
    if digest::digest(&digest::SHA512, &finish).as_ref() != promise { return Err(bad()); }
    let point = Fields::parse(&finish).filter(|m| m.int(1) == Some(4)).and_then(|m| m.msg(2)).and_then(|m| m.bytes(1).and_then(key_point)).ok_or_else(bad)?;
    let dhs = agreement::agree_ephemeral(private, &agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, &point), |k| digest::digest(&digest::SHA256, k)).map_err(|_| bad())?;
    let (auth, phone, ours) = derive(dhs.as_ref(), &[init.as_slice(), &reply].concat());
    Ok((auth, phone, ours))
}

/// The phone's name out of its EndpointInfo (a flags byte, 16 random bytes, the name's length, the name).
fn sender_name(info: &[u8]) -> String {
    let shown = info.first().is_some_and(|flags| flags & 0x10 == 0);
    let raw = shown.then(|| info.get(17).and_then(|len| info.get(18..18 + *len as usize))).flatten().map(String::from_utf8_lossy).unwrap_or_default();
    let name: String = raw.chars().filter(|c| !c.is_control() && !turns_text(*c)).take(48).collect();
    if name.trim().is_empty() { "Android phone".into() } else { name }
}

/// The files of an Introduction, as (payload id, safe name, size). None: not something Sora takes (text, a link, a
/// Wi-Fi password, nothing, too many files, or sizes and ids that make no sense).
fn files_of(intro: &Fields) -> Option<Vec<(u64, String, u64)>> {
    let list = intro.all(1);
    if list.is_empty() || list.len() > MAX_FILES { return None; }
    let (mut files, mut total): (Vec<(u64, String, u64)>, u64) = (Vec::with_capacity(list.len()), 0);
    for f in &list {
        let (id, size) = (f.int(3)?, f.int(4).unwrap_or(0));
        total = total.checked_add(size).filter(|t| *t <= i64::MAX as u64)?;
        if files.iter().any(|(other, ..)| *other == id) { return None; }
        files.push((id, safe_name(&String::from_utf8_lossy(f.bytes(1).unwrap_or_default())), size));
    }
    Some(files)
}

/// The sharing Response frame: 1 accepts, 2 refuses.
fn respond(ch: &mut Channel, status: u64) -> AppResult<()> { ch.send_sharing(Pb::new().int(1, 2).msg(3, Pb::new().int(1, status))) }
fn goodbye(ch: &mut Channel) {
    let _ = ch.send(&framed(Pb::new().int(1, 6).msg(7, Pb::new())));
    // Read until the phone closes, so that nothing unread makes our close a reset that loses the goodbye.
    let _ = ch.s.set_read_timeout(Some(Duration::from_secs(5)));
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until && !matches!(ch.next(), Err(_) | Ok(Next::Gone)) {}
    let _ = ch.s.shutdown(std::net::Shutdown::Both);
}

/// One phone's connection, from its first message to goodbye.
pub(crate) fn serve<D: Desk>(mut s: TcpStream, dir: &Path, desk: &mut D) -> AppResult<()> {
    let rng = SystemRandom::new();
    let _ = s.set_nodelay(true);
    s.set_read_timeout(Some(Duration::from_secs(20))).map_err(err)?;
    s.set_write_timeout(Some(Duration::from_secs(30))).map_err(err)?;
    let request = read_frame(&mut s)?;
    let from = v1_of(&request).filter(|(k, _)| *k == 1).and_then(|(_, v)| v.msg(2)).map(|r| sender_name(r.bytes(6).unwrap_or_default())).ok_or("Quick Share: not a connection request.")?;
    let (auth, theirs, ours) = server_handshake(&mut s, &rng)?;
    // The phone's ConnectionResponse in the clear, then ours (ACCEPT, os LINUX).
    let answer = read_frame(&mut s)?;
    let accepted = v1_of(&answer).filter(|(k, _)| *k == 2).and_then(|(_, v)| v.msg(3)).map_or(false, |r| r.int(3) == Some(1) || (r.int(3).is_none() && r.int(1) == Some(0)));
    if !accepted { return Ok(()); }
    write_frame(&mut s, &framed(Pb::new().int(1, 2).msg(3, Pb::new().int(1, 0).int(3, 1).msg(4, Pb::new().int(1, 100)))))?;

    let mut ch = Channel::new(s, ours, theirs);
    // No contact certificates: random bytes, then "UNABLE" so the phone treats us as a stranger.
    let pke = Pb::new().bytes(1, &ch.random(72)).bytes(2, &ch.random(6));
    ch.send_sharing(Pb::new().int(1, 3).msg(4, pke))?;
    let until = Instant::now() + Duration::from_secs(30);
    let introduction = loop {
        if Instant::now() > until { return Err("Quick Share: the phone never said what it wants to send.".into()); }
        let frame = match ch.next()? { Next::Sharing(frame) => frame, Next::Gone => return Ok(()), _ => continue };
        match v1_of(&frame).map(|(kind, _)| kind) {
            Some(3) => ch.send_sharing(Pb::new().int(1, 4).msg(5, Pb::new().int(1, 3)))?,
            Some(1) => break frame,
            Some(6) => return Ok(()),
            _ => {}
        }
    };
    let Some(files) = v1_of(&introduction).and_then(|(_, v)| v.msg(2)).and_then(|intro| files_of(&intro)) else { respond(&mut ch, 2)?; goodbye(&mut ch); return Ok(()) };
    let offer = Offer { from, code: pin(&auth), files: files.iter().map(|(_, name, size)| (name.clone(), *size)).collect() };
    let Some(answer) = desk.ask(&offer) else { respond(&mut ch, 2)?; goodbye(&mut ch); return Ok(()) };

    let result = take(&mut ch, dir, &files, answer, desk);
    desk.end(*result.as_ref().unwrap_or(&End::Stopped));
    if matches!(result, Ok(End::Complete | End::Declined)) { goodbye(&mut ch); }
    result.map(|_| ())
}

/// A file on its way in: written as ".part", removed again unless it arrived whole.
struct Incoming { path: PathBuf, file: Option<std::fs::File>, written: u64 }
impl Drop for Incoming {
    fn drop(&mut self) { if self.file.take().is_some() { let _ = std::fs::remove_file(part_of(&self.path)); } }
}

/// From the question to the last byte.
fn take<D: Desk>(ch: &mut Channel, dir: &Path, files: &[(u64, String, u64)], answer: mpsc::Receiver<bool>, desk: &mut D) -> AppResult<End> {
    // The user decides. Meanwhile the phone's keep-alives are answered, and it may still change its mind.
    let until = Instant::now() + ASK_FOR;
    let accepted = loop {
        match answer.try_recv() { Ok(a) => break a, Err(mpsc::TryRecvError::Disconnected) => break false, Err(_) => {} }
        if Instant::now() > until { break false; }
        ch.s.set_read_timeout(Some(Duration::from_millis(100))).map_err(err)?;
        let waiting = ch.s.peek(&mut [0u8; 1]);
        ch.s.set_read_timeout(Some(Duration::from_secs(30))).map_err(err)?;
        match waiting {
            Ok(0) => return Ok(End::Stopped),
            Ok(_) => match ch.next()? {
                Next::Gone => return Ok(End::Stopped),
                Next::Sharing(f) if v1_of(&f).is_some_and(|(k, _)| k == 6) => return Ok(End::Stopped),
                _ => {}
            },
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => {}
            Err(e) => return Err(lost(e)),
        }
    };
    if !accepted { respond(ch, 2)?; return Ok(End::Declined); }
    respond(ch, 1)?;
    desk.start();

    let mut open: HashMap<u64, Incoming> = HashMap::new();
    let mut done = vec![false; files.len()];
    let mut moved = Instant::now();
    while done.contains(&false) {
        if moved.elapsed() > STALL { return Err("Quick Share: the transfer stalled.".into()); }
        let (id, offset, last, body) = match ch.next()? {
            Next::Chunk { id, offset, last, body } => (id, offset, last, body),
            Next::Gone => return Ok(End::Stopped),
            Next::Sharing(f) if v1_of(&f).is_some_and(|(k, _)| k == 6) => return Ok(End::Stopped),
            _ => continue,
        };
        let wrong = || "Quick Share: the phone sent something it had not announced.".to_string();
        let index = files.iter().position(|f| f.0 == id).filter(|i| !done[*i]).ok_or_else(wrong)?;
        let (_, name, size) = &files[index];
        if !open.contains_key(&id) {
            let path = unique(dir, name);
            let file = std::fs::File::create_new(part_of(&path)).map_err(err)?;
            open.insert(id, Incoming { path, file: Some(file), written: 0 });
        }
        let Some(incoming) = open.get_mut(&id) else { return Err(wrong()) };
        if offset != incoming.written || body.len() as u64 > size - incoming.written { return Err(wrong()); }
        if let Some(file) = incoming.file.as_mut() { file.write_all(&body).map_err(err)?; }
        incoming.written += body.len() as u64;
        if !body.is_empty() { moved = Instant::now(); desk.got(body.len() as u64); }
        if !last { continue; }
        if incoming.written != *size { return Err(wrong()); }
        // Closed before the rename; a failed rename leaves no half file behind.
        drop(incoming.file.take());
        let path = incoming.path.clone();
        if let Err(e) = std::fs::rename(part_of(&path), &path) { let _ = std::fs::remove_file(part_of(&path)); return Err(err(e)); }
        open.remove(&id);
        mark_from_outside(&path);
        done[index] = true;
        desk.file(index, path);
    }
    Ok(End::Complete)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake { silent: Option<mpsc::Sender<bool>>, waits: bool, accept: Option<bool>, offered: Vec<(String, u64)>, code: String, from: String, started: bool, got: u64, files: Vec<PathBuf>, ended: Vec<End> }
    impl Desk for Fake {
        fn ask(&mut self, o: &Offer) -> Option<mpsc::Receiver<bool>> {
            (self.from, self.code, self.offered) = (o.from.clone(), o.code.clone(), o.files.clone());
            let (tx, rx) = mpsc::channel();
            if self.waits { self.silent = Some(tx); return Some(rx); }
            tx.send(self.accept?).unwrap();
            Some(rx)
        }
        fn start(&mut self) { self.started = true; }
        fn got(&mut self, n: u64) { self.got += n; }
        fn file(&mut self, _: usize, path: PathBuf) { self.files.push(path); }
        fn end(&mut self, how: End) { self.ended.push(how); }
    }

    /// Sora's own sender stands in for the phone, over loopback.
    fn transfer(accept: Option<bool>, items: Vec<Item>, into: &Path) -> (AppResult<Outcome>, String, Fake, AppResult<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let into = into.to_path_buf();
        let server = std::thread::spawn(move || {
            let mut desk = Fake { accept, ..Default::default() };
            let result = serve(listener.accept().unwrap().0, &into, &mut desk);
            (desk, result)
        });
        let mut code = String::new();
        let out = send(addr, "Test phone", items, |e| if let Event::Code(c) = e { code = c });
        let (desk, result) = server.join().unwrap();
        (out, code, desk, result)
    }
    fn item(path: &Path, name: &str, size: u64) -> Item { Item { path: path.to_string_lossy().into(), name: name.into(), size } }
    fn listed(dir: &Path) -> Vec<String> { let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }

    #[test]
    fn accepted_files_arrive_whole_with_safe_names() {
        let (from, into) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let big: Vec<u8> = (0..(CHUNK * 2 + 777)).map(|i| (i * 31 % 251) as u8).collect();
        let (a, b) = (from.path().join("a"), from.path().join("b"));
        std::fs::write(&a, &big).unwrap();
        std::fs::write(&b, b"hello pc").unwrap();
        std::fs::write(into.path().join("photo.jpg"), b"already here").unwrap();
        let items = vec![item(&a, "photo.jpg", big.len() as u64), item(&b, "..\\..\\notes.txt", 8), item(&from.path().join("b"), "photo.jpg", 8)];
        let (out, code, desk, result) = transfer(Some(true), items, into.path());
        let out = out.unwrap();
        assert!(result.is_ok(), "{result:?}");
        assert!(out.error.is_none() && !out.declined && out.completed.len() == 3);
        assert_eq!((desk.code.as_str(), desk.from.as_str()), (code.as_str(), "Test phone"), "both screens show the same code");
        assert_eq!(desk.offered.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["photo.jpg", "notes.txt", "photo.jpg"]);
        assert_eq!(listed(into.path()), ["notes.txt", "photo (2).jpg", "photo (3).jpg", "photo.jpg"]);
        assert_eq!(std::fs::read(into.path().join("photo (2).jpg")).unwrap(), big);
        assert_eq!(std::fs::read(into.path().join("notes.txt")).unwrap(), b"hello pc");
        assert_eq!(std::fs::read(into.path().join("photo.jpg")).unwrap(), b"already here", "nothing is overwritten");
        assert!(desk.started && desk.got == big.len() as u64 + 16 && desk.files.len() == 3);
        assert_eq!(desk.ended, [End::Complete]);
    }

    #[test]
    fn declined_or_busy_writes_nothing() {
        let (from, into) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let a = from.path().join("a");
        std::fs::write(&a, b"secret").unwrap();
        for (accept, ended) in [(Some(false), vec![End::Declined]), (None, vec![])] {
            let (out, _, desk, result) = transfer(accept, vec![item(&a, "a.txt", 6)], into.path());
            assert!(out.unwrap().declined);
            assert!(result.is_ok(), "{result:?}");
            assert_eq!(desk.ended, ended);
            assert!(!desk.started && listed(into.path()).is_empty());
        }
    }

    #[test]
    fn a_file_that_is_not_the_announced_size_is_dropped() {
        let (from, into) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let a = from.path().join("a");
        std::fs::write(&a, vec![1u8; 1000]).unwrap();
        for announced in [1005u64, 10] {
            let (_, _, desk, result) = transfer(Some(true), vec![item(&a, "a.bin", announced)], into.path());
            assert!(result.is_err(), "announced {announced}");
            assert_eq!(desk.ended, [End::Stopped]);
            assert!(desk.files.is_empty() && listed(into.path()).is_empty(), "no half file stays behind");
        }
    }

    /// Live, on this machine's network: announce, be found by Windows' own search, and take a file at the found address.
    /// cargo test --release quick_share::receive::tests::announce_now -- --ignored --nocapture
    #[cfg(win)]
    #[test]
    #[ignore]
    fn announce_now() {
        let listener = TcpListener::bind("0.0.0.0:0").unwrap();
        let (port, rng) = (listener.local_addr().unwrap().port(), SystemRandom::new());
        let id = endpoint_id(&rng);
        assert!(advertise(&id, "Sora test", port, &rng), "the system took the announcement");
        let found = discover_with(Duration::from_secs(12), |record| println!("{record}")).unwrap();
        let me = found.iter().find(|f| f.endpoint == id).expect("this PC was not found");
        println!("found {} at {}", me.name, me.addr);
        assert_eq!((me.name.as_str(), me.kind, me.addr.port()), ("Sora test", "laptop", port));
        let (from, into) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(from.path().join("a"), b"over the network").unwrap();
        let dir = into.path().to_path_buf();
        let server = std::thread::spawn(move || {
            let (tcp, peer) = listener.accept().unwrap();
            println!("connection from {peer}, local: {}", crate::lan_receive::local_peer(peer.ip()));
            serve(tcp, &dir, &mut Fake { accept: Some(true), ..Default::default() })
        });
        let out = send(me.addr, "Test phone", vec![item(&from.path().join("a"), "a.txt", 16)], |_| {}).unwrap();
        assert!(server.join().unwrap().is_ok() && out.error.is_none() && out.completed.len() == 1);
        assert_eq!(std::fs::read(into.path().join("a.txt")).unwrap(), b"over the network");
    }

    /// Live: a small file to the Sora running on this PC; then answer its notice.
    /// cargo test --release quick_share::receive::tests::send_to_running_sora -- --ignored --nocapture
    #[cfg(win)]
    #[test]
    #[ignore]
    fn send_to_running_sora() {
        let mine: Vec<_> = if_addrs::get_if_addrs().unwrap().into_iter().map(|i| i.ip()).collect();
        let found = discover_with(Duration::from_secs(10), |_| {}).unwrap();
        let sora = found.into_iter().find(|f| f.name.starts_with("Sora") && mine.contains(&f.addr.ip())).expect("Sora is not announced on this PC");
        println!("found {} at {}", sora.name, sora.addr);
        let from = tempfile::tempdir().unwrap();
        std::fs::write(from.path().join("a"), b"Quick Share test from Sora.").unwrap();
        let out = send(sora.addr, "Test phone", vec![item(&from.path().join("a"), "sora-quickshare-test.txt", 27)], |e| if let Event::Code(c) = e { println!("code {c}") }).unwrap();
        println!("completed {} declined {} error {:?}", out.completed.len(), out.declined, out.error);
    }

    /// The phone's side up to its Introduction, for what Sora's own sender never does.
    fn raw_phone(addr: SocketAddr) -> Channel {
        let rng = SystemRandom::new();
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write_frame(&mut s, &framed(Pb::new().int(1, 1).msg(2, Pb::new().str(1, "ABCD").bytes(6, &endpoint_info("Raw phone", &rng))))).unwrap();
        let (_, ours, theirs) = client_handshake(&mut s, &rng).unwrap();
        write_frame(&mut s, &framed(Pb::new().int(1, 2).msg(3, Pb::new().int(1, 0).int(3, 1)))).unwrap();
        read_frame(&mut s).unwrap();
        let mut ch = Channel::new(s, ours, theirs);
        ch.recv_sharing().unwrap(); // its paired key frame
        ch.send_sharing(Pb::new().int(1, 1).msg(2, Pb::new().msg(1, Pb::new().str(1, "half.bin").int(3, 7).int(4, 10)))).unwrap();
        ch
    }

    /// While the question is up, and in the middle of a file.
    #[test]
    fn a_phone_that_gives_up_leaves_nothing() {
        for in_the_middle in [false, true] {
            let into = tempfile::tempdir().unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let dir = into.path().to_path_buf();
            let server = std::thread::spawn(move || {
                let mut desk = Fake { waits: !in_the_middle, accept: Some(true), ..Default::default() };
                let result = serve(listener.accept().unwrap().0, &dir, &mut desk);
                (desk, result)
            });
            let mut ch = raw_phone(addr);
            if in_the_middle {
                ch.recv_sharing().unwrap(); // Accept
                ch.payload(Pb::new().int(1, 7).int(2, 2).int(3, 10), 0, 0, b"abc").unwrap();
                drop(ch);
            } else {
                ch.send(&framed(Pb::new().int(1, 6).msg(7, Pb::new()))).unwrap();
            }
            let (desk, result) = server.join().unwrap();
            assert_eq!(result.is_err(), in_the_middle, "{result:?}");
            assert_eq!(desk.ended, [End::Stopped]);
            assert_eq!(desk.started, in_the_middle);
            assert!(desk.files.is_empty() && listed(into.path()).is_empty(), "no half file stays behind");
        }
    }

    /// A sender whose key does not match what it promised in its first message never reaches the question.
    #[test]
    fn a_broken_key_promise_is_refused_before_asking() {
        let into = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let dir = into.path().to_path_buf();
        let server = std::thread::spawn(move || {
            let mut desk = Fake { accept: Some(true), ..Default::default() };
            let result = serve(listener.accept().unwrap().0, &dir, &mut desk);
            (desk, result)
        });
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let rng = SystemRandom::new();
        write_frame(&mut s, &framed(Pb::new().int(1, 1).msg(2, Pb::new().str(1, "ABCD").bytes(6, &endpoint_info("Liar", &rng))))).unwrap();
        let init = Pb::new().int(1, 2).msg(2, Pb::new().int(1, 1).bytes(2, &[1; 32]).msg(3, Pb::new().int(1, 100).bytes(2, &[0; 64])).str(4, NEXT_PROTOCOL)).0;
        write_frame(&mut s, &init).unwrap();
        read_frame(&mut s).unwrap();
        let private = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &rng).unwrap();
        write_frame(&mut s, &Pb::new().int(1, 4).msg(2, Pb::new().msg(1, key_proto(private.compute_public_key().unwrap().as_ref()))).0).unwrap();
        let (desk, result) = server.join().unwrap();
        assert!(result.is_err() && desk.offered.is_empty() && desk.ended.is_empty());
    }
}
