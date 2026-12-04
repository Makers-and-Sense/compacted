// The Compacted player: trusted code around an untrusted cart. It runs the cart in a sandboxed
// screen frame, shows the credits, and saves and loads carts and years. Its settings come from
// <script type="application/json" id="player-config">; the cart sources from text/plain blocks
// #cart-default, and in srcdoc mode the console runtime from #cart-runtime.
// A page without #player-config mounts the player later: window.compactedPlayer.mount(config).
// mount returns the player's API for the page's own scripts (see the end of start). Each
// time a cart starts, the player fires 'compacted-cart' on document, and 'compacted-cart-error'
// (detail: the message) when one fails.
// window.compactedPlayer.label(screen, cart) draws a cart's label, as Save cart does, for a
// page to show carts as carts: screen is the 256×144 palette indices or an image of the screen.
'use strict';
(() => {
const $ = id => document.getElementById(id);
const block = id => ($(id) ? $(id).textContent : '');
const W = 256, H = 144;
const PAL = ['#000000', '#1d2b53', '#7e2553', '#008751', '#ab5236', '#5f574f', '#c2c3c7', '#fff1e8',
  '#ff004d', '#ffa300', '#ffec27', '#00e436', '#29adff', '#83769c', '#ff77a8', '#ffccaa'];
const MAKER = 'compacted.dev';
// A saved cart is a 320×420 label: a cartridge with the screen, the name, the author and
// "remix of" its parent on it.
const CW = 320, CH = 420;
function drawLabel(g, screen, cart) {
  g.fillStyle = '#0f1020'; g.fillRect(0, 0, CW, CH);
  g.fillStyle = '#3a3b5c';
  g.beginPath(); g.roundRect(8, 8, CW - 16, CH - 16, [10, 10, 10, 40]); g.fill();
  g.fillStyle = '#2a2b45';
  for (let i = 0; i < 7; i++) g.fillRect(40 + i * 36, 18, 20, 6);
  g.fillStyle = '#fff1e8'; g.fillRect(22, 40, CW - 44, 292);
  g.fillStyle = '#7e2553'; g.fillRect(22, 40, CW - 44, 26);
  g.fillStyle = '#ffec27'; g.font = 'bold 15px ui-monospace, Menlo, monospace'; g.textBaseline = 'middle';
  g.fillText('COMPACTED', 32, 54);
  if (screen instanceof Uint8Array) {
    const shot = g.createImageData(W, H);
    const rgb = PAL.map(h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16)));
    for (let i = 0; i < screen.length; i++) {
      const c = rgb[screen[i] & 15];
      shot.data.set([c[0], c[1], c[2], 255], i * 4);
    }
    g.putImageData(shot, 32, 76);
  } else {
    g.imageSmoothingEnabled = false;
    g.drawImage(screen, 32, 76, W, H);
  }
  g.fillStyle = '#1d2b53'; g.font = 'bold 16px ui-monospace, Menlo, monospace';
  g.fillText(cart.name.slice(0, 26), 32, 240);
  g.font = '13px ui-monospace, Menlo, monospace'; g.fillStyle = '#5f574f';
  g.fillText('by ' + cart.author.slice(0, 32), 32, 262);
  const parent = cart.forked_from[cart.forked_from.length - 1];
  if (parent) g.fillText(('remix of ' + parent.name).slice(0, 31), 32, 282);
  g.fillStyle = '#7e2553';
  g.fillText(MAKER, 32, 314);
  g.fillStyle = '#c2c3c7'; g.font = '12px ui-monospace, Menlo, monospace';
  g.fillText('drop me on a Compacted player', 46, 362);
}
const start = config => {
  const DEFAULT = { name: 'Compacted', author: MAKER, forked_from: [], code: block('cart-default') };

  function say(s) { $('msg').textContent = s; }

  // ---------------------------------------------------------------- checking what comes in

  const n = v => typeof v === 'number' && Number.isFinite(v) && v >= 0;
  const s = v => typeof v === 'string';
  const b = v => typeof v === 'boolean';
  const opt = f => v => v === null || f(v);
  const arr = (f, len) => v => Array.isArray(v) && (len === undefined || v.length === len) && v.every(f);
  const tup = (...fs) => v => Array.isArray(v) && v.length === fs.length && fs.every((f, i) => f(v[i]));
  const obj = shape => v => !!v && typeof v === 'object' && !Array.isArray(v) && Object.entries(shape).every(([k, f]) => f(v[k]));
  const days = v => arr(n)(v) && (v.length === 365 || v.length === 366);
  const day = v => s(v) && /^\d{4}-\d\d-\d\d$/.test(v);
  // compacted.year/1, the only data a cart sees. Extra fields are allowed: the schema grows.
  const isYear = obj({
    schema: v => v === 'compacted.year/1', year: v => Number.isInteger(v) && v > 1970 && v < 3000,
    login: opt(s), made: day,
    tokens: obj({ total: n, input: n, cache_read: n, cache_write: n, output: n, by_month: arr(n, 12), by_day: days, billion_days: n }),
    sessions: n, projects: n, prompt_days: n, prompts: n, hour_of_week: arr(n, 168), placed_by_commit: n,
    lines: obj({ added: n, removed: n, files: n, formats: arr(tup(s, n)) }),
    commits: n, pushes: n, crew: arr(tup(s, n)), models: arr(tup(s, n)),
    skills: arr(obj({ name: s, sessions: n, new: b, first: s, pace: n })),
    multi_agent: n, child_sessions: n, median_tokens: tup(n, n), mechanisms: arr(tup(s, n)),
    subagents: obj({ share_by_month: arr(n, 12), delegations_by_month: arr(n, 12), adopted: opt(day) }),
    parallel: obj({ prompts: n, during: n, days: n, sessions: n, peak: opt(tup(n, day)) }),
    records: obj({ longest_streak: n, streak_end: opt(day), most_sessions_day: opt(tup(n, day)), biggest_session: n, biggest_day: opt(tup(n, day)) }),
    receipts: obj({ commit: opt(n), by_saved_id: n, github_day: opt(n), self_reported: n }),
    coverage: arr(tup(s, s)), claude_pruned: b, claude_keep_days: opt(n),
    github: opt(obj({ logins: arr(s), by_day: days, total: n, public_totals: opt(tup(n, n, n)) })),
  });
  const short = (v, max) => s(v) && v.length <= max;
  function checkCart(m) {
    if (!m || !short(m.name, 60) || !short(m.author, 60) || !short(m.code, 200000) || !Array.isArray(m.forked_from) ||
        m.forked_from.length > 20 || !m.forked_from.every(x => x && short(x.name, 60) && short(x.author, 60))) {
      throw new Error('That cart is damaged.');
    }
    return { name: m.name, author: m.author, forked_from: m.forked_from.map(x => ({ name: x.name, author: x.author })), code: m.code };
  }

  let year = config.year;
  let cart = DEFAULT;
  let broken = '';
  if (!isYear(year)) broken = 'This page’s year is damaged. Make the page again with the latest compacted.';
  if (config.cart) {
    try { cart = checkCart(config.cart); } catch (e) { broken = e.message; }
  }

  // ---------------------------------------------------------------- the frame around the screen

  const frame = config.frame || {};
  if (s(frame.title) && frame.title) { document.title = frame.title + ' · Compacted'; $('frame-title').textContent = frame.title; }
  if (s(frame.intro) && frame.intro) { $('frame-intro').textContent = frame.intro; $('frame-intro').hidden = false; }
  if (s(frame.trust) && frame.trust) { $('frame-trust').textContent = frame.trust; $('frame-trust').hidden = false; }

  // ---------------------------------------------------------------- the screen

  // The screen is always an about:srcdoc frame, so it can never be navigated anywhere: the page
  // around it allows no frames (frame-src 'none'), and the srcdoc document inherits that
  // policy. Its own policy adds no network and no images from anywhere. The runtime is inline
  // in the local file; on compacted.dev it is the site's /static/runtime.js. Carts run from
  // blob: scripts, so neither needs inline scripts beyond the local runtime.
  const END = '</' + 'script>';
  const runtime = config.screen && s(config.screen.runtime) ? new URL(config.screen.runtime, location.href).href : '';
  const SCREEN_CSP = "default-src 'none'; script-src " + (runtime || "'unsafe-inline'") +
    " blob:; img-src data: blob:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'";
  function srcdoc() {
    return `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${SCREEN_CSP}">` +
      `<canvas width="${W}" height="${H}"></canvas>` +
      (runtime ? `<script src="${runtime}">${END}` : `<script>${block('cart-runtime')}${END}`);
  }

  function stop(why) {
    halt();
    resetSound();
    const d = document.createElement('div');
    d.className = 'stopped';
    d.textContent = why;
    $('screen-box').replaceChildren(d);
    say(why);
  }

  function run() {
    if (broken) return stop(broken);
    resetSound();
    const f = document.createElement('iframe');
    f.id = 'screen';
    f.title = 'Cart screen: ' + cart.name;
    f.setAttribute('sandbox', 'allow-scripts');
    f.setAttribute('allow', "camera 'none'; microphone 'none'; geolocation 'none'; usb 'none'; serial 'none'; bluetooth 'none'; payment 'none'; clipboard-read 'none'; clipboard-write 'none'; display-capture 'none'; fullscreen 'none'");
    f.setAttribute('referrerpolicy', 'no-referrer');
    let loads = 0;
    f.addEventListener('load', () => {
      loads++;
      if (loads === 1) {
        f.contentWindow.postMessage({ type: 'run', code: cart.code, year, sound }, '*');
        f.focus();
      } else {
        // Belt and braces: frame-src 'none' already refuses the navigation, so no request
        // leaves; any second load means the cart's document went away, so nothing it shows
        // can be trusted.
        stop('This cart tried to leave the console, so it was stopped.');
      }
    });
    f.srcdoc = srcdoc();
    $('screen-box').replaceChildren(f);
    showLabel();
    say('');
    document.dispatchEvent(new CustomEvent('compacted-cart'));
  }

  function screenWindow() { const f = $('screen'); return f && f.contentWindow; }

  let snapWaiter = null;
  addEventListener('message', e => {
    if (!e.source || e.source !== screenWindow()) return;
    const m = e.data;
    if (!m || typeof m !== 'object') return;
    if (m.type === 'frame' && m.fb instanceof Uint8Array && m.fb.length === W * H && snapWaiter) {
      snapWaiter(m.fb.map(v => v & 15)); snapWaiter = null;
    } else if (m.type === 'error' && s(m.message)) {
      halt();
      resetSound();
      say('Cart error: ' + m.message.slice(0, 300));
      document.dispatchEvent(new CustomEvent('compacted-cart-error', { detail: m.message.slice(0, 300) }));
    } else if (m.type === 'input') {
      halt();
    } else if (m.type === 'music' && (m.samples === null || isSamples(m.samples, MAX_MUSIC))) {
      stopMusic();
      musicSamples = m.samples;
      startMusic();
    } else if (m.type === 'sfx' && sound && isSamples(m.samples, MAX_SFX) && sfxAllowed()) {
      playSamples(m.samples, false);
    }
  });
  function snap() {
    return new Promise((res, rej) => {
      const w = screenWindow();
      if (!w) return rej(new Error('No cart is running.'));
      snapWaiter = res;
      w.postMessage({ type: 'snap' }, '*');
      setTimeout(() => { if (snapWaiter === res) { snapWaiter = null; rej(new Error('The cart did not answer.')); } }, 1000);
    });
  }
  // A button press for the cart, from this page's keyboard or from autoplay.
  function press(button, down) {
    const w = screenWindow();
    if (w) w.postMessage({ type: 'key', button, down }, '*');
  }

  // ---------------------------------------------------------------- sound

  const SOUND_RATE = 22050; // the sample rate of the cart console
  // Carts are untrusted: a loop is at most a minute, an effect at most five seconds, and at most
  // eight effects start in any second. Anything else is dropped before it reaches audio.
  const MAX_MUSIC = SOUND_RATE * 60, MAX_SFX = SOUND_RATE * 5, SFX_PER_SECOND = 8;
  const isSamples = (samples, max) => samples instanceof Float32Array && samples.length > 0 && samples.length <= max;
  let sfxTimes = [];
  function sfxAllowed() {
    const now = performance.now();
    sfxTimes = sfxTimes.filter(t => now - t < 1000);
    if (sfxTimes.length >= SFX_PER_SECOND) return false;
    sfxTimes.push(now);
    return true;
  }
  const soundButton = $('sound');
  let sound = false, audio = null, speaker = null, musicSamples = null, musicSource = null;

  function playSamples(samples, repeat) {
    let buffer;
    try {
      buffer = audio.createBuffer(1, samples.length, SOUND_RATE);
    } catch {
      say('This browser could not play the cart’s sound.');
      return null;
    }
    buffer.copyToChannel(samples, 0);
    if (!speaker) {
      speaker = audio.createGain();
      speaker.gain.value = sound ? 1 : 0;
      speaker.connect(audio.destination);
    }
    const source = audio.createBufferSource();
    source.buffer = buffer;
    source.loop = repeat;
    source.connect(speaker);
    source.start();
    return source;
  }

  function startMusic() {
    if (sound && musicSamples) {
      musicSource = playSamples(musicSamples, true);
      musicSamples = null;
    }
  }

  function stopMusic() {
    if (musicSource) { musicSource.stop(); musicSource = null; }
  }

  function resetSound() {
    stopMusic();
    musicSamples = null;
    if (speaker) { speaker.disconnect(); speaker = null; }
  }

  async function toggleSound() {
    const next = !sound;
    if (next) {
      try {
        audio ||= new AudioContext();
        await audio.resume();
      } catch {
        say('This browser could not turn on sound.');
        return;
      }
    }
    sound = next;
    soundButton.setAttribute('aria-pressed', String(sound));
    if (speaker) {
      speaker.gain.setTargetAtTime(sound ? 1 : 0, audio.currentTime, 0.005);
    }
    screenWindow()?.postMessage({ type: 'sound', on: sound }, '*');
    startMusic();
  }

  // ---------------------------------------------------------------- play my year

  let auto = null;
  function halt() {
    if (!auto) return;
    clearInterval(auto);
    auto = null;
    $('play').setAttribute('aria-pressed', 'false');
    $('play').textContent = '▶ Play my year';
  }
  function playYear() {
    if (auto) return halt();
    run();
    if (broken) return;
    $('play').setAttribute('aria-pressed', 'true');
    $('play').textContent = '■ Stop';
    auto = setInterval(() => { press(1, true); setTimeout(() => press(1, false), 80); }, 6000);
  }

  // Keys pressed on this page go to the cart too, unless they are typing or pressing a button.
  const KEYS = { ArrowLeft: 0, ArrowRight: 1, ArrowUp: 2, ArrowDown: 3, z: 4, c: 4, x: 5, v: 5 };
  const typing = el => !!(el && el.closest && el.closest('input, textarea, select, [contenteditable]'));
  for (const [type, down] of [['keydown', true], ['keyup', false]]) {
    addEventListener(type, e => {
      if (e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      const button = KEYS[e.key.length === 1 ? e.key.toLowerCase() : e.key];
      if (button === undefined) return;
      if (down) halt();
      press(button, down);
      e.preventDefault();
    });
  }
  addEventListener('pointerdown', e => {
    if (!$('play').contains(e.target) && !soundButton?.contains(e.target)) halt();
  });

  // ---------------------------------------------------------------- credits

  function showLabel() {
    $('cart-name').textContent = cart.name;
    $('cart-author').textContent = cart.author;
    $('cart-lineage').textContent = cart.forked_from.length
      ? 'remixed from ' + cart.forked_from.slice().reverse().map(c => `${c.name} by ${c.author}`).join(' ← ')
      : '';
    $('default').hidden = cart === DEFAULT;
  }

  function remixOf(base, name, author, code) {
    if (code === base.code) return base;
    const chain = base.forked_from.concat([{ name: base.name, author: base.author }]).slice(-20);
    return { name: name || base.name + ' remix', author: author || 'you', forked_from: chain, code };
  }

  // ---------------------------------------------------------------- the real numbers

  // A plain view of the year for screen readers, copying and checking: what Y holds.
  const el = (tag, ...kids) => { const e = document.createElement(tag); e.append(...kids); return e; };
  const fmt = v => (typeof v === 'number' ? v.toLocaleString('en-US', { maximumFractionDigits: 2 }) : v === null || v === undefined || v === '' ? '—' : String(v));
  const share = v => `${Math.round(v * 100)}%`;
  const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
  const WEEK = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
  function dl(pairs) {
    const d = el('dl');
    for (const [k, v] of pairs) d.append(el('dt', k), el('dd', fmt(v)));
    return d;
  }
  function table(caption, head, rows) {
    const t = el('table', el('caption', caption));
    t.append(el('thead', el('tr', ...head.map(h => { const th = el('th', h); th.scope = 'col'; return th; }))));
    const body = el('tbody');
    for (const r of rows) {
      body.append(el('tr', ...r.map(v => { const td = el('td', fmt(v)); if (typeof v === 'number') td.className = 'n'; return td; })));
    }
    t.append(body);
    return el('div', t);
  }
  function part(title, ...kids) { return [el('h2', title), ...kids]; }
  const pair = (v, f = x => x) => (v ? `${fmt(v[0])} on ${f(v[1])}` : null);

  function numbers(y) {
    const out = [];
    const t = y.tokens;
    const jan1 = Date.UTC(y.year, 0, 1);
    const dayName = i => new Date(jan1 + i * 864e5).toISOString().slice(0, 10);
    out.push(...part('Your year with coding agents', dl([
      ['Year', String(y.year)], ['Counted on', y.made], ['Whose', y.login ? '@' + y.login : null],
      ['Tokens', t.total], ['Fresh input', t.input], ['Cache reads', t.cache_read], ['Cache writes', t.cache_write],
      ['Output', t.output], ['Sessions', y.sessions], ['Project folders', y.projects], ['Days with agents', y.prompt_days],
      ['Prompts', y.prompts], ['Billion-token days', t.billion_days],
    ])));
    const gm = new Array(12).fill(0);
    if (y.github) y.github.by_day.forEach((v, i) => { gm[new Date(jan1 + i * 864e5).getUTCMonth()] += v; });
    out.push(...part('Month by month', table('Tokens, subagent share and GitHub contributions by month',
      ['Month', 'Tokens', 'Sessions with subagents', 'Tasks handed off'].concat(y.github ? ['GitHub contributions'] : []),
      MONTHS.map((m, i) => [m, t.by_month[i], share(y.subagents.share_by_month[i]), y.subagents.delegations_by_month[i]].concat(y.github ? [gm[i]] : [])))));
    const active = t.by_day.map((v, i) => [dayName(i), v]).filter(([, v]) => v > 0);
    const details = el('details', el('summary', `Day by day: ${active.length} days with logged tokens`),
      table('Tokens by UTC day', ['Day', 'Tokens'], active));
    out.push(...part('Day by day', details));
    const r = y.records;
    out.push(...part('Personal records', dl([
      ['Biggest day', pair(r.biggest_day)], ['Longest run', r.longest_streak ? `${fmt(r.longest_streak)} days, through ${r.streak_end}` : null],
      ['Most sessions in a day', pair(r.most_sessions_day)], ['Biggest single session', r.biggest_session || null],
    ])));
    out.push(...part('What got written', dl([
      ['Lines added', y.lines.added], ['Lines removed', y.lines.removed], ['Files', y.lines.files],
      ['Commit commands', y.commits], ['Push commands', y.pushes],
    ]), table('Lines added by format', ['Format', 'Lines added'], y.lines.formats)));
    out.push(...part('Your agents got agents', dl([
      ['Sessions that handed work to agents', y.multi_agent], ['Child sessions', y.child_sessions],
      ['First used', y.subagents.adopted], ['Median tokens, multi-agent session', y.median_tokens[0]],
      ['Median tokens, other sessions', y.median_tokens[1]],
    ]), table('How you did it', ['Mechanism', 'Sessions'], y.mechanisms)));
    const p = y.parallel;
    out.push(...part('Running in parallel', dl([
      ['Prompts', p.prompts], ['Sent while juggling sessions', p.during], ['Share', share(p.prompts ? p.during / p.prompts : 0)],
      ['Days with parallel sessions', p.days], ['Sessions involved', p.sessions], ['Most at once, within 30 minutes', pair(p.peak)],
    ])));
    out.push(...part('Your skill set', table('Skills, most sessions first; names the page does not show are not kept',
      ['Skill', 'Sessions', 'New this year', 'First used', 'Per month'],
      y.skills.map(k => [k.name || '(name not kept)', k.sessions, k.new ? 'yes' : 'no', k.first, Math.round(k.pace * 10) / 10]))));
    const hours = new Array(24).fill(0), week = new Array(7).fill(0);
    y.hour_of_week.forEach((v, i) => { hours[i % 24] += v; week[Math.floor(i / 24)] += v; });
    out.push(...part('When you work',
      el('p', `Local time. ${share(y.placed_by_commit)} of prompts are placed by the time zone of a commit you made within 12 hours, the rest by this computer’s time zone.`),
      table('Prompts by day of the week', ['Day', 'Prompts'], WEEK.map((d, i) => [d, week[i]])),
      table('Prompts by hour', ['Hour', 'Prompts'], hours.map((v, h) => [`${String(h).padStart(2, '0')}:00`, v]))));
    if (y.github) {
      const g = y.github;
      out.push(...part('Shipping alongside · GitHub', dl([
        ['Accounts', g.logins.map(l => '@' + l).join(', ')], ['Contributions', g.total],
        ['Public commits, pull requests, repositories', g.public_totals ? g.public_totals.map(fmt).join(', ') : null],
      ])));
    }
    out.push(...part('Your crew', table('Coding agents', ['Agent', 'Sessions'], y.crew)));
    if (y.models.length) out.push(...part('The models doing the lifting', table('Top models', ['Model', 'Tokens'], y.models)));
    const rc = y.receipts;
    out.push(...part('Receipts', dl([
      ['Matched to your commits', rc.commit === null ? 'local Git not checked' : rc.commit],
      ['Through commit IDs saved in session history', rc.by_saved_id],
      ['On days with GitHub activity', rc.github_day === null ? 'GitHub days not checked' : rc.github_day],
      ['Self-reported', rc.self_reported],
    ]), el('p', 'Each session counts once, at the strongest level. Every number here is self-reported: it comes from logs on the author’s computer. Commit matches are consistent with local Git history, not independently verified; GitHub days are coarse.')));
    out.push(...part('Coverage', table('How far back each agent’s history on this machine reaches', ['Agent', 'First day'], y.coverage)));
    if (y.claude_pruned) {
      out.push(el('p', `* Claude Code deletes session transcripts older than ${y.claude_keep_days ?? 30} days${y.claude_keep_days === null ? ' by default' : ''}, so these numbers may leave out some Claude Code work. To keep it, set "cleanupPeriodDays": 3650 in ~/.claude/settings.json.`));
    }
    return out;
  }
  function showNumbers() {
    $('numbers-view').replaceChildren(...(isYear(year) ? numbers(year) : [el('p', 'This year is damaged.')]));
  }
  $('numbers').onclick = () => {
    const open = $('numbers-view').hidden;
    if (open) showNumbers();
    $('numbers-view').hidden = !open;
    $('numbers').setAttribute('aria-expanded', String(open));
  };

  // ---------------------------------------------------------------- cart PNG
  // The cart is an image: a label with the screen on it, and the cart's code, name and credits
  // hidden in the low two bits of each pixel's red, green and blue.
  const MAGIC = 'CMPCT1';

  async function deflate(bytes) {
    return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(new CompressionStream('deflate-raw'))).arrayBuffer());
  }
  async function inflate(bytes) {
    return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('deflate-raw'))).arrayBuffer());
  }

  async function encodeCart(fb) {
    const c = document.createElement('canvas');
    c.width = CW; c.height = CH;
    const g = c.getContext('2d', { willReadFrequently: true });
    drawLabel(g, fb, cart);
    const meta = { name: cart.name, author: cart.author, forked_from: cart.forked_from, code: cart.code };
    const body = await deflate(new TextEncoder().encode(JSON.stringify(meta)));
    const bytes = new Uint8Array(MAGIC.length + 4 + body.length);
    bytes.set(new TextEncoder().encode(MAGIC), 0);
    new DataView(bytes.buffer).setUint32(MAGIC.length, body.length);
    bytes.set(body, MAGIC.length + 4);
    const im = g.getImageData(0, 0, CW, CH), d = im.data;
    if (bytes.length * 4 > CW * CH * 3) throw new Error('This cart is too big for its label.');
    let ch = 0;
    for (let i = 0; i < bytes.length; i++) {
      for (let sh = 6; sh >= 0; sh -= 2) {
        if (ch % 4 === 3) ch++;
        d[ch] = (d[ch] & 0xfc) | ((bytes[i] >> sh) & 3);
        ch++;
      }
    }
    for (let i = 3; i < d.length; i += 4) d[i] = 255;
    g.putImageData(im, 0, 0);
    return new Promise(r => c.toBlob(r, 'image/png'));
  }

  async function decodeCart(file) {
    const bmp = await createImageBitmap(file, { colorSpaceConversion: 'none', premultiplyAlpha: 'none' });
    if (bmp.width !== CW || bmp.height !== CH) throw new Error('That image is not a Compacted cart.');
    const c = document.createElement('canvas');
    c.width = CW; c.height = CH;
    const g = c.getContext('2d', { willReadFrequently: true });
    g.drawImage(bmp, 0, 0);
    const d = g.getImageData(0, 0, CW, CH).data;
    let ch = 0;
    const byte = () => {
      let v = 0;
      for (let k = 0; k < 4; k++) { if (ch % 4 === 3) ch++; v = (v << 2) | (d[ch++] & 3); }
      return v;
    };
    const head = new Uint8Array(MAGIC.length + 4);
    for (let i = 0; i < head.length; i++) head[i] = byte();
    if (new TextDecoder().decode(head.subarray(0, MAGIC.length)) !== MAGIC) throw new Error('That image is not a Compacted cart.');
    const len = new DataView(head.buffer).getUint32(MAGIC.length);
    if (len > (CW * CH * 3) / 4) throw new Error('That cart is damaged.');
    const body = new Uint8Array(len);
    for (let i = 0; i < len; i++) body[i] = byte();
    return checkCart(JSON.parse(new TextDecoder().decode(await inflate(body))));
  }

  // ---------------------------------------------------------------- your year
  // A player file (its player-config), or a compacted.year/1 JSON file.
  function yearFrom(text) {
    let y;
    if (/^\s*</.test(text)) {
      const doc = new DOMParser().parseFromString(text, 'text/html');
      const cfg = doc.getElementById('player-config');
      if (!cfg) {
        if (doc.getElementById('compacted-data')) {
          throw new Error('That page was made by an older version of compacted. Make the page again with the latest compacted, then load it here.');
        }
        throw new Error('That is not a Compacted page or year.');
      }
      y = JSON.parse(cfg.textContent).year;
    } else {
      y = JSON.parse(text);
    }
    if (!isYear(y)) throw new Error('That is not a Compacted year (compacted.year/1).');
    return y;
  }

  // ---------------------------------------------------------------- controls

  function openEditor() {
    $('editor').hidden = false;
    $('code').value = cart.code;
    $('ed-name').value = '';
    $('ed-author').value = '';
    $('ed-name').placeholder = cart.name + ' remix';
    $('code').focus();
  }
  function runEdited() {
    halt();
    cart = remixOf(cart, $('ed-name').value.trim(), $('ed-author').value.trim(), $('code').value);
    run();
  }
  function play(next) { halt(); cart = next; run(); }
  async function loadCart(file) {
    try {
      play(await decodeCart(file));
      say(`Loaded cart “${cart.name}”.`);
      if (!$('editor').hidden) openEditor();
    } catch (e) { say(e.message); }
  }
  async function loadYear(file) {
    try {
      year = yearFrom(await file.text());
      broken = '';
      halt(); run();
      if (!$('numbers-view').hidden) showNumbers();
      say(`Loaded ${year.login ? '@' + year.login + '’s' : 'a'} ${year.year}.`);
    } catch (e) { say(e instanceof SyntaxError ? 'That file is not a Compacted page or year.' : e.message); }
  }

  $('play').onclick = playYear;
  // A page served by an older instance during deploy has no Sound button yet.
  if (soundButton) soundButton.onclick = toggleSound;
  $('restart').onclick = () => { halt(); run(); };
  // Full screen: the console alone, the screen as large as fits. Escape leaves it. Hidden where
  // the browser cannot (iPhone Safari), and on pages served by an older player without the button.
  const full = $('full');
  if (full && document.fullscreenEnabled) {
    const bezel = document.querySelector('.bezel');
    full.hidden = false;
    full.onclick = () => (document.fullscreenElement ? document.exitFullscreen() : bezel.requestFullscreen()).catch(() => {});
    document.addEventListener('fullscreenchange', () => {
      full.textContent = document.fullscreenElement ? '⛶ Exit full screen' : '⛶ Full screen';
      $('screen')?.focus();
    });
  }
  $('edit').onclick = openEditor;
  $('run').onclick = runEdited;
  $('code').addEventListener('keydown', e => {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); runEdited(); }
    if (e.key === 'Tab' && !e.shiftKey) { e.preventDefault(); document.execCommand('insertText', false, '  '); }
  });
  $('default').onclick = () => play(DEFAULT);
  $('save').onclick = async () => {
    try {
      const blob = await encodeCart(await snap());
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = (cart.name.replace(/[^a-z0-9]+/gi, '-').replace(/^-|-$/g, '').toLowerCase() || 'cart') + '.cart.png';
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 5000);
      say('Saved. The image is the cart: share it anywhere, drop it on a player to play or remix it.');
    } catch (e) { say(e.message); }
  };
  $('load-cart').onchange = e => { if (e.target.files[0]) loadCart(e.target.files[0]); e.target.value = ''; };
  $('load-year').onchange = e => { if (e.target.files[0]) loadYear(e.target.files[0]); e.target.value = ''; };
  addEventListener('dragover', e => { e.preventDefault(); document.body.classList.add('drop'); });
  addEventListener('dragleave', e => { if (!e.relatedTarget) document.body.classList.remove('drop'); });
  addEventListener('drop', e => {
    e.preventDefault(); document.body.classList.remove('drop');
    const f = e.dataTransfer.files[0];
    if (!f) return;
    if (f.type === 'image/png') loadCart(f); else loadYear(f);
  });

  run();
  // For the page's own scripts. Carts go in and out as plain copies, checked on the way in.
  const copy = c => ({ name: c.name, author: c.author, forked_from: c.forked_from.map(x => ({ name: x.name, author: x.author })), code: c.code });
  return {
    snap,
    cart: () => copy(cart),
    isDefault: () => cart === DEFAULT,
    play: m => play(checkCart(m)),
    // The cart in a .cart.png, checked, without playing it; rejects with a reason.
    read: file => decodeCart(file).then(copy),
    playDefault: () => play(DEFAULT),
  };
};
let api = null;
window.compactedPlayer = {
  mount: config => api || (api = start(config)),
  label(screen, cart) {
    const c = document.createElement('canvas');
    c.width = CW; c.height = CH;
    drawLabel(c.getContext('2d'), screen, { name: String(cart.name), author: String(cart.author), forked_from: Array.isArray(cart.forked_from) ? cart.forked_from : [] });
    return c;
  },
};
if ($('player-config')) window.compactedPlayer.mount(JSON.parse(block('player-config')));
})();
