{
// name, color, what it does, and which extra the demo draws
const RODS = [
  ['Stellarwave', [200, 150, 255], 'Clicks the zodiac signs in order while it reels.', 'signs'],
  ['Astraeus Serenade', [255, 190, 80]], ['Castbound', [170, 90, 255]],
  ['Fabulous', [255, 150, 205], 'Keeps hold of the bar when it pops and grows.', 'pop'],
  ['Godbreaker', [255, 95, 60]], ['Ruinous Oath', [255, 70, 70], 'Stays on the fish while the bar turns red and shrinks.', 'shrink'],
  ['Tryhard', [255, 45, 60]], ['Masterline', [255, 225, 150]],
  ['Noiseform', [60, 255, 150], 'Remembers the symbol that flashed and takes the bar to that zone.', 'zone'],
  ["Hades' Scythe", [70, 230, 150]], ['Verdant Oath', [110, 255, 90]], ['Plaguereaver', [150, 200, 90]],
  ['Black Fairy', [126, 190, 140], 'Presses your strike key when the marker reaches the center.', 'strike'],
  ['Halibut Harpoon', [110, 120, 255]],
  ['Lullaby', [190, 160, 255], 'Clicks the beats as they light up, in the melody you pick.', 'beats'],
  ["Pinion's Aria", [190, 160, 255], 'Slides under falling music notes, then goes back to the fish.', 'notes'],
  ['Luminescent Oath', [90, 130, 255], 'Stays on the fish while the bar shrinks and fades to dark blue.', 'shrink', [24, 40, 110]],
  ['Dreambreaker', [120, 150, 220], 'Sees when the controls turn around, and turns with them.'],
].map(([name, rgb, text = 'Follows the fish with the bar.', kind = '', fade = [255, 40, 50]]) => ({name, rgb, text, kind, fade}));

const $ = id => document.getElementById(id), {PI, sin, cos, min, max, hypot, abs, floor, random} = Math, TAU = PI * 2;
const clamp = (v, a = 0, b = 1) => min(b, max(a, v)), mix = (a, b, t) => a + (b - a) * t;
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const ink = (c, a) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${a})`, WHITE = [255, 255, 255];

function spark(g, x, y, r, color, core = .2, turn = 0) {
  g.beginPath();
  for (let i = 0; i < 8; i++) { const a = turn + i * PI / 4, k = i % 2 ? r * core : r; g.lineTo(x + sin(a) * k, y - cos(a) * k); }
  g.fillStyle = color; g.fill();
}
function glow(g, x, y, r, c, a) {
  const f = g.createRadialGradient(x, y, 0, x, y, r);
  f.addColorStop(0, ink(c, a)); f.addColorStop(.5, ink(c, a * .3)); f.addColorStop(1, ink(c, 0));
  g.fillStyle = f; g.fillRect(x - r, y - r, r * 2, r * 2);
}
function fit(c) {
  const d = min(devicePixelRatio || 1, 2), w = c.clientWidth, h = c.clientHeight;
  if (c.width !== (w * d | 0) || c.height !== (h * d | 0)) { c.width = w * d; c.height = h * d; }
  const g = c.getContext('2d'); g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, w, h);
  return [g, w, h];
}

// ---- picking a rod colors the whole page
let rod = 0, hover = -1, color = [...RODS[0].rgb];
const tell = i => { const [b, s] = $('info').children; b.textContent = RODS[i].name; s.textContent = RODS[i].text; };
function pick(i) {
  rod = i; tell(i);
  const [h, p] = $('head').children; h.textContent = RODS[i].name; p.textContent = RODS[i].text;
  for (const b of document.querySelectorAll('[data-rod]')) b.setAttribute('aria-pressed', +b.dataset.rod === i);
  const l = $('list'), b = l.querySelector(`[data-rod="${i}"]`);
  l.scrollTo({left: b.offsetLeft - l.offsetLeft - 20, top: b.offsetTop - l.offsetTop - 200, behavior: still ? 'auto' : 'smooth'});
  game.reset();
}

// The 18 rods make the outline of Starlight's four-pointed star.
const SHAPE = [];
for (let q = 0; q < 4; q++) {
  const at = (r, a) => [sin(a) * r, -cos(a) * r], tip = at(.93, q * PI / 2), dip = at(.38, q * PI / 2 + PI / 4), next = at(.93, (q + 1) * PI / 2);
  // The two edges at the top hold one more rod each.
  const edge = (a, b, n) => { for (let i = 0; i <= n; i++) SHAPE.push([mix(a[0], b[0], i / (n + 1)), mix(a[1], b[1], i / (n + 1))]); };
  edge(tip, dip, q === 0 ? 2 : 1); edge(dip, next, q === 3 ? 2 : 1);
}
const nodes = SHAPE.map(([x, y], i) => {
  const b = document.createElement('button');
  b.dataset.rod = i; b.setAttribute('aria-label', RODS[i].name); b.style.left = 50 + x * 50 + '%'; b.style.top = 50 + y * 50 + '%';
  b.onclick = () => { pick(i); rings.push({x: nodes[i].px, y: nodes[i].py, t: 0, c: RODS[i].rgb}); };
  b.onpointerenter = b.onfocus = () => { hover = i; tell(i); };
  b.onpointerleave = b.onblur = () => { hover = -1; tell(rod); };
  $('star').append(b);
  return {x, y, dx: 0, dy: 0, px: 0, py: 0, big: 0};
});
RODS.map((r, i) => ({...r, i})).sort((a, b) => a.name.localeCompare(b.name)).forEach(r => {
  const b = document.createElement('button');
  b.dataset.rod = r.i; b.style.setProperty('--c', r.rgb.join());
  b.innerHTML = '<svg viewBox="-10 -10 20 20" aria-hidden="true"><path d="M0-10 2-2 10 0 2 2 0 10-2 2-10 0-2-2z"/></svg>';
  b.append(r.name); b.onclick = () => pick(r.i); $('list').append(b);
});

// ---- the sky behind everything
const mouse = {x: -999, y: -999, on: 0}, rings = [];
const stars = Array.from({length: 240}, (_, i) => ({x: random(), y: random(), z: 1 + i % 3, p: random() * 9, dx: 0, dy: 0, vx: 0, vy: 0}));
let mine = [];
try { mine = JSON.parse(localStorage.stars || '[]').filter(s => s.length === 2 && s.every(Number.isFinite)).slice(-40); } catch {}
const keep = () => { try { localStorage.stars = JSON.stringify(mine); } catch {} };
addEventListener('pointermove', e => { mouse.x = e.clientX; mouse.y = e.clientY; mouse.on = 1; }, {passive: true});
document.documentElement.addEventListener('pointerleave', () => mouse.on = 0);
addEventListener('pointerup', e => { if (e.pointerType !== 'mouse') mouse.on = 0; });
addEventListener('pointercancel', () => mouse.on = 0);
// Clicking empty sky hangs a star there, joined to the last one.
document.addEventListener('click', e => {
  if (e.target.closest('a,button,video,#play,#list,h1,h2,h3,p,output') || getSelection().toString()) return;
  const x = e.clientX, y = e.clientY;
  rings.push({x, y, t: 0, c: color});
  for (const s of stars) { const d = hypot(s.sx - x, s.sy - y); if (d < 260 && !still) { const k = (1 - d / 260) * 420 / (d + 20); s.vx += (s.sx - x) * k; s.vy += (s.sy - y) * k; } }
  if (e.target.closest('.hero')) { mine.push([(x + scrollX) / innerWidth, y + scrollY]); mine = mine.slice(-40); keep(); wipe.hidden = false; }
});
const wipe = Object.assign(document.createElement('button'), {textContent: 'Clear my stars', hidden: !mine.length, onclick() { mine = []; keep(); wipe.hidden = true; }});
wipe.style.cssText = 'position:absolute;right:max(5vw,18px);top:84px;min-height:44px;padding:0 16px;border:1px solid #6b6391;border-radius:12px;background:#0a0818d0;font-size:15px';
document.querySelector('.hero').append(wipe);

let T = 0;
function drawSky(dt) {
  const [g, w, h] = fit($('sky')), reach = 150;
  const bg = g.createLinearGradient(0, 0, w * .4, h); bg.addColorStop(0, '#080716'); bg.addColorStop(.55, '#0e0a24'); bg.addColorStop(1, '#05050e');
  g.fillStyle = bg; g.fillRect(0, 0, w, h);
  const size = max(w, h);
  glow(g, w * .8, h * .18, size * .5, color, .17); glow(g, w * .35, h * 1.02, size * .5, [80, 60, 230], .2); glow(g, w * .02, h * .1, size * .3, [200, 60, 170], .09);
  if (mouse.on) glow(g, mouse.x, mouse.y, 230, color, .13);
  for (const s of stars) {
    s.vx -= (s.dx * 9 + s.vx * 2.6) * dt; s.vy -= (s.dy * 9 + s.vy * 2.6) * dt; s.dx += s.vx * dt; s.dy += s.vy * dt;
    if (!still) s.x = (s.x + dt * .0012 * s.z) % 1;
    s.sx = s.x * w + s.dx; s.sy = ((s.y * h * 1.1 - scrollY * .06 * s.z) % (h * 1.1) + h * 1.1) % (h * 1.1) + s.dy;
    const near = mouse.on * clamp(1 - hypot(s.sx - mouse.x, s.sy - mouse.y) / reach), tw = still ? .7 : .6 + .4 * sin(T * (.5 + s.p * .15) + s.p * 7);
    if (near > 0) { g.strokeStyle = ink(color, near * .6); g.lineWidth = 1; g.beginPath(); g.moveTo(mouse.x, mouse.y); g.lineTo(s.sx, s.sy); g.stroke(); }
    if (s.z === 3 || near > .05) spark(g, s.sx, s.sy, 1.4 + s.z * .7 * tw + near * 5, ink(near > .05 ? WHITE : [214, 222, 255], clamp(.3 + .5 * tw + near)), .34);
    else { g.fillStyle = ink([214, 222, 255], .2 + .45 * tw); g.fillRect(s.sx, s.sy, s.z * .8, s.z * .8); }
  }
  // stars you hung
  if (mine.length && scrollY < h * 1.2) {
    g.strokeStyle = ink(color, .5); g.lineWidth = 1.2; g.beginPath(); mine.forEach(([x, y]) => g.lineTo(x * w, y - scrollY)); g.stroke();
    for (const [x, y] of mine) { glow(g, x * w, y - scrollY, 20, color, .5); spark(g, x * w, y - scrollY, 8, '#fff', .24); }
  }
  // the rod constellation
  const b = $('star').getBoundingClientRect();
  if (b.bottom > -60 && b.top < h + 60) {
    const R = b.width / 2, cx = b.left + R, cy = b.top + R, k = 1 - Math.exp(-dt * 9);
    nodes.forEach((n, i) => {
      const x = cx + n.x * R, y = cy + n.y * R, d = hypot(mouse.x - x, mouse.y - y), pull = mouse.on * clamp(1 - d / 170) * .22;
      n.dx += ((mouse.x - x) * pull - n.dx) * k; n.dy += ((mouse.y - y) * pull - n.dy) * k;
      n.big += ((i === hover ? 1 : i === rod ? .7 : 0) - n.big) * k; n.px = x + n.dx; n.py = y + n.dy;
    });
    g.beginPath(); nodes.forEach(n => g.lineTo(n.px, n.py)); g.closePath();
    g.fillStyle = ink(color, .07); g.fill(); g.strokeStyle = ink(color, .5); g.lineWidth = 1.3; g.stroke();
    const now = nodes[hover < 0 ? rod : hover];
    g.strokeStyle = ink(WHITE, .5); g.beginPath(); g.moveTo(cx, cy); g.lineTo(now.px, now.py); g.stroke();
    const beat = still ? 0 : sin(T * 1.3) * .03;
    glow(g, cx, cy, R * .6, color, .5); spark(g, cx, cy, R * (.26 + beat), ink(color, .6), .24, PI / 4); spark(g, cx, cy, R * (.3 + beat), '#fff', .2);
    nodes.forEach((n, i) => { const c = RODS[i].rgb; glow(g, n.px, n.py, 26 + n.big * 26, c, .55); spark(g, n.px, n.py, 12 + n.big * 11, ink(c, 1), .26); spark(g, n.px, n.py, 6 + n.big * 7, '#fff', .3); });
  }
  for (const r of rings) { r.t += dt * 1.3; const a = clamp(1 - r.t); g.strokeStyle = ink(r.c, a * .8); g.lineWidth = 2 * a + .2; g.beginPath(); g.arc(r.x, r.y, 10 + 170 * (1 - a * a), 0, TAU); g.stroke(); }
  while (rings[0]?.t > 1) rings.shift();
}

// ---- the launcher demo
const game = {
  on: false, phase: 'Ready', t: 0, reels: 0, casts: 0, time: 0, fish: .5, v: 0, bar: .5, w: .28, you: null, hit: 0, n: 0, notes: [], run: 0, inside: 0,
  reset() { this.t = 0; this.n = 0; this.hit = 0; this.w = .28; this.notes = []; this.inside = 0; if (this.on) { this.phase = 'Casting'; this.casts++; } },
  toggle() { this.on = !this.on; this.phase = 'Ready'; if (this.on) { this.reels = this.casts = this.time = 0; } this.reset(); $('orb').textContent = this.on ? 'STOP' : 'START'; $('orb').setAttribute('aria-pressed', this.on); },
  step(dt) {
    this.run += ((this.on ? 1 : 0) - this.run) * (1 - Math.exp(-dt * 7)); this.hit = max(0, this.hit - dt * 3);
    if (!this.on) return;
    this.time += dt; this.t += dt;
    const go = (p) => { this.phase = p; this.t = 0; };
    if (this.phase === 'Casting' && this.t > .9) return go('Shaking');
    if (this.phase === 'Shaking' && this.t > 1.2) { this.fish = this.bar = .5; return go('Reeling'); }
    if (this.phase === 'Caught it' && this.t > 1) { this.reset(); return; }
    if (this.phase !== 'Reeling') return;
    const t = this.t, kind = RODS[rod].kind;
    const want = this.you ?? .5 + .3 * sin(t * .9) + .14 * sin(t * 2.1);
    this.fish += clamp(want - this.fish, -dt * 1.5, dt * 1.5);
    let goal = this.fish, wide = .28;
    if (kind === 'pop') wide = .28 * (1 + .8 * clamp(1 - (t % 4) / 1.6));
    if (kind === 'shrink') wide = .28 - .15 * (t % 5) / 5;
    if (kind === 'zone') { this.zone = [2, 0, 3, 1][floor(t / 3.2) % 4]; if (t % 3.2 > 1.7) goal = (this.zone + .5) / 4; if (floor(t / 3.2) > this.n) { this.n++; this.hit = 1; } }
    if (kind === 'notes') {
      if (t > this.n * 1.9 + .6) { this.n++; this.notes.push({x: clamp(this.fish + (random() - .5) * .5, .1, .9), y: 0}); }
      for (const n of this.notes) { n.y += dt * .8; if (n.y > .4) goal = n.x; }
      if (this.notes[0]?.y >= 1) { this.notes.shift(); this.hit = 1; }
    }
    const every = {signs: .7, beats: .6, strike: 1.8}[kind];
    if (every && floor(t / every) > this.n) { this.n++; this.hit = 1; }
    this.w += (wide - this.w) * min(1, dt * 14);
    const half = this.w / 2; this.v += ((clamp(goal, half, 1 - half) - this.bar) * 90 - this.v * 17) * dt; this.bar = clamp(this.bar + this.v * dt, half, 1 - half);
    this.inside = clamp(this.inside + (abs(this.fish - this.bar) < half || kind === 'notes' || kind === 'zone' ? dt : -dt * .5), 0, 9);
    if (this.inside >= 9) { this.reels++; go('Caught it'); }
  },
  draw() {
    const [g, w, h] = fit($('reel')), c = color, r = 78, cx = w / 2, cy = 216, live = c.map((v, i) => mix(v, [255, 110, 135][i], this.run * .85)), kind = RODS[rod].kind, reeling = this.phase === 'Reeling';
    const arc = (R, a, s, lw, col) => { g.beginPath(); g.arc(cx, cy, R, a, a + s); g.lineWidth = lw; g.strokeStyle = col; g.stroke(); };
    const near = press ? .1 : over ? 1 : 0;
    glow(g, cx, cy, r * 2.2, live, .2 + near * .12 + this.hit * .1); g.fillStyle = '#0c0b1e'; g.beginPath(); g.arc(cx, cy, r + near * 3, 0, TAU); g.fill();
    glow(g, cx, cy + 16, r * .9, live, .3); arc(r + near * 3, 0, TAU, 1.5 + this.run * 1.5, ink(live.map(v => mix(v, 255, .3)), 1));
    const spin = still && !this.on ? 0 : T * .22, all = {signs: 12, beats: 3}[kind];
    if (all) for (let i = 0; i < all; i++) { const s = TAU / all, lit = reeling && (kind === 'beats' ? this.n % 3 === i : i <= this.n % 12); arc(r + 14, -PI / 2 + i * s + s * .1, s * .8, lit ? 5 : 3, ink(lit ? c.map(v => mix(v, 255, .5)) : c, lit ? 1 : .25)); }
    else for (let i = 0; i < 2; i++) arc(r + 14, spin + i * PI, 1.5, 2.2, ink(live, .7));
    for (let i = 0; i < 3; i++) { const a = -spin * 1.4 + i * TAU / 3, x = cx + cos(a) * (r + 27), y = cy + sin(a) * (r + 27); arc(r + 27, a, 1.4, 1, ink(live, .35)); glow(g, x, y, 10, live, .9); g.fillStyle = '#fff'; g.beginPath(); g.arc(x, y, 2.2, 0, TAU); g.fill(); }
    spark(g, cx, cy - 22, 22 + near * 3, ink(live, .55), .24, spin); spark(g, cx, cy - 22, 19 + near * 3 + this.hit * 5, '#fff', .22);
    // the bar
    const L = 24, W = w - 48, y = 400, H = 42, X = v => L + v * W, box = (x, y, w, h, q) => { g.beginPath(); g.roundRect(x, y, w, h, q); };
    track = [L, W];
    box(L, y, W, H, 21); g.fillStyle = '#06061299'; g.fill(); g.strokeStyle = ink(c, .5); g.lineWidth = 1; g.stroke();
    for (let i = 1; i < 10; i++) { g.fillStyle = ink(WHITE, .2); g.fillRect(X(i / 10), y + 4, 1, i === 5 ? 9 : 4); g.fillRect(X(i / 10), y + H - (i === 5 ? 13 : 8), 1, i === 5 ? 9 : 4); }
    if (kind === 'zone' && reeling) { box(X(this.zone / 4) + 4, y - 10, W / 4 - 8, 5, 3); g.fillStyle = ink(c, .4 + .6 * (this.t % 3.2 > 1.7)); g.fill(); }
    if (kind === 'notes' && reeling) for (const n of this.notes) { const ny = y - 46 + n.y * 50; glow(g, X(n.x), ny, 16, c, .6); g.fillStyle = '#fff'; g.beginPath(); g.ellipse(X(n.x) - 3, ny + 5, 5, 4, -.4, 0, TAU); g.fill(); g.fillRect(X(n.x) + .5, ny - 9, 2, 14); }
    const a = X(this.bar - this.w / 2), b = this.w * W, hot = kind === 'shrink' ? (.28 - this.w) / .15 : 0, bc = c.map((v, i) => mix(v, RODS[rod].fade[i], clamp(hot)));
    if (reeling) { glow(g, a + b / 2, y + H / 2, b * .8, bc, .35); box(a, y + 5, b, H - 10, 9); g.fillStyle = ink(bc.map(v => v * .85), .95); g.fill(); g.strokeStyle = '#ffffffc0'; g.stroke(); glow(g, X(this.fish), y + H / 2, 24, WHITE, .6); spark(g, X(this.fish), y + H / 2, 17, '#fff', .2); }
    else { box(a, y + 5, b, H - 10, 9); g.setLineDash([6, 5]); g.strokeStyle = ink(c, .5); g.stroke(); g.setLineDash([]); if (this.you !== null) spark(g, X(this.you), y + H / 2, 14, '#ffffffa0', .2); }
    if (kind === 'strike' && reeling) { const p = (this.t / 1.8 % 1); g.fillStyle = ink(WHITE, .9); g.fillRect(X(.5 * p), y - 14, 3, 9); g.fillRect(X(.5) - 1, y - 17, 2, 14); if (this.hit) glow(g, X(.5), y - 10, 30, WHITE, this.hit); }
    box(L, y + H + 9, W * this.inside / 9, 3, 2); g.fillStyle = ink(c, reeling ? .9 : 0); g.fill();
    $('say').firstChild.textContent = this.phase; $('n1').textContent = this.reels; $('n2').textContent = this.casts;
    $('n3').textContent = floor(this.time / 60) + ':' + String(floor(this.time % 60)).padStart(2, '0');
  },
};
let over = false, press = false, track = [0, 1];
const orb = $('orb');
orb.onclick = () => game.toggle(); orb.onpointerenter = () => over = true; orb.onpointerleave = () => over = press = false; orb.onpointerdown = () => press = true; orb.onpointerup = () => press = false;
const you = e => { const y = e.offsetY; game.you = y > 375 && y < 470 ? clamp((e.offsetX - track[0]) / track[1]) : null; };
$('reel').onpointermove = $('reel').onpointerdown = you; $('reel').onpointerleave = () => game.you = null;

pick(0);
let last = performance.now();
function loop(now) {
  const dt = min(.05, (now - last) / 1000); last = now; T += dt;
  const to = RODS[rod].rgb, k = 1 - Math.exp(-dt * 6);
  if (color.some((v, i) => abs(v - to[i]) > .5)) { color = color.map((v, i) => v + (to[i] - v) * k); document.documentElement.style.setProperty('--a', color.map(v => v | 0).join()); }
  drawSky(dt);
  const b = $('play').getBoundingClientRect();
  if (b.bottom > 0 && b.top < innerHeight) { game.step(dt); game.draw(); }
  requestAnimationFrame(loop);
}
requestAnimationFrame(loop);
}
