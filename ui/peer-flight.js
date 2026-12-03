// Sora Contact's transfer picture: one continuous scene with four states (send, paused, done, offline) on one canvas.
// Changing state never restarts it: the paper plane, the lit path and the faces carry on from where they are.
// The faces are page elements under the canvas; the canvas draws the plane, the path and the wind around them.
const W = 680, H = 232, A = [90, 100], B = [590, 100];

const clamp = k => Math.max(0, Math.min(1, k));
const seg = (t, a, b) => clamp((t - a) / (b - a));
const lerp = (a, b, k) => a + (b - a) * k;
const out = k => 1 - (1 - k) ** 3;
const inout = k => (k < .5 ? 4 * k * k * k : 1 - (-2 * k + 2) ** 3 / 2);
const back = k => 1 + 2.7 * (k - 1) ** 3 + 1.7 * (k - 1) ** 2;
const rnd = (a, b) => a + Math.random() * (b - a);
const wrap = a => Math.atan2(Math.sin(a), Math.cos(a));

const P = [[128, 96], [340, -8], [552, 96]];
const bez = u => [0, 1].map(i => (1 - u) ** 2 * P[0][i] + 2 * (1 - u) * u * P[1][i] + u * u * P[2][i]);
const tan = u => Math.atan2(2 * (1 - u) * (P[1][1] - P[0][1]) + 2 * u * (P[2][1] - P[1][1]), 2 * (1 - u) * (P[1][0] - P[0][0]) + 2 * u * (P[2][0] - P[1][0]));

// Messenger-style paper plane, drawn tilted up and to the right, then turned so the nose points along +x.
const turn = ([x, y]) => { const c = Math.cos(.763), s = Math.sin(.763), dx = (x - 12) * 1.4, dy = (y - 12) * 1.4; return [dx * c - dy * s, dx * s + dy * c]; };
const BODY = [[2, 11], [21.6, 3], [18.2, 20], [12.8, 16.2], [9.8, 19.2], [9.2, 14.4]].map(turn);
const FOLD = [[9.2, 14.4], [17.8, 7], [12.8, 16.2]].map(turn);
const TAIL = [[9.2, 14.4], [12.8, 16.2], [9.8, 19.2]].map(turn);
const SHEET = [[-10, -13], [10, -13], [10, 13], [0, 13], [-10, 13], [-10, 0]]; // the same six corners, as a file

// Which side of the buttons the plane comes down on.
const side = x => (x < 340 ? { x: 196, right: false } : { x: 484, right: true });
function leaf(k, x0, y0, a0, at) {
  const x = lerp(x0, at.x, k) + Math.sin(k * Math.PI * 3) * 24 * (1 - k * .6);
  const y = lerp(y0, 190, k * .65 + k * k * .35) - Math.abs(Math.sin(k * Math.PI * 3)) * 9 * (1 - k);
  const heading = at.right ? -Math.cos(k * Math.PI * 3) * .75 : Math.PI + Math.cos(k * Math.PI * 3) * .75;
  return [x, y, a0 + wrap(heading - a0) * out(seg(k, 0, .22))];
}
function rest(t, start, at) {
  const k = seg(t, start, start + .7), hop = Math.abs(Math.sin(k * Math.PI * 2)) * 15 * (1 - k);
  const after = t - start - 1.4, twitch = after > 0 && after % 2.4 < .45 ? Math.sin(after * 38) * .13 * (1 - (after % 2.4) / .45) : 0;
  const angle = lerp(Math.PI * .75 + .45, Math.PI * .75 - .18, out(k)) + twitch;
  return [at.x + (at.right ? 1 : -1) * 6 * out(k), 190 - hop - Math.abs(twitch) * 14, at.right ? Math.PI - angle : angle, twitch];
}

// When the words appear, and when everything has stopped so the buttons can come.
const SAY = { paused: 2.7, offline: 3.3, done: 1.7 }, STILL = { paused: 3.9, offline: 6.1, done: 2.35 };

/**
 * canvas: the 680 x 232 drawing surface. faces(): [mine, theirs]. visible(): is it on screen at all.
 * shake(y): nudge the view. say()/still(): the words may appear / nothing moves any more.
 */
export function createFlight(canvas, { faces, visible, shake, say, still }) {
  const g = canvas.getContext('2d');
  const D = Math.max(2, window.devicePixelRatio || 1);
  canvas.width = W * D; canvas.height = H * D;
  const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

  // state: what is on screen. pose: where the plane was drawn last. from: where it was when the state changed.
  let state = '', raf = 0, timer = 0, began = 0, last = 0, skip = 0, since = 0, flags = {}, parts = [];
  let pose = null, from = null, blend = 0, lift = 0, shown = 0, target = 0, lit = 0, stopAt = .42, asleep = true, half = false;

  function shape(points, color) {
    g.beginPath(); points.forEach((p, i) => g[i ? 'lineTo' : 'moveTo'](p[0], p[1])); g.closePath();
    g.fillStyle = g.strokeStyle = color; g.lineJoin = 'round'; g.lineWidth = 1.2; g.fill(); g.stroke();
  }
  // bank: one wing opens while the other closes. stretch: speed. roll: turning over its own length.
  function plane(x, y, angle, { fold = 1, scale = 1, bank = 0, alpha = 1, stretch = 0, roll = 0 } = {}) {
    if (from && since < blend) { // ease out of wherever the plane was into what the new state asks for
      const k = inout(since / blend);
      x = lerp(from.x, x, k); y = lerp(from.y, y, k) - Math.sin(k * Math.PI) * lift; angle = from.angle + wrap(angle - from.angle) * k;
      fold = lerp(from.fold, fold, k); scale = lerp(from.scale, scale, k); alpha = lerp(from.alpha, alpha, k); roll *= k;
    }
    pose = { x, y, angle, fold, scale, alpha };
    let turned = Math.cos(roll);
    if (Math.abs(turned) < .14) turned = turned < 0 ? -.14 : .14;
    const wing = ([px, py]) => [px, py * (py < 0 ? 1 + bank : 1 - bank)];
    g.save(); g.globalAlpha = alpha; g.translate(x, y); g.rotate(angle); g.scale(scale * (1 + stretch), scale * (1 - stretch * .55) * turned);
    shape(SHEET.map((p, i) => { const b = wing(BODY[i]); return [lerp(p[0], b[0], fold), lerp(p[1], b[1], fold)]; }), turned < 0 ? '#c9d6e6' : '#f6f6f8');
    const detail = seg(fold, .65, 1);
    if (detail) { g.globalAlpha = alpha * detail; shape(FOLD.map(wing), turned < 0 ? '#9fb2c9' : '#c9d6e6'); shape(TAIL.map(wing), '#9fb2c9'); }
    if (fold < .4) { // still reads as a file
      g.globalAlpha = alpha * (1 - fold / .4); g.strokeStyle = '#a1a1aa'; g.lineWidth = 1.6; g.lineCap = 'round';
      for (const [ly, len] of [[-7, 11], [-2, 11], [3, 11], [8, 7]]) { g.beginPath(); g.moveTo(-5.5, ly); g.lineTo(-5.5 + len, ly); g.stroke(); }
    }
    g.restore();
  }

  const once = (key, fn) => { if (!flags[key]) { flags[key] = 1; fn(); } };
  const every = (key, t, gap, fn) => { if (flags[key] === undefined || t - flags[key] >= gap) { flags[key] = t; fn(); } };
  const add = p => parts.push({ vx: 0, vy: 0, gy: 0, age: 0, life: 1, ...p });
  const dust = (x, y) => { for (let i = 0; i < 14; i++) add({ type: 'dust', x: x + rnd(-8, 8), y: y + rnd(-2, 3), vx: rnd(-70, 70), vy: rnd(-45, -5), gy: 90, size: rnd(2, 4.5), life: rnd(.4, .8) }); };
  const ring = (x, y, to, color, life = .6) => add({ type: 'ring', x, y, size: to, color, life });
  const streak = (x, y, vx, len, alpha = .3) => add({ type: 'streak', x, y, vx, size: len, alpha, life: .45 });
  const glyph = (text, x, y, size, color, life, vy = -18) => add({ type: 'glyph', text, x, y, vy, size, color, life });
  const font = size => `700 ${size}px Poppins,system-ui`;

  // Wind stays out of the two faces (and the progress ring), following them when they lean or hop.
  function behindFaces() {
    const both = faces();
    g.beginPath(); g.rect(0, 0, W, H);
    [A, B].forEach((c, i) => {
      const [dx = 0, dy = 0] = (both[i]?.style.translate || '').split(' ').filter(Boolean).map(parseFloat);
      const r = i && state === 'send' ? 43 : 35;
      g.moveTo(c[0] + dx + r, c[1] + dy); g.arc(c[0] + dx, c[1] + dy, r, 0, Math.PI * 2);
    });
    g.clip('evenodd');
  }
  function particles(dt) {
    parts = parts.filter(p => (p.age += dt) < p.life);
    for (const p of parts) {
      const k = p.age / p.life;
      p.vy += p.gy * dt; p.x += p.vx * dt; p.y += p.vy * dt;
      g.save(); g.globalAlpha = 1 - k * k;
      if (p.type === 'dust') { g.fillStyle = '#6f6f77'; g.beginPath(); g.arc(p.x, p.y, p.size * (.6 + k), 0, 7); g.fill(); }
      else if (p.type === 'ring') { g.strokeStyle = p.color; g.lineWidth = 2 * (1 - k) + .5; g.beginPath(); g.arc(p.x, p.y, p.size * out(k), 0, 7); g.stroke(); }
      else if (p.type === 'streak') { behindFaces(); g.globalAlpha = p.alpha * (1 - k); g.strokeStyle = '#f4f4f5'; g.lineWidth = 1.4; g.lineCap = 'round'; g.beginPath(); g.moveTo(p.x, p.y); g.lineTo(p.x + p.size, p.y); g.stroke(); }
      else { g.fillStyle = p.color; g.font = font(p.size * back(seg(k, 0, .35))); g.textAlign = 'center'; g.fillText(p.text, p.x, p.y); }
      g.restore();
    }
  }
  // The path, lit up to `lit`. It stops at the plane's tail and starts again at its nose whenever the plane is on it.
  function path(at) {
    let on = null, best = 16;
    if (at && at.alpha > .5) for (let i = 0; i <= 80; i++) { const p = bez(i / 80), d = Math.hypot(p[0] - at.x, p[1] - at.y); if (d < best) { best = d; on = i / 80; } }
    const line = (a, b, color, width) => { if (b <= a) return; g.beginPath(); for (let i = 0; i <= 60; i++) { const p = bez(lerp(a, b, i / 60)); g[i ? 'lineTo' : 'moveTo'](p[0], p[1]); } g.strokeStyle = color; g.lineWidth = width; g.lineCap = 'round'; g.stroke(); };
    const faint = 'rgba(255,255,255,.09)', tail = 14 / 440, nose = 19 / 440;
    const end = on === null ? lit : Math.min(lit, on - tail);
    if (on === null) line(0, 1, faint, 1.5); else { line(0, on - tail, faint, 1.5); line(on + nose, 1, faint, 1.5); }
    if (end > .004) line(0, end, '#4f9dff', 5);
  }
  const floor = (x, alpha) => { g.strokeStyle = `rgba(255,255,255,${.12 * alpha})`; g.lineWidth = 1.5; g.lineCap = 'round'; g.beginPath(); g.moveTo(x - 46, 200); g.lineTo(x + 48, 200); g.stroke(); };
  const shade = (x, y) => { const k = clamp(1 - (196 - y) / 130); g.fillStyle = `rgba(255,255,255,${.1 * k})`; g.beginPath(); g.ellipse(x, 200, 6 + 12 * k, 2.5, 0, 0, 7); g.fill(); };

  const eyes = i => faces()[i]?.querySelectorAll('i') || [];
  function look(i, x, y) {
    const f = faces()[i]; if (!f || f.classList.contains('sleep') || f.classList.contains('happy')) return;
    const c = i ? B : A, dx = x - c[0], dy = y - c[1], d = Math.hypot(dx, dy) || 1;
    for (const eye of eyes(i)) eye.style.transform = `translate(${dx / d * 7}px,${dy / d * 6}px)`;
  }
  const move = (i, x = 0, y = 0, sx = 1, sy = 1) => { const f = faces()[i]; if (f) { f.style.translate = `${x}px ${y}px`; f.style.scale = `${sx} ${sy}`; } };

  // Fold on your side, pull back, throw.
  function launch(t) {
    const pull = inout(seg(t, .85, 1.15)), x = 150 - pull * 18, y = 98 + pull * 8;
    move(0, -pull * 9, pull * 2, 1 - pull * .05, 1 + pull * .04);
    plane(x, y, -.42 * inout(seg(t, .5, .85)) - pull * .2, { fold: inout(seg(t, .3, .85)), scale: Math.max(0, back(seg(t, 0, .3))) * 1.05, stretch: -.2 * pull, bank: Math.sin(t * 22) * .22 * seg(t, .85, 1.1) });
  }
  const thrown = () => once('whoosh', () => { for (let i = 0; i < 9; i++) streak(rnd(120, 170), rnd(74, 118), rnd(-190, -90), rnd(10, 26), .55); });
  const flick = t => move(0, 11 * Math.sin(seg(t, 1.15, 1.55) * Math.PI), 0, 1 + .08 * Math.sin(seg(t, 1.15, 1.45) * Math.PI), 1);
  const thud = t => shake(Math.sin(t * 70) * 2.5 * (1 - seg(t, 0, .3)));

  const SCENES = {
    send(t, dt) {
      const fresh = flags.fresh;
      // The plane follows the real progress, gently: reports arrive a few times a second.
      if (!fresh || t >= 1.15) shown += (target - shown) * Math.min(1, dt * 3);
      if (fresh && t < 1.15) return launch(t);
      if (fresh) { thrown(); flick(t); }
      const u = shown, p = bez(u), k = fresh ? out(seg(t, 1.15, 1.6)) : 1;
      const x = lerp(132, p[0], k) + Math.sin(t * 1.7) * 7 * k, y = lerp(106, p[1], k) + (Math.sin(t * 4.2) * 5 + Math.sin(t * 2.1) * 2) * k;
      const phase = (t - 2.6) % 3.1, rolling = t > 2.6 && phase < .75 && u > .04;
      every('wind', t, rolling ? .045 : .11, () => streak(x - rnd(26, 60), y + rnd(-16, 16), rnd(-190, -90), rnd(8, 24)));
      plane(x, y, (fresh ? lerp(-.6, tan(u), k) : tan(u)) + Math.cos(t * 4.2) * .24 * k, {
        scale: 1.05 * (1 + Math.sin(t * 1.7) * .06), bank: Math.sin(t * 11) * .17 + Math.sin(t * 2.6) * .14,
        stretch: (fresh ? .3 * (1 - seg(t, 1.15, 1.8)) : 0) + Math.max(0, Math.cos(t * 1.7)) * .07, roll: rolling ? inout(phase / .75) * Math.PI * 2 : 0,
      });
      const near = seg(u, .86, 1); move(1, 0, -near * 4, 1 + near * .05, 1 + near * .05);
    },

    paused(t) {
      const [px, py] = bez(stopAt), a = tan(stopAt), at = side(px);
      let x = px, y = py, angle = a, bank = Math.sin(t * (t < 1.35 ? 32 : 12)) * (t < 1.35 ? .38 : .26);
      if (t < .9) {
        const s = seg(t, .15, .9);
        x += Math.sin(t * 47) * 3.5 * s; y += Math.sin(t * 31) * 3 * s; angle += Math.sin(t * 25) * .22 * s;
        every('gust', t, .055, () => streak(px + rnd(40, 110), py + rnd(-22, 22), rnd(-420, -260), rnd(16, 34), .5));
        if (t > .4) once('bang', () => glyph('!', px + 6, py - 18, 24, '#dec9b5', .8, -6));
      } else if (t < 1.35) { // stall
        const k = out(seg(t, .9, 1.35)); x += 10 * k; y -= 11 * k; angle = lerp(a, -1.25, k);
      } else if (t < 1.8) { // one tumble
        const k = seg(t, 1.35, 1.8); x = px + 10 - 14 * k; y = py - 11 + 26 * k * k; angle = -1.25 + inout(k) * (Math.PI * 2 + 1.9);
        every('flake', t, .09, () => streak(x + rnd(-6, 6), y - rnd(6, 14), rnd(-30, 30), 6, .5));
      } else if (t < 3.1) {
        [x, y, angle] = leaf(seg(t, 1.8, 3.1), px - 4, py + 15, .65, at);
        every('flake', t, .14, () => streak(x - 6, y - rnd(12, 20), 0, 12, .35));
      } else {
        once('hit', () => dust(at.x, 196)); if (t < 3.5) thud(t - 3.1);
        let twitch;
        [x, y, angle, twitch] = rest(t, 3.1, at); bank = Math.sin(t * 28) * Math.min(.32, Math.abs(twitch) * 2.6);
      }
      if (t > 1.5) { floor(at.x, seg(t, 1.5, 2)); shade(x, y); }
      plane(x, y, angle, { bank, scale: 1.05 });
      move(0, 0, Math.sin(seg(t, 3.1, 3.5) * Math.PI) * 4);
    },

    // Nothing was sent: they are offline (asleep, a big Z) or they said no.
    offline(t) {
      const stop = flags.fresh ? .34 : stopAt, [sx, sy] = bez(stop), at = side(sx - 40);
      if (flags.fresh && t < 1.1) return launch(t);
      if (flags.fresh) { thrown(); flick(t); }
      let x, y, angle, fold = 1, scale = 1.05, alpha = 1, bank = Math.sin(t * 12) * .24;
      const stretch = flags.fresh ? .3 * (1 - seg(t, 1.1, 1.7)) : 0;
      if (t < 2.1) {
        const k = out(seg(t, 1.1, 2.1)), u = stop * k, p = bez(u), j = out(seg(t, 1.1, 1.5));
        x = lerp(132, p[0], j); y = lerp(106, p[1], j) + Math.sin(t * 6) * 2.5; angle = lerp(-.6, tan(u), j);
      } else if (t < 2.5) { // bonk
        once('bonk', () => glyph('?', sx + 4, sy - 20, 20, '#dec9b5', .9, -8));
        const k = seg(t, 2.1, 2.5); x = sx - 40 * out(k); y = sy - 14 * Math.sin(k * Math.PI); angle = tan(stop) - inout(k) * (Math.PI * 2 - .9);
      } else if (t < 3.7) {
        [x, y, angle] = leaf(seg(t, 2.5, 3.7), sx - 40, sy, .55, at);
        every('flake', t, .14, () => streak(x - 6, y - rnd(12, 20), 0, 12, .35));
      } else if (t < 4.2) {
        once('hit', () => dust(at.x, 196)); if (t < 4) thud(t - 3.7);
        [x, y, angle] = rest(t, 3.7, at); bank = 0;
      } else if (t < 4.9) { // it opens up into your file again
        const k = inout(seg(t, 4.2, 4.8)), r = rest(4.2, 3.7, at);
        x = r[0]; y = lerp(r[1], 182, k); angle = r[2] + wrap(-r[2]) * k; fold = 1 - k; bank = 0;
      } else { // and comes home
        const k = inout(seg(t, 4.9, 5.8));
        x = lerp(rest(4.2, 3.7, at)[0], 118, k); y = lerp(182, 106, k) - Math.sin(k * Math.PI) * 30; angle = Math.sin(k * Math.PI * 2) * .3; fold = 0;
        scale = 1.05 * (1 - seg(k, .65, 1) * .8); alpha = 1 - seg(k, .8, 1); bank = 0;
        if (k >= 1) once('home', () => ring(A[0], A[1], 48, 'rgba(143,193,255,.8)', .6));
        const gulp = Math.sin(seg(t, 5.75, 6.1) * Math.PI); move(0, 0, 0, 1 + gulp * .1, 1 - gulp * .1);
      }
      if (asleep && flags.fresh && t > 1.35 && t < 2.1) { // a big sleepy Z drifts over from the other side
        const z = inout(seg(t, 1.35, 2.1));
        g.save(); g.fillStyle = '#8fc1ff'; g.textAlign = 'center'; g.font = font(12 + 22 * z); g.fillText('Z', lerp(556, sx + 36, z), lerp(66, sy + 12, z) + Math.sin(z * 9) * 6); g.restore();
      }
      if (t > 2.7 && t < 5.4) floor(at.x, seg(t, 2.7, 3.1) * (1 - seg(t, 4.9, 5.4)));
      if (t > 2.7 && t < 4.9) shade(x, y);
      if (alpha > 0) plane(x, y, angle, { fold, scale, alpha, bank, stretch });
    },

    done(t) {
      const loop = k => [lerp(552, 590, k) + Math.sin(k * Math.PI * 2) * 34, lerp(96, 38, k) - (1 - Math.cos(k * Math.PI * 2)) * 13];
      if (t < 1) { // loop the loop
        const k = inout(t), p = loop(k), q = loop(Math.min(1, k + .015)), r = loop(Math.max(0, k - .015));
        plane(p[0], p[1], Math.atan2(q[1] - r[1], q[0] - r[0]), { bank: Math.sin(t * 13) * .24, scale: 1.05, stretch: Math.sin(inout(t) * Math.PI) * .18 });
      } else if (t < 1.4) { // open up again
        const k = inout(seg(t, 1, 1.35)); plane(590, 38 - 4 * Math.sin(k * Math.PI), lerp(0, -Math.PI * 2, k), { fold: 1 - k, scale: 1.05 + .2 * k });
      } else if (t < 1.65) { // into their hands
        const k = seg(t, 1.4, 1.65) ** 2; plane(590, lerp(38, 98, k), 0, { fold: 0, scale: lerp(1.25, .2, k), alpha: 1 - k * .6 });
      } else {
        once('yay', () => { faces().forEach(f => f.classList.add('happy')); [0, 1].forEach(i => eyes(i).forEach(e => (e.style.transform = ''))); ring(590, 100, 74, '#4f9dff', .7); });
        const s = seg(t, 1.65, 2.1), squash = Math.sin(s * Math.PI * 3) * .2 * (1 - s);
        const hop = d => -Math.abs(Math.sin(Math.max(0, t - d) * 7.5)) * 14 * clamp(1 - (t - d) / 1.3);
        move(1, 0, hop(1.9), 1 + squash, 1 - squash); move(0, 0, hop(2.1));
        const b = Math.max(0, back(seg(t, 1.65, 2.05)));
        g.save(); g.translate(340, 44); g.scale(b, b);
        g.fillStyle = '#4f9dff'; g.beginPath(); g.arc(0, 0, 20, 0, 7); g.fill();
        const d = seg(t, 1.95, 2.3);
        g.strokeStyle = '#fff'; g.lineWidth = 3.5; g.lineCap = g.lineJoin = 'round'; g.setLineDash([32, 32]); g.lineDashOffset = 32 * (1 - d);
        if (d > 0) { g.beginPath(); g.moveTo(-8, 0); g.lineTo(-2, 6); g.lineTo(9, -6); g.stroke(); }
        g.restore();
      }
    },
  };

  function frame(now) {
    // Off screen (panel closed, another tab): draw nothing and keep the scene's clock where it is.
    if (!visible()) { const hidden = performance.now(); timer = setTimeout(() => { began += performance.now() - hidden; last = performance.now(); raf = requestAnimationFrame(frame); }, 300); return; }
    // Once everything has landed only small things move: half the frames are enough.
    if (flags.still && (half = !half)) { raf = requestAnimationFrame(frame); return; }
    const dt = Math.min(.05, (now - last) / 1000); last = now;
    since = Math.max(0, (now - began) / 1000);
    const t = since + skip, run = state;
    g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, W, H);
    // The lit part glides to wherever this state wants it, so it never jumps.
    const want = run === 'send' ? shown : run === 'paused' ? stopAt : run === 'done' ? 1 : 0;
    lit += (want - lit) * (run === 'send' && since > .9 ? 1 : Math.min(1, dt * 6));
    const before = pose; pose = null;
    path(before);
    SCENES[run](t, dt);
    particles(dt);
    if (pose && pose.alpha > .2) { look(0, pose.x, pose.y); look(1, pose.x, pose.y); }
    else if (run === 'offline') look(0, B[0], B[1]);
    if (SAY[run] !== undefined && t >= SAY[run]) once('say', say);
    if (STILL[run] !== undefined && t >= STILL[run]) once('still', still);
    raf = requestAnimationFrame(frame);
  }

  function stop() { cancelAnimationFrame(raf); clearTimeout(timer); }

  return {
    state: () => state,
    // Where the plane is along the path (for tests and "Stopped at").
    progress: () => target,
    setProgress(k) { target = clamp(k); },
    /** Change state. `sleeping`: the other face sleeps (offline). `at`: where a stopped transfer broke off. */
    go(name, { sleeping = true, at } = {}) {
      stop();
      const was = state;
      state = SCENES[name] ? name : '';
      shake(0);
      if (!state) { pose = from = null; parts = []; shown = target = lit = 0; return; }
      asleep = sleeping;
      const both = faces();
      both.forEach((f, i) => { f.style.translate = f.style.scale = ''; f.classList.remove('happy', 'sleep'); eyes(i).forEach(e => (e.style.transform = '')); });
      if (state === 'paused' || (state === 'offline' && asleep)) both[1]?.classList.add('sleep');
      // Carry on only between different states, and only if there is a plane on screen to carry on with.
      const carry = !!(was && was !== state && pose && pose.alpha > .2);
      const resume = state === 'send' && was === 'paused';
      from = carry ? { ...pose } : null;
      if (state === 'send') { if (!resume) { from = null; pose = null; shown = target = lit = 0; parts = []; } else { shown = stopAt; target = Math.max(target, stopAt); } }
      if (state === 'paused') stopAt = Math.max(.04, Math.min(.95, at ?? target));
      if (state === 'offline') stopAt = carry ? Math.max(.25, Math.min(.9, shown)) : .34;
      if (!from && state !== 'send') { lit = state === 'paused' ? stopAt : state === 'done' ? 1 : 0; pose = null; }
      flags = { fresh: !from && !resume };
      blend = state === 'send' ? .9 : state === 'done' && was !== 'send' ? .8 : .45;
      lift = resume ? 26 : 0;
      skip = state === 'offline' && from ? 2.1 : 0;
      if (state !== 'send' && calm()) skip = 20;
      began = last = performance.now(); since = 0;
      raf = requestAnimationFrame(frame);
    },
    stop,
  };
}
