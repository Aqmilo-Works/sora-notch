//! This PC's side of one phone's share, as a page in this PC's own browser: files added here appear on that phone's page,
//! and what the phone offers is accepted and listed here.
//!
//! It listens on 127.0.0.1 only, so nothing of it ever crosses the network (the phone's side stays TLS or DTLS). Who may
//! use it: the address Sora opens carries a one-use ticket that turns into an HttpOnly, SameSite=Strict cookie for one
//! tab and one phone; the Host header must be this address (no DNS rebinding); changes need the X-Sora header, which
//! another site cannot send here.
use super::*;

/// Files one phone can have waiting from this PC.
const MAX_ADDED: usize = 100;

struct Tab { id: String, key: String, sid: String }
pub(super) struct Pc { share: Arc<Shared>, port: u16, tickets: Mutex<Vec<(String, String)>>, tabs: Mutex<Vec<Tab>> }
static PC: Mutex<Option<Arc<Pc>>> = Mutex::new(None);

/// The address to open for the phone `sid`; the page's server starts on the first call for a share.
pub(super) fn open(share: &Arc<Shared>, sid: &str) -> AppResult<String> {
    let mut current = PC.lock().map_err(err)?;
    let pc = match current.as_ref().filter(|pc| Arc::ptr_eq(&pc.share, share)) {
        Some(pc) => pc.clone(),
        None => { let pc = start(share.clone())?; *current = Some(pc.clone()); pc }
    };
    let ticket = b64(&random(24));
    pc.tickets.lock().map_err(err)?.push((ticket.clone(), sid.to_string()));
    Ok(format!("http://127.0.0.1:{}/o/{ticket}", pc.port))
}

pub(super) fn start(share: Arc<Shared>) -> AppResult<Arc<Pc>> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(err)?;
    listener.set_nonblocking(true).map_err(err)?;
    let pc = Arc::new(Pc { share, port: listener.local_addr().map_err(err)?.port(), tickets: Mutex::new(Vec::new()), tabs: Mutex::new(Vec::new()) });
    let served = pc.clone();
    std::thread::spawn(move || {
        let active = Arc::new(AtomicUsize::new(0));
        while served.share.alive() {
            match listener.accept() {
                Ok((tcp, _)) => {
                    if active.load(Ordering::SeqCst) >= MAX_CONNECTIONS { continue; }
                    active.fetch_add(1, Ordering::SeqCst);
                    let (pc, active) = (served.clone(), active.clone());
                    std::thread::spawn(move || {
                        let _ = tcp.set_nonblocking(false);
                        let _ = tcp.set_read_timeout(Some(Duration::from_secs(20)));
                        let _ = tcp.set_write_timeout(Some(Duration::from_secs(20)));
                        handle(&pc, &mut BufReader::new(tcp));
                        active.fetch_sub(1, Ordering::SeqCst);
                    });
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    });
    Ok(pc)
}

fn handle<S: Read + Write>(pc: &Pc, r: &mut BufReader<S>) {
    let Some(head) = read_head(r) else { return };
    let sh = &pc.share;
    if head.host != format!("127.0.0.1:{}", pc.port) { return simple(r.get_mut(), "403 Forbidden"); }
    if let Some(given) = head.path.strip_prefix("/o/") {
        let sid = pc.tickets.lock().ok().and_then(|mut t| t.iter().position(|(k, _)| same(k, given)).map(|i| t.remove(i).1));
        let Some(sid) = sid else { return html(r.get_mut(), "410 Gone", stopped_page("Open it again from Sora.")) };
        let (id, key) = (b64(&random(6)), b64(&random(24)));
        let cookie = format!("k={key}; Path=/d/{id}/; HttpOnly; SameSite=Strict");
        let location = format!("/d/{id}/");
        if let Ok(mut tabs) = pc.tabs.lock() { tabs.push(Tab { id, key, sid }); }
        let _ = respond(r.get_mut(), "303 See Other", "text/plain", &[("Location", location), ("Set-Cookie", cookie)], 0, b"");
        return;
    }
    let Some((id, rest)) = head.path.strip_prefix("/d/").and_then(|p| p.split_once('/')) else { return simple(r.get_mut(), "404 Not Found") };
    let sid = pc.tabs.lock().ok().and_then(|tabs| tabs.iter().find(|t| t.id == id && head.cookie.split(';').any(|c| c.trim().strip_prefix("k=").is_some_and(|k| same(k, &t.key)))).map(|t| t.sid.clone()));
    let Some(sid) = sid else { return simple(r.get_mut(), "403 Forbidden") };
    if head.method != "GET" && !head.marked { return simple(r.get_mut(), "403 Forbidden"); }
    match (head.method.as_str(), rest) {
        ("GET", "") => html(r.get_mut(), "200 OK", page_html()),
        ("GET", "a.js") => { let _ = respond(r.get_mut(), "200 OK", "text/javascript; charset=utf-8", &[], SCRIPT.len() as u64, SCRIPT.as_bytes()); }
        ("GET", "state") => { let b = state(sh, &sid).to_string(); let _ = respond(r.get_mut(), "200 OK", "application/json", &[], b.len() as u64, b.as_bytes()); }
        _ if !sh.has(&sid) => simple(r.get_mut(), "410 Gone"),
        ("POST", "touch") => { sh.touch(&sid); simple(r.get_mut(), "204 No Content") }
        ("POST", "end") => { sh.leave(&[sid]); simple(r.get_mut(), "204 No Content") }
        ("POST", "answer") => {
            if sh.state.lock().is_ok_and(|s| s.offer.as_ref().is_some_and(|o| o.sid == sid && o.verdict == Verdict::Pending)) { sh.touch(&sid); sh.decide(head.query == "ok=1"); }
            simple(r.get_mut(), "204 No Content")
        }
        ("PUT", "add") => add(sh, &sid, &head, r),
        _ => simple(r.get_mut(), "404 Not Found"),
    }
}

/// Keeps a copy of a file picked in the page (a browser gives no path), for that phone alone.
fn add<S: Read + Write>(sh: &Shared, sid: &str, head: &Head, r: &mut BufReader<S>) {
    let name = safe_name(&percent_decode(head.query.strip_prefix("name=").unwrap_or("")));
    let Some(len) = head.length.filter(|n| *n <= MAX_UPLOAD) else { return simple(r.get_mut(), "411 Length Required") };
    if sh.state.lock().map_or(true, |s| s.extra.iter().filter(|e| e.sid == sid).count() >= MAX_ADDED) { return simple(r.get_mut(), "429 Too Many Requests"); }
    let Some(folder) = sh.temp() else { return simple(r.get_mut(), "500 Internal Server Error") };
    let Ok((mut file, path)) = create_unique(&folder, &name) else { return simple(r.get_mut(), "500 Internal Server Error") };
    let (mut src, mut buf, mut copied) = (Read::take(&mut *r, len), vec![0u8; 64 * 1024], 0u64);
    while let Ok(n) = src.read(&mut buf) {
        if n == 0 || file.write_all(&buf[..n]).is_err() { break; }
        copied += n as u64;
        sh.touch(sid);
    }
    drop(file);
    if copied != len || !sh.alive() { let _ = std::fs::remove_file(&path); return simple(r.get_mut(), "400 Bad Request"); }
    if let Ok(mut s) = sh.state.lock() { let ok = (!s.asks.contains(sid)).then_some(true); s.extra.push(Extra { sid: sid.to_string(), path, name, size: len, got: false, ok }); }
    simple(r.get_mut(), "201 Created")
}

fn state(sh: &Shared, sid: &str) -> serde_json::Value {
    let Ok(s) = sh.state.lock() else { return serde_json::json!({ "connected": false }) };
    let Some(name) = s.sessions.iter().find(|d| d.0 == sid).map(|d| d.1.clone()) else { return serde_json::json!({ "connected": false }) };
    let offer = s.offer.as_ref().filter(|o| o.sid == sid);
    serde_json::json!({
        "connected": true,
        "name": name,
        "left": s.active.get(sid).map_or(0, |at| IDLE.saturating_sub(at.elapsed()).as_secs()),
        "files": s.extra.iter().filter(|e| e.sid == sid).map(|e| serde_json::json!({ "name": e.name, "size": size_text(e.size), "state": match (e.ok, e.got) { (None, _) => "waiting", (Some(false), _) => "declined", (_, true) => "got", _ => "ready" } })).collect::<Vec<_>>(),
        "offer": offer.filter(|o| o.verdict == Verdict::Pending).map(|o| serde_json::json!({ "count": o.files.len(), "size": size_text(o.files.iter().map(|f| f.1).sum()) })),
        "receiving": offer.filter(|o| o.verdict == Verdict::Accepted && o.done < o.files.len()).map(|o| serde_json::json!({ "done": o.done, "count": o.files.len() })),
        "received": s.received.iter().filter(|(k, _)| k == sid).map(|(_, n)| n.clone()).collect::<Vec<_>>(),
    })
}

fn page_html() -> Vec<u8> {
    format!(r##"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="robots" content="noindex"><meta name="theme-color" content="#000000"><title>Sora</title>{LOOK}</head><body><svg width="0" height="0" focusable="false"><clipPath id="front" clipPathUnits="objectBoundingBox"><path d="M0,0.3226 Q0,0.2516 0.0542,0.2516 H0.4828 Q0.5271,0.2516 0.5517,0.2968 L0.6108,0.3968 Q0.6355,0.4290 0.6700,0.4290 H0.9458 Q1.0000,0.4290 1.0000,0.5000 V0.9290 Q1.0000,1.0000 0.9458,1.0000 H0.0542 Q0.0000,1.0000 0.0000,0.9290 Z"/></clipPath></svg><main><div class="card"><div class="top"><h1 id="name">Phone</h1><div class="ring" id="ring" title="Time left"><svg viewBox="0 0 40 40" fill="none" stroke-width="3"><circle cx="20" cy="20" r="17" stroke="rgba(255,255,255,.12)"/><circle id="arc" cx="20" cy="20" r="17" stroke="rgb(106,168,255)" stroke-linecap="round" stroke-dasharray="106.8"/></svg><span id="left">3:00</span></div></div><p class="status" id="sub" hidden>Connected</p><div id="live"><label class="drop" id="drop"><span class="folder" aria-hidden="true"><i class="back"></i><i class="paper p3"><b>MP3</b></i><i class="paper p2"><b>JPG</b></i><i class="paper p1"><b>PDF</b></i><i class="fly" id="fly"></i><i class="front"></i><span class="lb"><b id="num"></b><span id="cnt"></span></span></span><b class="tt" id="tt">Send files</b><span class="sb" id="hint">Drop them here, or browse</span><input id="pick" type="file" multiple></label><div class="sect" id="ready"><h2>Ready to send</h2><div id="picked"></div></div><div class="sect" id="progress"><h2>In progress</h2><div class="f ask" id="offer" role="alertdialog" aria-labelledby="offer-text" hidden><span class="ic"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11m0 0 5-5m-5 5-5-5M5 20h14"/></svg></span><span class="t"><b id="offer-text"></b><span id="offer-size"></span></span><button class="btn square" id="no" type="button" aria-label="Decline"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18"/></svg></button><button class="btn square main" id="yes" type="button" aria-label="Accept"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 13 4 4 10-10"/></svg></button></div><div id="receiving"></div><div id="sent"></div></div><div class="sect" id="history"><h2><button type="button" aria-expanded="false">History</button></h2><div class="stack" id="stack"><div id="done"></div><div id="got"></div></div></div></div><div class="bar" id="bar"><button class="btn glass" id="end" type="button">Disconnect</button><button class="btn main" id="go" type="button" disabled><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 15V4m0 0L7 9m5-5 5 5M5 20h14"/></svg><span id="go-text">Send</span></button></div></div><footer>Only on this computer · received files go to Downloads\Sora Received</footer></main><script src="a.js"></script></body></html>"##).into_bytes()
}
const LOOK: &str = r##"<style>:root{color-scheme:dark}*{box-sizing:border-box}[hidden]{display:none!important}body{margin:0;min-height:100vh;display:grid;place-items:center;background:#000;color:#f5f5f7;font:14px/1.45 system-ui,-apple-system,sans-serif;-webkit-font-smoothing:antialiased}main{width:min(100% - 48px,380px);padding:48px 0 32px}.card{position:relative;text-align:left;color:#f5f5f7}.hd h1{margin:0;font-size:18px;font-weight:550;line-height:1.35;letter-spacing:-.01em;overflow-wrap:anywhere}.f,.btn.glass{background:rgba(255,255,255,.045);-webkit-backdrop-filter:blur(40px) saturate(140%);backdrop-filter:blur(40px) saturate(140%);border:1px solid rgba(255,255,255,.075);box-shadow:inset 0 1px 0 rgba(255,255,255,.07)}.limits{display:flex;justify-content:space-between;gap:12px;margin-top:10px;color:#58585d;font-size:11px}.f{display:flex;align-items:center;gap:12px;width:100%;min-height:64px;margin-top:8px;padding:12px 14px;border-radius:14px;color:#f5f5f7;font:inherit;text-align:left}.ic{flex:none;display:grid;place-items:center;width:36px;height:36px;border-radius:10px;background:rgba(255,255,255,.055);color:#c7c7cc}.ic svg,.go svg{width:18px;height:18px;stroke-width:1.7}.go{flex:none;display:grid;color:#86868b}.t{flex:1;min-width:0}.t b{display:block;overflow:hidden;font-size:13px;font-weight:550;text-overflow:ellipsis;white-space:nowrap}.t span{display:block;margin-top:2px;color:#86868b;font-size:12px}.t .ok{color:#46c481}.t .busy{color:#6aa8ff}.t .bad{color:#ff9b93}.bar{display:flex;justify-content:flex-end;gap:8px;margin-top:32px}.btn{display:flex;align-items:center;justify-content:center;gap:8px;height:40px;padding:0 18px;border:1px solid transparent;border-radius:10px;background:rgba(255,255,255,.08);color:#f5f5f7;font:inherit;font-size:13px;font-weight:550;cursor:pointer}.btn svg{width:18px;height:18px}.btn.glass:hover{background:rgba(255,255,255,.08)}.btn.main{background:#2f7cf6;color:#fff}.btn.main:hover{background:#2a70df}.btn:disabled{opacity:.45;cursor:default}.btn.square{flex:none;width:40px;padding:0}.f.ask>.t span{color:#6aa8ff}.sect h2{display:flex;align-items:center;gap:12px;margin:24px 0 0;color:#86868b;font-size:11px;font-weight:550}.sect h2::after{content:'';flex:1;height:1px;background:rgba(255,255,255,.1)}#progress:not(:has(.f:not([hidden]))),#history:not(:has(.f)){display:none}.folder{position:relative;width:var(--fw);height:calc(var(--fw)*.7635);margin:calc(var(--fw)*.1) 0 clamp(30px,6vh,52px);animation:float 7s ease-in-out infinite}@keyframes float{50%{transform:translateY(-6px)}}.folder i{position:absolute;display:block}.back{left:4.4%;top:0;width:91.1%;height:92%;border-radius:calc(var(--fw)*.06);background:#2b2b2e;box-shadow:inset 0 0 0 1px #ffffff1a,0 calc(var(--fw)*.08) calc(var(--fw)*.14) #000a}.paper{top:-6%;height:84%;border-radius:calc(var(--fw)*.04);background:#f2f2f3;box-shadow:0 2px 8px #0006}.paper b{position:absolute;left:11%;top:5%;font:600 clamp(9px,calc(var(--fw)*.032),12px)/1 inherit;letter-spacing:.06em;color:#8b8b93}.paper::after{content:'';position:absolute;left:11%;top:19%;width:78%;height:5%;border-radius:99px;background:#d4d4d8}.paper::before{content:'';position:absolute;left:11%;top:40%;width:78%;height:50%;background:repeating-linear-gradient(180deg,#d4d4d8 0 5px,#0000 5px 13px)}.p1{left:9%;width:54%;transform:rotate(-3deg);z-index:3}.p2{left:43%;width:35%;top:-1%;height:80%;transform:rotate(3deg);z-index:2;background:#e4e4e7}.p3{left:65.5%;width:25%;top:5%;height:74%;transform:rotate(6deg);z-index:1;background:#d4d4d8}.front{left:0;top:0;width:100%;height:100%;z-index:4;clip-path:url(#front);-webkit-backdrop-filter:blur(12px);backdrop-filter:blur(12px);background:linear-gradient(90deg,#0000004d,#0000 16%,#0000 84%,#0000004d),linear-gradient(180deg,#ffffff30,#ffffff0d 35%,#000000a6)}.p3 b{left:auto;right:8%}.drop{--fw:200px;position:relative;display:flex;flex-direction:column;align-items:center;margin-top:20px;padding:44px 16px 20px;border:1px solid rgba(255,255,255,.14);border-radius:28px;text-align:center;cursor:pointer;transition:border-color .2s,background-color .2s}.drop:hover,.drop.over{border-color:#6aa8ff;background:rgba(106,168,255,.05)}.drop input{display:none}.drop.off{opacity:.45;pointer-events:none}.drop .folder{display:block;margin:0;perspective:700px}.drop .paper{transition:transform .7s cubic-bezier(.34,1.45,.5,1)}.drop .front{z-index:5;transform-origin:bottom;transition:transform .7s cubic-bezier(.34,1.45,.5,1)}.drop .fly{left:36%;top:0;width:28%;height:62%;z-index:4;border-radius:8px;background:#fff;color:#8b8b93;font:550 10px/1 system-ui,sans-serif;padding:7px 6px;text-align:left;opacity:0}.drop .lb{text-shadow:0 1px 6px #000c;position:absolute;left:16px;bottom:14px;z-index:6;color:#f5f5f7;font-size:11px;line-height:1.3;text-align:left;opacity:0;transform:translateY(6px);transition:opacity .4s,transform .4s}.drop .lb b{display:block;font-size:19px;font-weight:550;font-variant-numeric:tabular-nums}.drop .tt{display:block;margin-top:28px;color:#f5f5f7;font-size:16px;font-weight:550}.drop .sb{display:block;max-width:100%;margin-top:4px;overflow:hidden;color:#86868b;font-size:13px;text-overflow:ellipsis;white-space:nowrap}.drop.off .sb{white-space:normal}.drop.over .p1,.drop:hover .p1{transform:translate(-9px,-31px) rotate(-11deg)}.drop.over .p2,.drop:hover .p2{transform:translate(4px,-38px) rotate(4deg)}.drop.over .p3,.drop:hover .p3{transform:translate(15px,-25px) rotate(15deg)}.drop.over .front,.drop.send .front{transform:rotateX(-24deg)}.drop.send .paper,.drop.done .paper{transform:translateY(6px) rotate(0)}.drop.send .lb,.drop.done .lb{opacity:1;transform:none}.drop.send .fly{animation:fall 1.2s cubic-bezier(.45,0,.2,1) infinite}@keyframes fall{0%{opacity:0;transform:translateY(-115px) rotate(-14deg) scale(1.05)}22%{opacity:1}55%{opacity:1;transform:translateY(-36px) rotate(4deg)}100%{opacity:1;transform:translateY(36px) scale(.9)}}.drop.done .folder{animation:pop .6s cubic-bezier(.34,1.6,.5,1)}@keyframes pop{40%{transform:scale(1.07)}}@media (prefers-reduced-motion:reduce){.drop .folder,.drop.send .fly,.drop.done .folder{animation:none}}.top{display:flex;align-items:center;justify-content:space-between;gap:12px;min-height:40px}.top h1{margin:0;font-size:18px;font-weight:550;letter-spacing:-.01em;overflow-wrap:anywhere}.ring{position:relative;flex:none;width:40px;height:40px}.ring svg{width:40px;height:40px;transform:rotate(-90deg)}.ring span{position:absolute;inset:0;display:grid;place-items:center;color:#a1a1a8;font-size:11px;font-variant-numeric:tabular-nums}#ready:not(:has(.f)){display:none}.x2{flex:none;display:grid;place-items:center;width:40px;height:40px;margin-right:-8px;padding:0;border:0;border-radius:10px;background:none;color:#86868b;cursor:pointer}.x2:hover{background:rgba(255,255,255,.08);color:#f5f5f7}.x2 svg{width:16px;height:16px}.sect h2 button{padding:0;border:0;background:none;color:inherit;font:inherit;cursor:pointer}.stack{position:relative;margin-top:8px;transition:height .5s cubic-bezier(.32,1.2,.5,1)}.stack .f{position:absolute;left:0;right:0;top:0;height:64px;margin:0;background:#0c0c0d;border-color:rgba(255,255,255,.15);transform-origin:50% 0;transition:transform .55s cubic-bezier(.32,1.25,.5,1),opacity .3s}.stack .f>*{transition:opacity .25s}.stack .f.under{cursor:pointer}.stack .f.under>*{opacity:0}.stack .t span{overflow:hidden;white-space:nowrap;text-overflow:ellipsis}@media (prefers-reduced-motion:reduce){.stack,.stack .f{transition:none}}.status{margin:2px 0 0;color:#86868b;font-size:12px}:focus-visible{outline:2px solid #6aa8ff;outline-offset:2px}footer{margin-top:24px;color:#58585d;font-size:11px;text-align:center}</style>"##;
const SCRIPT: &str = r#"const $=s=>document.querySelector(s),post=p=>fetch(p,{method:'POST',headers:{'X-Sora':'1'}}).catch(()=>{});
const svg=d=>'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="'+d+'"/></svg>';
const FILE=svg('M14 3H6v18h12V7zM14 3v4h4'),IMG=svg('M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4'),DOWN=svg('M12 4v11m0 0 5-5m-5 5-5-5M5 20h14');
const row=(name,size,says,cls,icon)=>{const d=document.createElement('div'),i=document.createElement('span'),t=document.createElement('span'),b=document.createElement('b'),m=document.createElement('span'),s=document.createElement('em');
d.className='f';i.className='ic';i.innerHTML=icon||(/\.(png|jpe?g|gif|webp|heic|bmp)$/i.test(name)?IMG:FILE);t.className='t';b.textContent=name;s.className=cls;s.textContent=says;s.style.fontStyle='normal';s.style.display='inline';m.append(size?size+' • ':'',s);t.append(b,m);d.append(i,t);return d};
const SAYS={waiting:'Waiting for the phone to accept',ready:'Not saved yet',got:'Saved on the phone',declined:'Declined on the phone'};
const TONE={waiting:'busy',ready:'busy',got:'ok',declined:'bad'};
let busy=0,asking=false,note=null,seen='',picked=[];
const gone=()=>{$('#live').hidden=true;$('#bar').hidden=true;$('#ring').hidden=true;$('#sub').hidden=false;$('#sub').textContent='Disconnected. Enter the code on the phone again to connect.';document.title='Sora'};
const ask=o=>{const on=!!o;if(on){$('#offer-text').textContent=o.count+(o.count===1?' file':' files')+' from phone';$('#offer-size').textContent=o.size+' • Waiting for you'}
$('#offer').hidden=!on;if(on===asking)return;asking=on;document.title=on?'● Accept files? · Sora':'Sora';
if(note){note.close();note=null}if(on&&window.Notification&&Notification.permission==='granted')note=new Notification('Sora',{body:$('#offer-text').textContent})};
async function poll(){
let j;try{const r=await fetch('state');if(!r.ok)throw 0;j=await r.json()}catch(e){return gone()}
if(!j.connected)return gone();
$('#name').textContent=j.name;
$('#sub').textContent='Connected';$('#left').textContent=Math.floor(j.left/60)+':'+String(j.left%60).padStart(2,'0');$('#arc').style.strokeDashoffset=106.8*(1-j.left/180);
ask(j.offer);
const key=JSON.stringify([j.files,j.received,j.receiving]);if(key!==seen){seen=key;
const over=f=>f.state==='got'||f.state==='declined',line=f=>row(f.name,f.size,SAYS[f.state],TONE[f.state]);
$('#sent').replaceChildren(...j.files.filter(f=>!over(f)).map(line));$('#done').replaceChildren(...j.files.filter(over).map(line));
const r=j.receiving;$('#receiving').replaceChildren(...(r?[row('Receiving from phone','',(r.done+1)+' of '+r.count,'busy',DOWN)]:[]));
$('#got').replaceChildren(...j.received.map(n=>row(n,'','Received from phone','ok',DOWN)))}
setTimeout(poll,1000)}
const drop=$('#drop');
let rest=null;
const look=(state,title,sub)=>{clearTimeout(rest);drop.className='drop '+state;$('#tt').textContent=title;$('#hint').textContent=sub};
const idle=()=>look('','Send files','Drop them here, or browse');
const many=n=>n+(n===1?' file':' files');
let total=0,added=0,failed='';
async function send(files){
if(!files.length)return;if(!busy){total=added=0;failed=''}busy++;total+=files.length;
for(const f of files){
$('#fly').textContent=(f.name.split('.').pop()||'').slice(0,4).toUpperCase();$('#num').textContent=Math.round(added/total*100)+'%';$('#cnt').textContent=(added+1)+' of '+total;look('send','Adding',f.name);
let ok=false;try{ok=(await fetch('add?name='+encodeURIComponent(f.name),{method:'PUT',headers:{'X-Sora':'1'},body:f})).ok}catch(e){}
if(!ok)failed=f.name;added++}
if(--busy)return;
if(failed){look('','Could not add',failed)}else{$('#num').textContent='100%';$('#cnt').textContent=many(total);look('done','Added','Waiting for the phone')}
rest=setTimeout(idle,2600)}
// Nothing leaves before Send: what is picked or dropped waits here and can be taken out.
const bytes=n=>{for(const [u,s] of [['GB',2**30],['MB',2**20],['KB',2**10]])if(n>=s)return (n/s).toFixed(1)+' '+u;return n+' B'};
const staged=()=>{$('#picked').replaceChildren(...picked.map((f,i)=>{const d=row(f.name,'',bytes(f.size),''),x=document.createElement('button');x.type='button';x.className='x2';x.setAttribute('aria-label','Remove '+f.name);x.innerHTML=svg('M6 6l12 12M18 6 6 18');x.onclick=()=>{picked.splice(i,1);staged()};d.append(x);return d}));
$('#go').disabled=!picked.length;$('#go-text').textContent=picked.length?'Send '+many(picked.length):'Send'};
$('#pick').onchange=()=>{picked.push(...$('#pick').files);$('#pick').value='';staged()};
drop.ondragover=e=>{e.preventDefault();drop.classList.add('over')};drop.ondragleave=e=>{if(!drop.contains(e.relatedTarget))drop.classList.remove('over')};
drop.ondrop=e=>{e.preventDefault();drop.classList.remove('over');picked.push(...e.dataTransfer.files);staged()};
$('#yes').onclick=()=>{$('#offer').hidden=true;post('answer?ok=1')};$('#no').onclick=()=>{$('#offer').hidden=true;post('answer?ok=0')};
$('#go').onclick=()=>{const files=picked;picked=[];staged();send(files)};
$('#end').onclick=async()=>{await post('end')};
let last=0;for(const n of ['pointerdown','keydown','dragover','wheel'])addEventListener(n,()=>{if(Date.now()-last>5000){last=Date.now();post('touch')}},{passive:n!=='dragover'});
// The history: a tight pile that dips a little under the mouse, and opens into a list when clicked.
(function(){const box=$('#stack'),head=box.parentNode.querySelector('h2 button');let open=false,hover=false;
const draw=()=>{const cards=[...box.querySelectorAll('.f')],wide=open||cards.length<2,step=hover?12:6;
cards.forEach((c,i)=>{const k=Math.min(i,2);c.style.zIndex=cards.length-i;c.style.transform=wide?'translateY('+i*72+'px)':'translateY('+k*step+'px) scale('+(1-k*.045)+')';c.style.opacity=wide||i<3?1:0;c.inert=!wide&&i>0;c.classList.toggle('under',!wide&&i>0)});
box.style.height=(cards.length?(wide?cards.length*72-8:64+Math.min(cards.length-1,2)*step):0)+'px';
head.textContent='History · '+cards.length;head.setAttribute('aria-expanded',open)};
box.addEventListener('click',e=>{if(!open&&box.querySelectorAll('.f').length>1){e.preventDefault();e.stopPropagation();open=true;draw()}},true);
head.addEventListener('click',()=>{open=!open;draw()});
box.addEventListener('pointerenter',e=>{if(e.pointerType==='mouse'){hover=true;draw()}});box.addEventListener('pointerleave',()=>{hover=false;draw()});
new MutationObserver(draw).observe(box,{childList:true,subtree:true});draw()})();
addEventListener('pointerdown',()=>{if(window.Notification&&Notification.permission==='default')Notification.requestPermission()},{once:true});
poll();"#;
