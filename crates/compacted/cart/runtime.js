// Compacted console runtime. Runs inside the sandboxed screen frame, never in the player.
// A cart is plain JavaScript that defines _init/_update/_draw and reads the year from Y.
'use strict';
const W = 256, H = 144;
const PAL = [0x000000, 0x1d2b53, 0x7e2553, 0x008751, 0xab5236, 0x5f574f, 0xc2c3c7, 0xfff1e8,
  0xff004d, 0xffa300, 0xffec27, 0x00e436, 0x29adff, 0x83769c, 0xff77a8, 0xffccaa];
const canvas = document.querySelector('canvas');
// Styles are set from here: the screen's policy allows no inline styles on compacted.dev.
for (const el of [document.documentElement, document.body]) {
  Object.assign(el.style, { margin: '0', height: '100%', background: '#000', overflow: 'hidden', touchAction: 'pan-y' });
}
Object.assign(canvas.style, { width: '100%', height: '100%', objectFit: 'contain', imageRendering: 'pixelated', display: 'block' });
const ctx = canvas.getContext('2d');
const img = ctx.createImageData(W, H);
const px = new Uint32Array(img.data.buffer);
const RGBA = PAL.map(c => 0xff000000 | ((c & 0xff) << 16) | (c & 0xff00) | (c >> 16));
const fb = new Uint8Array(W * H);

// 3x5 font: five rows of three bits, top row first.
const GLYPHS = {
  '0': '75557', '1': '26227', '2': '71747', '3': '71317', '4': '55711', '5': '74717', '6': '74757',
  '7': '71111', '8': '75757', '9': '75717', A: '25755', B: '65656', C: '34443', D: '65556', E: '74647',
  F: '74644', G: '34553', H: '55755', I: '72227', J: '11152', K: '55655', L: '44447', M: '57755',
  N: '65555', O: '25552', P: '65644', Q: '25563', R: '65655', S: '34216', T: '72222', U: '55553',
  V: '55522', W: '55775', X: '55255', Y: '55222', Z: '71247', ' ': '00000', '.': '00002', ',': '00024',
  ':': '02020', '-': '00700', '+': '02720', '%': '51245', '/': '11244', "'": '22000', '!': '22202',
  '?': '71302', '(': '12221', ')': '42224', '#': '57575', '@': '25543', '&': '25253', '*': '52500',
  '_': '00007', '<': '12421', '>': '42124', '=': '07070', '×': '05250', '·': '00200', '"': '55000',
  '→': '46764', '←': '13731', ';': '02024', '[': '64446', ']': '31113', '|': '22222', '~': '00360',
  '^': '25000', '$': '36236', '…': '00005', '—': '00700', '–': '00700', '’': '22000', '‘': '22000',
  '“': '55000', '”': '55000', '♥': '57720', '★': '27752',
};

function cls(c = 0) { fb.fill(c & 15); }
function pset(x, y, c) {
  x |= 0; y |= 0;
  if (x >= 0 && x < W && y >= 0 && y < H) fb[y * W + x] = c & 15;
}
function pget(x, y) {
  x |= 0; y |= 0;
  return x >= 0 && x < W && y >= 0 && y < H ? fb[y * W + x] : 0;
}
function rectfill(x0, y0, x1, y1, c) {
  x0 = Math.max(0, Math.min(x0, x1) | 0); x1 = Math.min(W - 1, Math.max(x0, x1) | 0);
  y0 = Math.max(0, Math.min(y0, y1) | 0); y1 = Math.min(H - 1, Math.max(y0, y1) | 0);
  for (let y = y0; y <= y1; y++) fb.fill(c & 15, y * W + x0, y * W + x1 + 1);
}
function rect(x0, y0, x1, y1, c) {
  line(x0, y0, x1, y0, c); line(x0, y1, x1, y1, c); line(x0, y0, x0, y1, c); line(x1, y0, x1, y1, c);
}
function line(x0, y0, x1, y1, c) {
  x0 |= 0; y0 |= 0; x1 |= 0; y1 |= 0;
  const dx = Math.abs(x1 - x0), dy = -Math.abs(y1 - y0), sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1;
  let e = dx + dy;
  for (let n = 0; n < 2048; n++) {
    pset(x0, y0, c);
    if (x0 === x1 && y0 === y1) break;
    const e2 = 2 * e;
    if (e2 >= dy) { e += dy; x0 += sx; }
    if (e2 <= dx) { e += dx; y0 += sy; }
  }
}
function circfill(cx, cy, r, c) {
  for (let y = -r; y <= r; y++) {
    const w = Math.floor(Math.sqrt(r * r - y * y + r * 0.8));
    rectfill(cx - w, cy + y, cx + w, cy + y, c);
  }
}
function circ(cx, cy, r, c) {
  for (let a = 0; a < 64; a++) pset(cx + Math.cos(a / 64 * 6.2832) * r, cy + Math.sin(a / 64 * 6.2832) * r, c);
}
// Width in pixels, counting characters as print draws them (one glyph per code point).
function textw(s, scale = 1) { return [...String(s).toUpperCase()].length * 4 * scale - scale; }
function print(s, x, y, c = 7, scale = 1) {
  s = String(s).toUpperCase(); x |= 0; y |= 0;
  for (const ch of s) {
    const g = GLYPHS[ch] || GLYPHS['?'];
    for (let r = 0; r < 5; r++) {
      const bits = +g[r];
      for (let b = 0; b < 3; b++) {
        if (bits & (4 >> b)) {
          if (scale === 1) pset(x + b, y + r, c);
          else rectfill(x + b * scale, y + r * scale, x + b * scale + scale - 1, y + r * scale + scale - 1, c);
        }
      }
    }
    x += 4 * scale;
  }
  return x;
}

// Buttons: 0 left, 1 right, 2 up, 3 down, 4 O (Z, C, Space), 5 X (X, V, Enter).
// On touch: tap the left third for ←, the right third for →, the middle for O; swipe to page.
const KEYS = { ArrowLeft: 0, ArrowRight: 1, ArrowUp: 2, ArrowDown: 3, z: 4, c: 4, ' ': 4, x: 5, v: 5, Enter: 5 };
const down = new Array(6).fill(false), taps = new Array(6).fill(false);
function press(b, on) {
  if (on && !down[b]) taps[b] = true;
  down[b] = on;
}
// Tell the player a person is playing, so it stops any autoplay.
function touched() { parent.postMessage({ type: 'input' }, '*'); }
addEventListener('keydown', e => {
  const b = KEYS[e.key.length === 1 ? e.key.toLowerCase() : e.key];
  if (b !== undefined) { press(b, true); e.preventDefault(); touched(); }
});
addEventListener('keyup', e => {
  const b = KEYS[e.key.length === 1 ? e.key.toLowerCase() : e.key];
  if (b !== undefined) press(b, false);
});
let touchAt = null;
addEventListener('pointerdown', e => { touchAt = [e.clientX, e.clientY]; });
addEventListener('pointercancel', () => { touchAt = null; });
addEventListener('pointerup', e => {
  if (!touchAt) return;
  const dx = e.clientX - touchAt[0], dy = e.clientY - touchAt[1];
  touchAt = null;
  if (Math.abs(dx) > 24 && Math.abs(dx) > Math.abs(dy)) taps[dx < 0 ? 1 : 0] = true;
  else if (Math.abs(dy) <= 24) taps[e.clientX < innerWidth / 3 ? 0 : e.clientX > innerWidth * 2 / 3 ? 1 : 4] = true;
  else return;
  touched();
});
function btn(i) { return down[i]; }
function btnp(i) { return taps[i]; }

// Carts synthesize mono samples here; the player's Sound button owns playback.
const SOUND_RATE = 22050;
// The player drops longer audio; failing here tells the cart's author why it is silent.
const MAX_MUSIC_SECONDS = 60, MAX_SFX_SECONDS = 5;
let soundOn = false;
function seconds(s, max, what) {
  if (s > max) throw new Error(`${what} is ${s.toFixed(1)} seconds; the most is ${max}.`);
}
function sendSound(type, samples) {
  parent.postMessage({ type, samples }, '*', samples ? [samples.buffer] : []);
}
function mixNote(samples, at, len, n, wave, vol) {
  const start = Math.round(at * SOUND_RATE);
  const frames = Math.min(samples.length - start, Math.round(len * SOUND_RATE));
  if (frames <= 1 || !Number.isFinite(n) || !Number.isFinite(vol)) return;
  const pitch = 261.625565 * 2 ** (n / 12) / SOUND_RATE;
  if (!Number.isFinite(pitch)) return;
  for (let i = 0; i < frames; i++) {
    const phase = i * pitch % 1;
    let v;
    switch (wave) {
      case 'triangle': v = 1 - 4 * Math.abs(phase - 0.5); break;
      case 'sawtooth': v = phase * 2 - 1; break;
      case 'sine': v = Math.sin(phase * 2 * Math.PI); break;
      case 'noise': v = 2 * Math.random() - 1; break;
      default: v = phase < 0.5 ? 1 : -1;
    }
    // A short attack and a falling envelope keep the edges click-free.
    const tail = 1 - i / (frames - 1);
    samples[start + i] += v * vol * Math.min(1, i / 48) * tail * tail;
  }
}
function beep(n, len = 0.1, wave = 'square', vol = 0.05, at = 0) {
  if (!soundOn || !Number.isFinite(len) || len <= 0 || !Number.isFinite(at) || at < 0) return;
  seconds(at + len, MAX_SFX_SECONDS, 'beep');
  const samples = new Float32Array(Math.round((at + len) * SOUND_RATE));
  mixNote(samples, at, len, n, wave, vol);
  sendSound('sfx', samples);
}
function mixTrack(samples, notes, step, wave, volume) {
  notes.forEach((note, i) => {
    if (note === null) return;
    const n = Array.isArray(note) ? note[0] : note;
    const gate = Array.isArray(note) ? note[1] : 0.9;
    if (Number.isFinite(gate) && gate > 0) mixNote(samples, i * step, gate * step, n, wave, volume);
  });
}
function play(notes, step = 0.12, wave = 'square') {
  if (!soundOn || !Number.isFinite(step) || step <= 0) return;
  seconds(notes.length * step, MAX_SFX_SECONDS, 'play()');
  const samples = new Float32Array(Math.round(notes.length * step * SOUND_RATE));
  mixTrack(samples, notes, step, wave, 0.05);
  sendSound('sfx', samples);
}
function music(tracks = [], step = 0.12) {
  const steps = tracks.reduce((longest, track) => Math.max(longest, track.notes.length), 0);
  if (!steps) return sendSound('music', null);
  if (!Number.isFinite(step) || step <= 0) return;
  seconds(steps * step, MAX_MUSIC_SECONDS, 'The music loop');
  const samples = new Float32Array(Math.round(steps * step * SOUND_RATE));
  for (const { notes, wave = 'square', volume = 0.05 } of tracks) mixTrack(samples, notes, step, wave, volume);
  sendSound('music', samples);
}

let frame = 0;
const t = () => frame / 30;
const rnd = (n = 1) => Math.random() * n;
const flr = Math.floor;
const mid = (a, b, c) => Math.max(Math.min(a, b), Math.min(Math.max(a, b), c));
let Y = null;

let failed = false;
function fail(msg) {
  if (failed) return;
  failed = true;
  cls(1); print('CART ERROR', 4, 4, 8, 2);
  const words = String(msg).toUpperCase().split(/\s+/);
  let ln = '', y = 20;
  for (const w of words) {
    if ((ln + ' ' + w).length > 62) { print(ln, 4, y, 7); y += 7; ln = w; } else ln = ln ? ln + ' ' + w : w;
  }
  print(ln, 4, y, 7); blit();
  parent.postMessage({ type: 'error', message: String(msg) }, '*');
}
addEventListener('error', e => fail(e.message || 'script error'));
addEventListener('unhandledrejection', e => fail(e.reason && e.reason.message || 'promise rejected'));

function blit() {
  for (let i = 0; i < fb.length; i++) px[i] = RGBA[fb[i]];
  ctx.putImageData(img, 0, 0);
}

let last = 0, acc = 0;
function loop(now) {
  if (failed) return;
  acc += Math.min(100, now - (last || now)); last = now;
  try {
    while (acc >= 1000 / 30) {
      acc -= 1000 / 30;
      if (typeof _update === 'function') _update();
      taps.fill(false);
      frame++;
    }
    if (typeof _draw === 'function') _draw();
  } catch (e) { fail(e && e.message || e); return; }
  blit();
  requestAnimationFrame(loop);
}

function freeze(o) {
  if (o && typeof o === 'object') { Object.values(o).forEach(freeze); Object.freeze(o); }
  return o;
}

let started = false;
addEventListener('message', e => {
  if (e.source !== parent) return;
  const m = e.data;
  if (m && m.type === 'run' && !started && typeof m.code === 'string') {
    started = true;
    soundOn = m.sound === true;
    Y = freeze(m.year);
    // The cart runs from a blob: script, never an inline one, so no page needs 'unsafe-inline'
    // for it. A syntax error reports through the error event before load.
    const url = URL.createObjectURL(new Blob([m.code + '\n//# sourceURL=cart.js'], { type: 'text/javascript' }));
    const s = document.createElement('script');
    s.src = url;
    s.onerror = () => fail('The cart could not be loaded.');
    s.onload = () => {
      URL.revokeObjectURL(url);
      if (failed) return;
      try { if (typeof _init === 'function') _init(); } catch (err) { fail(err.message); return; }
      requestAnimationFrame(loop);
    };
    document.body.appendChild(s);
  } else if (m && m.type === 'snap') {
    // A screen out of view gets no animation frames, so draw once: the snapshot is the cart's
    // screen as it stands, not a buffer it never drew into.
    if (started && !failed && typeof _draw === 'function') {
      try { _draw(); } catch (err) { fail(err && err.message || err); }
    }
    parent.postMessage({ type: 'frame', fb: fb.slice() }, '*');
  } else if (m && m.type === 'sound') {
    soundOn = m.on === true;
  } else if (m && m.type === 'key' && Number.isInteger(m.button) && m.button >= 0 && m.button < 6 && typeof m.down === 'boolean') {
    // Keys pressed on the player page, and the player's autoplay.
    press(m.button, m.down);
  }
});
