//! The scenes, a child of notch_ui.rs (it sets the notch's own state). Compiled once for each side.
use super::*;
use super::senses::{Cover, Game, Media, Sky, World};
use std::sync::Arc;
use crate::Shot;

struct Scene { name: &'static str, open: f32, tall: f32, edge: f32, offer: f32, outline: f32, shown: f32, world: World, timer: Option<f64>, square: bool, rec: bool, sizes: [u32; 3], align: Align, note: Option<Notice>, grown: f32, act: fn(&mut Ui), secs: f32, /** Under a MacBook's camera housing. */ camera: bool, /** The display's width, the housing's width and height (points). */ mac: (f32, f32, f32) }
impl Default for Scene { fn default() -> Self { Self { name: "", open: 0.0, tall: 0.0, edge: 0.0, offer: 0.0, outline: 0.0, shown: 1.0, world: base(), timer: None, square: false, rec: false, sizes: [100; 3], align: Align::Center, note: None, grown: 1.0, act: |_| {}, secs: 6.0, camera: false, mac: (1512.0, 185.0, 32.0) } } }
fn base() -> World { World { hour: 11, time: "11:42".into(), date: "Sun, 20 Dec".into(), weather: Some((29, Sky::Rain)), ..Default::default() } }
/// A cover (or a face) with a clear pattern, as a PNG.
fn picture() -> Vec<u8> {
    let img = ::image::RgbImage::from_fn(200, 200, |x, y| { let (dx, dy) = (x as f32 - 100.0, y as f32 - 80.0); if dx * dx + dy * dy < 1800.0 { ::image::Rgb([244, 208, 170]) } else if y > 130 { ::image::Rgb([40, 90, 200]) } else { ::image::Rgb([(x / 2 + 80) as u8, (y / 2 + 60) as u8, 150]) } });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, ::image::ImageFormat::Png).unwrap();
    out.into_inner()
}
fn play(song: u64, film: bool, title: &str, artist: &str, art: bool) -> World { World { song, media: Some(Media { film, title: title.into(), artist: artist.into(), time: Some((3000.0, 6120.0, Instant::now())) }), cover: art.then(|| Arc::new(Cover { song, bytes: picture() })), ..base() } }
fn note(kind: usize, label: &str, title: &str, detail: &str, target: &str, face: bool, px: u32) -> Option<Notice> { Some(Notice::new(kind, label, title, detail, target, face.then(|| super::super::draw::decode(&picture(), px).ok()).flatten()).0) }
fn scenes(k: f32) -> Vec<Scene> {
    let px = (46.0 * k) as u32;
    let chat = |name, title: &str, detail: &str, face| Scene { name, note: note(CHAT, "WhatsApp", title, detail, "wa:1", face, px), ..Default::default() };
    vec![
        Scene { name: "idle", ..Default::default() },
        Scene { name: "idle square", square: true, world: World { weather: Some((31, Sky::Sun)), ..base() }, ..Default::default() },
        Scene { name: "partly", world: World { weather: Some((-7, Sky::Partly)), ..base() }, rec: true, ..Default::default() },
        Scene { name: "moon", world: World { hour: 23, weather: Some((18, Sky::Moon)), ..base() }, ..Default::default() },
        Scene { name: "cloud", world: World { weather: Some((22, Sky::Cloud)), ..base() }, sizes: [100, 40, 60], ..Default::default() },
        Scene { name: "new song", world: play(1 << 33, false, "Sky Over The Harbour", "The Lanterns", true), secs: 1.6, ..Default::default() },
        Scene { name: "music", world: play(1 << 34, false, "Short", "Someone", true), ..Default::default() },
        Scene { name: "music square", square: true, world: play(1 << 35, false, "Short", "Someone", false), ..Default::default() },
        Scene { name: "music and timer", world: play(1 << 36, false, "Short", "Someone", true), timer: Some(754.0), ..Default::default() },
        Scene { name: "film", world: play(1 << 37, true, "A Very Long Film Title: The Return", "", false), ..Default::default() },
        Scene { name: "game", world: World { game: Some(Game { name: "Counter-Strike 2".into(), since: Instant::now() - Duration::from_secs(1600) }), ..base() }, ..Default::default() },
        Scene { name: "timer", timer: Some(1499.0), ..Default::default() },
        Scene { name: "timer ends", timer: Some(3.0), ..Default::default() },
        Scene { name: "sleep", world: World { unused: true, ..base() }, ..Default::default() },
        Scene { name: "overload", world: World { overload: true, ..base() }, ..Default::default() },
        Scene { name: "bump", edge: 1.0, ..Default::default() },
        Scene { name: "bump to mini 50", edge: 0.5, ..Default::default() },
        Scene { name: "bump recording", edge: 1.0, rec: true, ..Default::default() },
        Scene { name: "capsule 40", edge: 1.0, offer: 0.4, ..Default::default() },
        Scene { name: "capsule", edge: 1.0, offer: 1.0, ..Default::default() },
        Scene { name: "opening 25", open: 0.25, ..Default::default() },
        Scene { name: "opening 60", open: 0.6, ..Default::default() },
        Scene { name: "panel", open: 1.0, ..Default::default() },
        Scene { name: "panel tall", open: 1.0, tall: 1.0, ..Default::default() },
        Scene { name: "sliding in", shown: 0.6, ..Default::default() },
        Scene { name: "skeleton", outline: 1.0, ..Default::default() },
        Scene { name: "left", align: Align::Left, ..Default::default() },
        Scene { name: "right small", align: Align::Right, sizes: [60, 30, 100], ..Default::default() },
        Scene { name: "camera idle", camera: true, ..Default::default() },
        Scene { name: "camera bump", camera: true, edge: 1.0, ..Default::default() },
        Scene { name: "camera bump to mini 50", camera: true, edge: 0.5, ..Default::default() },
        Scene { name: "camera capsule", camera: true, edge: 1.0, offer: 1.0, ..Default::default() },
        Scene { name: "camera opening 60", camera: true, open: 0.6, ..Default::default() },
        Scene { name: "camera panel", camera: true, open: 1.0, ..Default::default() },
        Scene { name: "camera small", camera: true, sizes: [0, 0, 0], ..Default::default() },
        Scene { name: "camera left", camera: true, align: Align::Left, ..Default::default() },
        Scene { camera: true, ..chat("camera chat", "Maya", "Are we still on for dinner tonight?", true) },
        Scene { camera: true, edge: 1.0, ..chat("camera chat on bump", "Maya", "Are we still on for dinner tonight?", true) },
        Scene { name: "reminder", note: note(0, "Reminder", "Call the bank", "Reminder", "", false, px), ..Default::default() },
        Scene { name: "event", note: note(1, "Event", "Design review with the team", "Event 14:30", "", false, px), ..Default::default() },
        Scene { name: "alarm on bump", edge: 1.0, note: note(4, "Alarm", "Wake up", "Alarm 07:00", "", false, px), ..Default::default() },
        Scene { name: "water", note: note(3, "Health", "Drink a glass of water", "4 of 8 today", "", false, px), ..Default::default() },
        Scene { name: "water pressed", note: note(3, "Health", "Drink a glass of water", "4 of 8 today", "", false, px), act: |u| { u.water_hot = true; u.press = Spring::new(1.0); }, ..Default::default() },
        Scene { name: "water drunk", note: note(3, "Health", "Drink a glass of water", "5 of 8 today", "", false, px), act: |u| u.drank_at = Some(Instant::now() - Duration::from_secs(5)), ..Default::default() },
        Scene { name: "agent asks", note: note(5, "Agent", "Claude Code", "Wants to run npm test in a very long folder name", "agent-ask:1", false, px), ..Default::default() },
        Scene { name: "agent done", note: note(5, "Agent", "OpenCode", "Finished", "", false, px), ..Default::default() },
        Scene { name: "recorder", note: note(6, "Meeting", "Meeting saved", "Weekly sync", "", false, px), ..Default::default() },
        Scene { name: "receive asks", note: note(RECEIVE, "LocalSend", "Phone", "7 files, 48 MB", "ls-ask:1", false, px), ..Default::default() },
        Scene { name: "receive bar", note: note(RECEIVE, "LocalSend", "Phone", "", "ls-busy", false, px), ..Default::default() },
        chat("chat", "Maya", "Are we still on for dinner tonight? I can pick you up at seven if that helps, just let me know where.", true),
        chat("chat group", "Family", "Dad: The train is late again", false),
        chat("chat no face", "Maya", "ok", false),
        Scene { sizes: [100, 100, 30], ..chat("chat small", "Maya", "Are we still on for dinner tonight?", true) },
        Scene { grown: 0.6, ..chat("chat growing", "Maya", "Are we still on for dinner tonight?", true) },
        Scene { edge: 1.0, ..chat("chat on bump", "Maya", "Are we still on for dinner tonight?", true) },
        Scene { act: |u| { for t in ["Hello?", "Third one, a little longer than the others"] { let n = Notice::new(CHAT, "WhatsApp", "Maya", t, "wa:1", None).0; unsafe { u.merge_notice(&n); u.add_mine("Yes, see you there"); } } }, ..chat("chat lines", "Maya", "First", true) },
        Scene { act: |u| u.notice_hot = true, ..chat("chat hovered", "Maya", "Are we still on for dinner tonight?", true) },
        Scene { act: |u| unsafe { u.start_reply(); }, ..chat("reply empty", "Maya", "Are we still on for dinner tonight?", true) },
        Scene { act: |u| unsafe { u.start_reply(); for c in "Yes! See you at seven, and I will bring the cake as well, promised".encode_utf16() { u.reply_char(c); } for _ in 0..4 { u.reply_key(0x25); } }, ..chat("reply typed", "Maya", "Are we still on for dinner tonight?", true) },
        Scene { act: |u| unsafe { u.start_reply(); u.reply.as_mut().unwrap().error = "Not connected".into(); }, ..chat("reply failed", "Maya", "Are we still on?", true) },
        Scene { name: "chat app logo", note: note(CHAT, "Claude", "Claude", "Your task is done", "", false, px), ..Default::default() },
        Scene { name: "chat mail", note: note(CHAT, "Gmail", "Nora Blum", "Invoice 1042: thank you, the payment has arrived", "", false, px), ..Default::default() },
    ]
}
/// Every scene at `k` device pixels to a point, on a display 1512 points wide.
pub fn draw(k: f32) -> Vec<Shot> { scenes(k).into_iter().map(|s| one(s, k).0).collect() }
/// The closed notch, hovered, with a reminder, opening and open on every kind of Mac: the top of its screen, the housing
/// drawn over the notch (it has no pixels) with a red rim to see it by.
pub fn macs() -> Vec<(String, ::image::RgbImage)> {
    let k = 2.0;
    let all: [(&str, Option<(f32, f32)>, f32); 10] = [
        ("flat 1440 (Intel, M1 Air)", None, 1440.0), ("flat 2560 (iMac, display)", None, 2560.0),
        ("Pro 14 default", Some((185.0, 32.0)), 1512.0), ("Pro 14 more space", Some((220.0, 38.0)), 1800.0), ("Pro 14 larger text", Some((125.0, 22.0)), 1024.0),
        ("Pro 16 default", Some((185.0, 32.0)), 1728.0), ("Pro 16 more space", Some((220.0, 38.0)), 2056.0),
        ("Air 13 default", Some((187.0, 32.0)), 1470.0), ("Air 13 more space", Some((218.0, 37.0)), 1710.0), ("Air 15 default", Some((193.0, 33.0)), 1710.0)];
    all.into_iter().flat_map(|(name, housing, wide)| [(Align::Center, 100), (Align::Center, 0), (Align::Left, 100), (Align::Right, 60)].map(|a| (name, housing, wide, a))).map(|(name, housing, wide, (align, size))| {
        let base = || { let (w, h) = housing.unwrap_or_default(); Scene { camera: housing.is_some(), mac: (wide, w, h), align, sizes: [size; 3], ..Default::default() } };
        let px = (46.0 * k) as u32;
        let states = vec![Scene { edge: 1.0, ..base() }, base(),
            Scene { edge: 1.0, note: note(5, "Agent", "Claude Code", "Wants to run npm test", "agent-ask:1", false, px), ..base() },
            Scene { note: note(CHAT, "WhatsApp", "Maya", "Are we still on for dinner tonight?", "wa:1", true, px), ..base() },
            Scene { open: 0.35, ..base() }, Scene { open: 1.0, ..base() }];
        // As much of the screen as the notch and the housing need.
        let (from, to) = match align { Align::Left => (0.0, (wide / 2.0 + 140.0).min(900.0)), Align::Right => ((wide / 2.0 - 140.0).max(wide - 900.0), wide), Align::Center => (wide / 2.0 - 420.0, wide / 2.0 + 420.0) };
        let tall = [70, 130, 150, 220, 190, 300].map(|h| h * k as u32);
        let mut sheet = ::image::RgbImage::new(((to - from) * k) as u32, tall.iter().sum::<u32>() + 6 * 6);
        let mut top = 0;
        for (s, tall) in states.into_iter().zip(tall) {
            let (shot, left) = one(s, k);
            let bar = housing.map_or(24.0, |h| h.1 + 5.0) * k;
            for y in 0..tall { for x in 0..sheet.width() {
                let (sx, sy) = (x as f32 + from * k, y as f32);
                let mut c = if sy < bar { [196.0, 205.0, 222.0] } else { [92.0 + y as f32 / 12.0, 120.0, 168.0 - y as f32 / 12.0] };
                // Menu titles, to see what the notch hides.
                if sy > bar * 0.36 && sy < bar * 0.62 && ((sx / k) as i32 % 60) < 38 && !(sx > wide * k * 0.36 && sx < wide * k * 0.64) { c = [60.0, 64.0, 74.0]; }
                let (nx, ny) = (sx as i32 - left, y as usize);
                if nx >= 0 && (nx as usize) < shot.w && ny < shot.h {
                    let p = &shot.bgra[(ny * shot.w + nx as usize) * 4..][..4];
                    let a = 1.0 - p[3] as f32 / 255.0;
                    for i in 0..3 { c[i] = p[2 - i] as f32 + c[i] * a; }
                }
                if let Some((w, h)) = housing {
                    let (hx, hy, r) = (((sx - wide * k / 2.0).abs() - w * k / 2.0), sy - h * k, 9.0 * k);
                    let d = if hx > -r && hy > -r { ((hx + r).powi(2) + (hy + r).powi(2)).sqrt() - r } else { hx.max(hy) };
                    if d < 0.0 { c = if d > -2.0 { [170.0, 40.0, 40.0] } else { [0.0; 3] }; }
                }
                sheet.put_pixel(x, top + y, ::image::Rgb(c.map(|v| v.clamp(0.0, 255.0) as u8)));
            } }
            top += tall + 6;
        }
        (format!("{name}, {}{}", match align { Align::Left => "left", Align::Center => "middle", Align::Right => "right" }, if size < 100 { format!(" size {size}") } else { String::new() }), sheet)
    }).collect()
}
/// One scene, and where its left edge is on the screen.
fn one(s: Scene, k: f32) -> (Shot, i32) { unsafe {
    let long_ago = Instant::now() - Duration::from_secs(60);
    {
        let mut ui = Ui::new(HWND(std::ptr::null_mut()), tauri::AppHandle).ok().unwrap();
        ui.dpi = k;
        ui.align = s.align;
        let screen = RECT { left: 0, top: 0, right: (s.mac.0 * k) as i32, bottom: (982.0 * k) as i32 };
        ([ui.fit, ui.notch, ui.card], ui.origin, ui.size) = layout(screen, k, ui.align, s.sizes.map(size_scale));
        if s.camera {
            let at = |v: f32| (v * k) as i32;
            let (wide, housing, tall) = s.mac;
            (ui.drop, ui.camera, ui.wraps) = under_camera(Some((at((wide - housing) / 2.0), at((wide + housing) / 2.0), at(tall))), 0, (ui.origin.0, ui.origin.0 + ui.size.0), closed_span(ui.align, ui.notch, ui.card), ui.align, ui.fit * k);
            ui.size.1 += (ui.drop * ui.fit * k).ceil() as i32;
        }
        ui.new_canvas();
        ui.rt.SetDpi(96.0 * k, 96.0 * k);
        (ui.open, ui.tall, ui.edge, ui.offer, ui.outline, ui.shown) = (Spring::new(s.open), Spring::new(s.tall), Spring::new(s.edge), Spring::new(s.offer), Spring::new(s.outline), Spring::new(s.shown));
        ui.mascot = Mascot::new(99, Look { square: s.square });
        ui.mascot.call(); ui.mascot.dismiss();
        for _ in 0..(s.secs * 60.0) as usize { ui.mascot.step(1.0 / 60.0, &s.world, s.timer, false); }
        senses::show(s.world);
        RECORDING.store(s.rec, Ordering::SeqCst);
        if let Some(n) = s.note { ui.show_notice(n); }
        (s.act)(&mut ui);
        ui.nspring = Spring::new(if ui.notice.is_some() { s.grown } else { 0.0 });
        ui.rspring = Spring::new(1.0);
        // Everything that runs by the clock has settled; the ring stands at seven tenths.
        if let Some(n) = ui.notice.as_mut() { n.born = long_ago; n.merged = long_ago; n.hold_ms = 60_000; n.at = Instant::now() - Duration::from_secs(18); n.refill = 1.0; n.dropped.clear(); }
        if let Some(r) = ui.reply.as_mut() { r.opened = long_ago; r.blink = Instant::now(); }
        let t = Instant::now();
        let turns = 5;
        for _ in 0..turns { ui.render(); }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / turns as f64;
        let (x, _, w, h) = ui.bbox;
        (Shot { name: s.name.into(), w: w as usize, h: h as usize, bgra: pixels(&ui, x, w, h), ms }, ui.origin.0 + x)
    }
} }
