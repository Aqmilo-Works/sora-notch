//! Records one browser tab. Windows cannot separate a browser's tabs, so Sora opens a small page of its own in that
//! browser; the page asks for a tab with `getDisplayMedia` and sends its sound back as 48 kHz 16-bit stereo PCM.
//!
//! The server listens on 127.0.0.1 only. Who may use it: the address Sora opens carries a random token for this one
//! recording; the Host header must be that address (no DNS rebinding); every change needs the X-Sora header, which
//! another site cannot send here. Recording starts only when the page has a tab with sound.
use super::*;
use std::io::Read as _;
use tiny_http::{Header, Method, Request, Response, Server};

const PAGE: &str = include_str!("tab_page.html");
const SCRIPT: &str = include_str!("tab_page.js");
const WORKLET: &str = include_str!("tab_worklet.js");
/// How long the page may take to be given a tab.
const WAIT: Duration = Duration::from_secs(180);
/// The page sends twice a second, silence included: this long without sound means it is gone.
const GONE: Duration = Duration::from_secs(15);
/// About five seconds of PCM.
const MAX_CHUNK: usize = 1 << 20;

pub(super) struct Feed { pub live: Arc<Live>, pub audio: mpsc::Sender<Vec<u8>> }

/// The page's server and the address to open.
pub(super) fn bind() -> Result<(Server, String), String> {
    let mut raw = [0u8; 24];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut raw).map_err(|_| "No random numbers.".to_string())?;
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let server = Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = server.server_addr().to_ip().ok_or("No local port.")?.port();
    Ok((server, format!("http://127.0.0.1:{port}/t/{token}/")))
}

fn reply(request: Request, code: u16, kind: &str, body: &str) {
    let mut response = Response::from_string(body).with_status_code(code);
    for (name, value) in [("Content-Type", kind), ("Cache-Control", "no-store"), ("Referrer-Policy", "no-referrer"), ("X-Content-Type-Options", "nosniff"),
        ("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'")] {
        if let Ok(header) = Header::from_bytes(name, value) { response.add_header(header); }
    }
    let _ = request.respond(response);
}

/// Serves one recording. `begin` runs when the page has a tab with sound. Returns when cancelled, when nothing was
/// picked in time, or once the recording is over.
pub(super) fn serve(server: Server, url: &str, cancel: &AtomicBool, begin: impl FnOnce() -> Result<Feed, String>) {
    let Some((host, path)) = url.strip_prefix("http://").and_then(|u| u.split_once('/')) else { return };
    let base = format!("/{path}");
    let mut begin = Some(begin);
    let mut feed: Option<Feed> = None;
    let (opened, mut ended) = (Instant::now(), None::<Instant>);
    loop {
        match &feed {
            None if cancel.load(Ordering::SeqCst) || opened.elapsed() > WAIT => return,
            // A short stay after the end, so the page's next request hears that it is over.
            Some(f) if f.live.stop.load(Ordering::SeqCst) => { if ended.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2) { return; } }
            _ => {}
        }
        let Ok(Some(mut request)) = server.recv_timeout(Duration::from_millis(200)) else { continue };
        let header = |name: &str| request.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string());
        let (given_host, marked) = (header("Host"), header("X-Sora").is_some());
        if given_host.as_deref() != Some(host) { reply(request, 403, "text/plain", ""); continue; }
        let Some(name) = request.url().strip_prefix(&base).map(str::to_string) else { reply(request, 404, "text/plain", ""); continue };
        if *request.method() == Method::Get {
            match name.as_str() {
                "" => reply(request, 200, "text/html; charset=utf-8", PAGE),
                "a.js" => reply(request, 200, "text/javascript; charset=utf-8", SCRIPT),
                "w.js" => reply(request, 200, "text/javascript; charset=utf-8", WORKLET),
                _ => reply(request, 404, "text/plain", ""),
            }
            continue;
        }
        if *request.method() != Method::Post || !marked { reply(request, 403, "text/plain", ""); continue; }
        if feed.as_ref().is_some_and(|f| f.live.stop.load(Ordering::SeqCst)) { reply(request, 410, "text/plain", ""); continue; }
        match (name.as_str(), &feed) {
            ("start", None) => {
                if cancel.load(Ordering::SeqCst) { reply(request, 410, "text/plain", ""); continue; }
                match begin.take().map(|b| b()) {
                    Some(Ok(f)) => { feed = Some(f); reply(request, 200, "text/plain", ""); }
                    Some(Err(e)) => { reply(request, 409, "text/plain", &e); return; }
                    None => reply(request, 409, "text/plain", "Already started."),
                }
            }
            ("audio", Some(f)) => {
                let mut pcm = Vec::new();
                let read = request.as_reader().take(MAX_CHUNK as u64 + 1).read_to_end(&mut pcm);
                if read.is_err() || pcm.len() > MAX_CHUNK || pcm.len() % BLOCK as usize != 0 { reply(request, 400, "text/plain", ""); continue; }
                let paused = f.live.paused.load(Ordering::SeqCst);
                let sent = f.audio.send(pcm).is_ok();
                reply(request, if sent { 200 } else { 410 }, "text/plain", if paused { "paused" } else { "" });
            }
            ("stop", Some(f)) => { f.live.stop.store(true, Ordering::SeqCst); reply(request, 200, "text/plain", ""); }
            _ => reply(request, 409, "text/plain", ""),
        }
    }
}

/// The tab's counterpart of `run_capture`: writes what the page sends until the recording stops or the page goes quiet.
/// The page's audio clock runs through silence, so there are no gaps to pad.
pub(super) fn run(mut wav: WavWriter, audio: mpsc::Receiver<Vec<u8>>, live: Arc<Live>) -> Result<PathBuf, String> {
    let mut last = Instant::now();
    let mut failure: Option<String> = None;
    loop {
        let stopping = live.stop.load(Ordering::SeqCst);
        match if stopping { audio.try_recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) } else { audio.recv_timeout(Duration::from_millis(200)) } {
            Ok(pcm) => {
                last = Instant::now();
                if live.paused.load(Ordering::SeqCst) { live.level.store(0, Ordering::SeqCst); continue; }
                let peak = pcm.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs()).max().unwrap_or(0);
                live.level.store(peak as u32, Ordering::SeqCst);
                if let Err(e) = wav.write(&pcm) { failure = Some(write_error(&e)); break; }
                live.recorded_ms.store(wav.bytes * 1000 / u64::from(RATE * BLOCK), Ordering::SeqCst);
            }
            Err(_) if stopping => break,
            Err(e) => {
                if e == mpsc::RecvTimeoutError::Disconnected || last.elapsed() > GONE { failure = Some("The recording page stopped sending, so the recording was saved.".into()); break; }
            }
        }
    }
    if let Some(f) = failure {
        if let Ok(mut e) = live.error.lock() { *e = f; }
        live.stop.store(true, Ordering::SeqCst);
    }
    wav.finish().map_err(|e| format!("Could not finish the file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    fn live() -> Arc<Live> { Arc::new(Live { stop: AtomicBool::new(false), paused: AtomicBool::new(false), level: AtomicU32::new(0), mic_level: AtomicU32::new(0), recorded_ms: AtomicU64::new(0), error: Mutex::new(String::new()) }) }
    fn send(url: &str, method: &str, name: &str, host: Option<&str>, marked: bool, body: &[u8]) -> (u16, String) {
        let (real, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut s = TcpStream::connect(real).unwrap();
        let mark = if marked { "X-Sora: 1\r\n" } else { "" };
        write!(s, "{method} /{path}{name} HTTP/1.1\r\nHost: {}\r\n{mark}Content-Length: {}\r\nConnection: close\r\n\r\n", host.unwrap_or(real), body.len()).unwrap();
        s.write_all(body).unwrap();
        let mut answer = String::new();
        s.read_to_string(&mut answer).unwrap();
        (answer.split(' ').nth(1).unwrap().parse().unwrap(), answer)
    }

    #[test]
    fn only_the_page_with_the_token_records() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tab.wav");
        let (server, url) = bind().unwrap();
        let live = live();
        let (done_tx, done) = mpsc::channel();
        let (served, address, target, cancel) = (live.clone(), url.clone(), path.clone(), Arc::new(AtomicBool::new(false)));
        let thread = thread::spawn(move || serve(server, &address, &cancel, move || {
            let (audio, rx) = mpsc::channel();
            let wav = WavWriter::create(&target).map_err(|e| e.to_string())?;
            let running = served.clone();
            thread::spawn(move || done_tx.send(run(wav, rx, running)));
            Ok(Feed { live: served, audio })
        }));
        let pcm = [7u8; 4000];
        assert_eq!(send(&url, "GET", "", None, false, b"").0, 200);
        assert_eq!(send(&url, "GET", "", Some("evil.example"), false, b"").0, 403, "no DNS rebinding");
        assert_eq!(send(&url.replace("/t/", "/t/0"), "GET", "", None, false, b"").0, 404, "wrong token");
        assert_eq!(send(&url, "POST", "start", None, false, b"").0, 403, "another site cannot add the header");
        assert_eq!(send(&url, "POST", "audio", None, true, &pcm).0, 409, "nothing is taken before start");
        assert!(!path.exists() && !part_path(&path).exists(), "idle until the page has a tab");
        assert_eq!(send(&url, "POST", "start", None, true, b"").0, 200);
        assert_eq!(send(&url, "POST", "start", None, true, b"").0, 409);
        assert_eq!(send(&url, "POST", "audio", None, true, &pcm[..3]).0, 400, "half a frame");
        assert_eq!(send(&url, "POST", "audio", None, true, &pcm).0, 200);
        thread::sleep(Duration::from_millis(500));
        live.paused.store(true, Ordering::SeqCst);
        assert!(send(&url, "POST", "audio", None, true, &pcm).1.ends_with("paused"));
        thread::sleep(Duration::from_millis(500));
        assert_eq!(send(&url, "POST", "stop", None, true, b"").0, 200);
        assert_eq!(send(&url, "POST", "audio", None, true, &pcm).0, 410);
        let saved = done.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(std::fs::read(saved).unwrap()[44..], pcm, "the paused chunk is dropped");
        thread.join().unwrap();
    }

    #[test]
    fn cancel_ends_the_wait_without_recording() {
        let (server, url) = bind().unwrap();
        serve(server, &url, &AtomicBool::new(true), || panic!("must not start"));
    }

    /// For tests/tab-capture.e2e.cjs: a real browser records through this server into SORA_TAB_DIR.
    #[test]
    #[ignore = "driven by tests/tab-capture.e2e.cjs"]
    fn serves_a_real_browser() {
        let dir = PathBuf::from(std::env::var_os("SORA_TAB_DIR").expect("SORA_TAB_DIR"));
        let (server, url) = bind().unwrap();
        std::fs::write(dir.join("url.txt"), &url).unwrap();
        let (done_tx, done) = mpsc::channel();
        let target = dir.join("tab.wav");
        serve(server, &url, &AtomicBool::new(false), move || {
            let (audio, rx) = mpsc::channel();
            let wav = WavWriter::create(&target).map_err(|e| e.to_string())?;
            let live = live();
            let running = live.clone();
            thread::spawn(move || done_tx.send(run(wav, rx, running)));
            Ok(Feed { live, audio })
        });
        done.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    }
}
