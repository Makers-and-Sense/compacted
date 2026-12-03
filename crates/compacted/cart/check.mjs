// Edge-case harness for the default cart. No dependencies: node crates/compacted/cart/check.mjs
// With a file, it checks that cart instead (a .cart.js, or a .cart.png from compacted cart pack
// or Save cart is not readable here: unpack it first): node crates/compacted/cart/check.mjs my.cart.js
// Runs runtime.js and default.cart.js in a fake screen on many synthetic years, one real
// CartYear from Rust (fixtures/year.json) and compacted.dev's sample year, visits every scene for 200 frames, and fails on any
// exception, a blank scene, or text such as NaN, undefined or [object Object].
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const here = dirname(fileURLToPath(import.meta.url));
const read = f => readFileSync(join(here, f), 'utf8');
const RUNTIME = read('runtime.js');
const OWN = process.argv[2];
const CART = OWN ? readFileSync(OWN, 'utf8') : read('default.cart.js');
const NIGHT_SHIFT = read('night-shift.music.js');
const FIXTURE = JSON.parse(read('fixtures/year.json'));
const SAMPLE = JSON.parse(read('sample-year.json'));
const HIDDEN = JSON.parse(read('fixtures/hidden-year.json'));
const W = 256, H = 144, FRAMES = 200;

// ---------------------------------------------------------------- a screen without a browser

function boot(year) {
  const on = {}, posted = [], problems = [];
  let raf = null, image = null;
  const ctx = {
    createImageData: (w, h) => ({ width: w, height: h, data: new Uint8ClampedArray(w * h * 4) }),
    putImageData: img => { image = img; },
  };
  const node = () => ({ getContext: () => ctx, appendChild() {}, append() {}, style: {} });
  // Carts arrive as blob: scripts; the fake keeps each blob's text and runs it when attached.
  const blobs = new Map();
  const sandbox = {
    console,
    parent: { postMessage: m => posted.push(m) },
    innerWidth: W * 3,
    addEventListener: (type, fn) => (on[type] ||= []).push(fn),
    requestAnimationFrame: fn => { raf = fn; },
    Blob: class { constructor(parts) { this.text = parts.join(''); } },
    URL: {
      createObjectURL: b => { const id = 'blob:check/' + blobs.size; blobs.set(id, b.text); return id; },
      revokeObjectURL: id => blobs.delete(id),
    },
    document: {
      querySelector: () => node(),
      createElement: () => ({}),
      documentElement: { style: {} },
      body: {
        style: {},
        appendChild: s => { vm.runInContext(blobs.get(s.src), context, { filename: OWN || 'default.cart.js' }); s.onload(); },
      },
    },
    __said: (s, x, y, scale = 1) => {
      const t = String(s).toUpperCase();
      if (/\bNAN\b|UNDEFINED|INFINITY|\bNULL\b|\[OBJECT/.test(t)) problems.push('printed ' + JSON.stringify(t));
      const w = [...t].length * 4 * scale - scale;
      if (sandbox.__settled && (x < 0 || x + w > W || y < 0 || y + 5 * scale > H)) problems.push(`off screen at ${Math.round(x)},${Math.round(y)}: ${JSON.stringify(t)}`);
    },
  };
  const context = vm.createContext(sandbox);
  vm.runInContext(RUNTIME, context, { filename: 'runtime.js' });
  // Watch every string the cart prints.
  vm.runInContext('{ const draw = print; print = (s, x, y, c, sc) => { __said(s, x, y, sc); return draw(s, x, y, c, sc); }; }', context);
  const fire = (type, e) => (on[type] || []).forEach(fn => fn(e));
  fire('message', { source: sandbox.parent, data: { type: 'run', code: CART, year } });
  let now = 1000;
  const step = () => { const fn = raf; raf = null; if (fn) fn((now += 1000 / 30 + 0.01)); };
  const key = k => {
    fire('keydown', { key: k, preventDefault() {} });
    step();
    fire('keyup', { key: k, preventDefault() {} });
  };
  const errors = () => posted.filter(m => m.type === 'error').map(m => m.message);
  const get = expr => vm.runInContext(expr, context);
  // Pixels drawn between the chrome rows, in anything but the background colour.
  const ink = () => {
    if (!image) return 0;
    const px = new Uint32Array(image.data.buffer);
    const bg = px[20 * W + 128 - 120];
    let n = 0;
    for (let y = 10; y < 134; y++) for (let x = 0; x < W; x++) if (px[y * W + x] !== bg) n++;
    return n;
  };
  return { step, key, errors, get, ink, problems, fire, sandbox, posted };
}

// ---------------------------------------------------------------- years

const isLeap = y => new Date(Date.UTC(y, 1, 29)).getUTCMonth() === 1;
const dayOf = (y, s) => Math.round((Date.UTC(+s.slice(0, 4), +s.slice(5, 7) - 1, +s.slice(8, 10)) - Date.UTC(y, 0, 1)) / 864e5);
const dayName = (y, i) => new Date(Date.UTC(y, 0, 1 + i)).toISOString().slice(0, 10);
function rng(seed) { return () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648); }

// A plausible, entirely invented heavy year.
function heavy(yr = 2026, made = `${yr}-12-01`) {
  const r = rng(yr);
  const N = isLeap(yr) ? 366 : 365, last = Math.min(N - 1, dayOf(yr, made));
  const by_day = Array.from({ length: N }, (_, i) => (i <= last && r() < 0.85 ? Math.round((40e6 + r() * 900e6) * (1 + i / 200) * (r() < 0.03 ? 4 : 1)) : 0));
  const by_month = new Array(12).fill(0);
  by_day.forEach((v, i) => { by_month[new Date(Date.UTC(yr, 0, 1 + i)).getUTCMonth()] += v; });
  const gh = Array.from({ length: N }, (_, i) => (i <= last && r() < 0.7 ? Math.round(r() * 25) : 0));
  const total = by_day.reduce((a, b) => a + b, 0);
  const hour_of_week = Array.from({ length: 168 }, (_, i) => Math.round(((i % 24) >= 9 ? 200 : 40) * (i >= 120 ? 0.6 : 1) * (0.5 + r())));
  const prompts = hour_of_week.reduce((a, b) => a + b, 0);
  const active = by_day.filter(v => v > 0).length;
  const peakDay = by_day.indexOf(Math.max(...by_day));
  return {
    schema: 'compacted.year/1', year: yr, login: 'octocat', made,
    tokens: { total, input: Math.round(total * 0.05), cache_read: Math.round(total * 0.9), cache_write: Math.round(total * 0.03),
      output: total - Math.round(total * 0.05) - Math.round(total * 0.9) - Math.round(total * 0.03), by_month, by_day,
      billion_days: by_day.filter(v => v >= 1e9).length },
    sessions: 912, projects: 64, prompt_days: active, prompts, hour_of_week, placed_by_commit: 0.42,
    lines: { added: 812345, removed: 120456, files: 6120, formats: [['TypeScript', 402000], ['Rust', 201000], ['Markdown', 120000], ['Python', 60000], ['CSS', 29000]] },
    commits: 2210, pushes: 1408,
    crew: [['Claude Code', 540], ['Codex', 210], ['Pi', 96], ['OpenCode', 40], ['Amp', 18], ['Cursor', 8], ['Gemini CLI', 3]],
    models: [['claude-opus-5', 4.1e9], ['openai/gpt-5.5-codex', 3.2e9], ['claude-sonnet-5', 2.0e9], ['gemini-3-pro', 0.9e9]],
    skills: [['code-review', 88, false, '2025-02-01'], ['debugging', 61, true, `${yr}-01-20`], ['plan', 55, true, `${yr}-03-03`],
      ['tdd', 40, false, '2024-10-10'], ['refactor', 31, true, `${yr}-05-05`], ['docs', 22, true, `${yr}-08-01`],
      ['release', 17, true, `${yr}-10-30`], ['benchmark', 9, false, '2025-06-01'], ['', 2, true, `${yr}-04-01`], ['', 1, false, '2023-01-01']]
      .map(([name, sessions, fresh, first]) => ({ name, sessions, new: fresh, first, pace: sessions / 6 })),
    multi_agent: 201, child_sessions: 744, median_tokens: [9_400_000, 1_200_000],
    mechanisms: [['Claude Code agents', 120], ['Codex agents', 81], ['Pi subagents', 12]],
    subagents: { share_by_month: by_month.map((_, i) => Math.min(1, i * 0.06)), delegations_by_month: by_month.map((_, i) => i * 20),
      adopted: `${yr}-01-14` },
    parallel: { prompts, during: Math.round(prompts * 0.38), days: 180, sessions: 600, peak: [7, dayName(yr, peakDay)] },
    records: { longest_streak: 45, streak_end: `${yr}-10-12`, most_sessions_day: [31, `${yr}-06-02`], biggest_session: 1.9e9,
      biggest_day: [by_day[peakDay], dayName(yr, peakDay)] },
    receipts: { commit: 500, by_saved_id: 40, github_day: 300, self_reported: 112 },
    coverage: [['Claude Code', `${yr}-02-10`], ['Codex', '2024-01-01'], ['Pi', `${yr}-06-01`], ['OpenCode', '2025-11-30'],
      ['Amp', `${yr}-09-09`], ['Cursor', '2023-03-03'], ['Gemini CLI', `${yr}-11-28`]],
    claude_pruned: true, claude_keep_days: null,
    github: { logins: ['octocat', 'octo-work'], by_day: gh, total: gh.reduce((a, b) => a + b, 0), public_totals: [900, 120, 14] },
    left_out: [],
  };
}

const zeros = n => new Array(n).fill(0);
function blankOut(y) {
  const N = y.tokens.by_day.length;
  Object.assign(y.tokens, { total: 0, input: 0, cache_read: 0, cache_write: 0, output: 0, by_month: zeros(12), by_day: zeros(N), billion_days: 0 });
  return y;
}
function variant(name, change, base = heavy()) {
  const y = structuredClone(base);
  change(y);
  return [name, y];
}

const YEARS = [
  ['rust fixture', FIXTURE],
  ['compacted.dev sample year', SAMPLE],
  // Every section an older page could leave out, as compacted.dev builds it from Rust.
  ['rust fixture, every older section left out', HIDDEN],
  ['heavy year', heavy()],
  variant('one session on one day', y => {
    blankOut(y);
    y.tokens.by_day[40] = y.tokens.total = y.tokens.input = 5_000;
    y.tokens.by_month[1] = 5_000;
    Object.assign(y, { sessions: 1, projects: 1, prompt_days: 1, prompts: 2, hour_of_week: zeros(168), placed_by_commit: 0,
      lines: { added: 0, removed: 0, files: 0, formats: [] }, commits: 0, pushes: 0, crew: [['Pi', 1]], models: [['m', 5000]],
      skills: [], multi_agent: 0, child_sessions: 0, median_tokens: [0, 5000], mechanisms: [],
      subagents: { share_by_month: zeros(12), delegations_by_month: zeros(12), adopted: null },
      parallel: { prompts: 2, during: 0, days: 0, sessions: 0, peak: [1, '2026-02-10'] },
      records: { longest_streak: 1, streak_end: '2026-02-10', most_sessions_day: [1, '2026-02-10'], biggest_session: 5000, biggest_day: [5000, '2026-02-10'] },
      receipts: { commit: null, by_saved_id: 0, github_day: null, self_reported: 1 }, coverage: [['Pi', '2026-02-10']],
      claude_pruned: false, github: null });
    y.hour_of_week[30] = 2;
  }),
  variant('all-zero tokens', y => { blankOut(y); y.models = []; y.records.biggest_day = null; y.records.biggest_session = 0; y.median_tokens = [0, 0]; }),
  ['leap year 2028', heavy(2028)],
  ['leap year starting on a Sunday (2040)', heavy(2040)],
  ['in progress, made in March', heavy(2026, '2026-03-10')],
  variant('counted the next January', y => { y.made = '2027-01-02'; }),
  variant('no GitHub', y => { y.github = null; y.receipts.github_day = null; }),
  variant('GitHub with zero contributions', y => { y.github = { logins: ['nobody'], by_day: zeros(365), total: 0, public_totals: null }; y.receipts.github_day = 0; }),
  variant('models left out', y => { y.models = []; }),
  variant('skills left out', y => { y.skills = []; }),
  variant('no crew', y => { y.crew = []; y.coverage = []; y.claude_pruned = false; }),
  variant('models, skills and crew empty', y => { y.models = []; y.skills = []; y.crew = []; y.coverage = []; }),
  variant('a single agent', y => { y.crew = [['Codex', 912]]; y.coverage = [['Codex', '2025-01-01']]; y.claude_pruned = false; y.mechanisms = [['Codex agents', 201]]; }),
  variant('huge numbers', y => {
    const t = y.tokens;
    t.by_day = t.by_day.map(v => (v ? 1e13 / 300 : 0));
    t.by_month = t.by_month.map(v => (v ? 1e13 / 12 : 0));
    Object.assign(t, { total: 1e13, input: 1e12, cache_read: 8e12, cache_write: 5e11, output: 5e11, billion_days: 300 });
    Object.assign(y, { sessions: 9.9e9, projects: 1e7, prompts: 1e12, commits: 1e9, pushes: 1e9, multi_agent: 1e9, child_sessions: 1e10 });
    y.lines = { added: 1e13, removed: 1e12, files: 1e9, formats: [['Rust', 1e13]] };
    y.models = [['m', 1e13]];
    y.records = { longest_streak: 366, streak_end: '2026-12-01', most_sessions_day: [1e7, '2026-03-03'], biggest_session: 1e13, biggest_day: [1e12, '2026-03-03'] };
    y.parallel = { prompts: 1e12, during: 9e11, days: 333, sessions: 1e9, peak: [1e6, '2026-05-05'] };
    y.github.total = 1e9;
    y.github.by_day = y.github.by_day.map(() => 3e6);
  }),
  variant('long and unicode names', y => {
    const names = ['Zoë’s Ünïcödé Agent With A Very Long Name Indeed', '🤖🎄 emoji agent', '日本語のエージェント', 'Ñandú Œuvre ß Łódź Þórr', '\u0000odd\u202enames'];
    y.crew = names.map((n, i) => [n, 100 - i]);
    y.coverage = names.map((n, i) => [n, i % 2 ? '2026-04-04' : '2020-01-01']);
    y.models = names.map((n, i) => ['provider/' + n, 1e9 - i]);
    y.skills = names.map((n, i) => ({ name: n, sessions: 50 - i, new: i % 2 === 0, first: '2026-0' + (i + 1) + '-02', pace: 3.3 }));
    y.lines.formats = names.map((n, i) => [n, 1000 - i]);
    y.mechanisms = names.map((n, i) => [n, 9 - i]);
    y.login = 'a-very-long-github-login-name-that-goes-on-and-on';
    y.github.logins = ['ünïcode', '😀', 'x'.repeat(39)];
  }),
  variant('no prompts', y => {
    Object.assign(y, { prompts: 0, hour_of_week: zeros(168), placed_by_commit: 0 });
    y.parallel = { prompts: 0, during: 0, days: 0, sessions: 0, peak: null };
    y.sessions = 0;
    y.receipts = { commit: 0, by_saved_id: 0, github_day: 0, self_reported: 0 };
  }),
  variant('parallel peak null', y => { y.parallel.peak = null; }),
  variant('claude keeps 90 days', y => { y.claude_keep_days = 90; }),
  // The author left these out: their screens are skipped even though the data is there.
  variant('left out by name', y => { y.left_out = ['days', 'months', 'growth', 'records', 'crew', 'clubs', 'skills', 'github']; }),
  // Data cleared but totals kept: screens with no data of their own are skipped.
  variant('days and months cleared, totals kept', y => { y.tokens.by_day = y.tokens.by_day.map(() => 0); y.tokens.by_month = zeros(12); y.github.by_day = y.github.by_day.map(() => 0); }),
  variant('nothing at all', y => {
    blankOut(y);
    Object.assign(y, { login: null, sessions: 0, projects: 0, prompt_days: 0, prompts: 0, hour_of_week: zeros(168), placed_by_commit: 0,
      lines: { added: 0, removed: 0, files: 0, formats: [] }, commits: 0, pushes: 0, crew: [], models: [], skills: [],
      multi_agent: 0, child_sessions: 0, median_tokens: [0, 0], mechanisms: [],
      subagents: { share_by_month: zeros(12), delegations_by_month: zeros(12), adopted: null },
      parallel: { prompts: 0, during: 0, days: 0, sessions: 0, peak: null },
      records: { longest_streak: 0, streak_end: null, most_sessions_day: null, biggest_session: 0, biggest_day: null },
      receipts: { commit: null, by_saved_id: 0, github_day: null, self_reported: 0 }, coverage: [], claude_pruned: false,
      claude_keep_days: null, github: null });
  }),
];

// Synthetic years must have every field the Rust schema has, with the same types.
function shape(real, made, path = 'Y') {
  if (real === null || made === null) return [];
  if (Array.isArray(real)) {
    if (!Array.isArray(made)) return [path + ' is not an array'];
    return real.length && made.length ? made.flatMap((m, i) => shape(real[Math.min(i, real.length - 1)], m, `${path}[${i}]`)) : [];
  }
  if (typeof real === 'object') {
    if (typeof made !== 'object' || Array.isArray(made)) return [path + ' is not an object'];
    return Object.keys(real).flatMap(k => (k in made ? shape(real[k], made[k], path + '.' + k) : [path + '.' + k + ' is missing']));
  }
  return typeof real === typeof made ? [] : [`${path} is ${typeof made}, not ${typeof real}`];
}

// ---------------------------------------------------------------- run

// Screens that must not show for a year: what it left out, and what has no data.
const SKIPPED = {
  'rust fixture, every older section left out': ['calendar', 'months', 'farther', 'records', 'crew', 'clubs', 'skillset', 'models', 'juggle', 'written', 'subagents', 'primetime', 'github'],
  'left out by name': ['calendar', 'months', 'farther', 'records', 'crew', 'clubs', 'skillset', 'github'],
  'days and months cleared, totals kept': ['calendar', 'months', 'farther'],
};

let failures = 0;
const fail = (name, why) => { failures++; console.log(`  FAIL ${name}: ${why}`); };
// Someone's own cart: on every year, 30 seconds with a key press every two, it must not fail,
// must draw, and must print no NaN, undefined or text off the screen once a page settles.
if (OWN) {
  for (const [name, year] of YEARS) {
    const s = boot(year);
    let least = Infinity;
    for (let k = 1; k <= 900; k++) {
      s.sandbox.__settled = k % 60 === 59;
      s.step();
      if (k % 60 === 59) least = Math.min(least, s.ink());
      if (k % 60 === 0) s.key(k % 180 === 0 ? 'z' : 'ArrowRight');
    }
    if (least < 40) fail(name, `a screen looks blank (${least} pixels drawn)`);
    for (const e of s.errors()) fail(name, 'cart error: ' + e);
    for (const p of [...new Set(s.problems)].slice(0, 5)) fail(name, p);
    console.log(`${s.errors().length || s.problems.length || least < 40 ? 'x' : 'ok'} ${name}`);
  }
  if (failures) { console.log(`\n${failures} failure(s)`); process.exit(1); }
  console.log(`\nThe cart ran on all ${YEARS.length} years.`);
  process.exit(0);
}
for (const [name, year] of YEARS) {
  const bad = name.startsWith('rust fixture') ? [] : shape(FIXTURE, year);
  if (bad.length) { fail(name, bad.slice(0, 3).join('; ')); continue; }
  const s = boot(year);
  s.step();
  const count = s.get('scenes.length'), names = s.get('scenes.map(f => f.name)');
  for (const n of SKIPPED[name] || []) if (names.includes(n)) fail(name, `shows ${n}, which it should skip`);
  for (let i = 0; i < count; i++) {
    if (s.get('S') !== i) { fail(name, `expected scene ${i}, on ${s.get('S')}`); break; }
    let least = Infinity;
    for (let k = 0; k < FRAMES; k++) {
      // Text may fly in; once a scene has settled, all of it must be on screen.
      s.sandbox.__settled = k === FRAMES - 1;
      s.step();
      if (k === 20 || k === FRAMES - 1) least = Math.min(least, s.ink());
    }
    s.sandbox.__settled = false;
    if (least < 40) fail(name, `${names[i]} looks blank (${least} pixels drawn)`);
    s.key(i % 3 === 2 ? 'z' : 'ArrowRight');
  }
  // Back a page, then X on the last page goes round again; touch taps and swipes page too.
  s.key('ArrowLeft'); s.key('ArrowRight'); s.key('x');
  if (s.get('S') !== 0) fail(name, 'X on the last scene did not go back to the start');
  s.fire('pointerdown', { clientX: 700, clientY: 50 }); s.fire('pointerup', { clientX: 700, clientY: 50 }); s.step();
  s.fire('pointerdown', { clientX: 400, clientY: 50 }); s.fire('pointerup', { clientX: 300, clientY: 52 }); s.step();
  if (count > 2 && s.get('S') !== 2) fail(name, `a tap and a swipe should reach scene 2, reached ${s.get('S')}`);
  for (let k = 0; k < 30; k++) s.step();
  for (const e of s.errors()) fail(name, 'cart error: ' + e);
  for (const p of [...new Set(s.problems)].slice(0, 5)) fail(name, p);
  console.log(`${s.errors().length || s.problems.length ? 'x' : 'ok'} ${name}: ${count} scenes (${names.join(' ')})`);
}
// The default cart's sound, for each soundtrack: the opening theme under the title and the end,
// the year theme under the year, no music under the fine print, and an arrival effect on every
// page once sound is on. Every track of every theme is 8 bars of 16 steps.
{
  const probe = boot(SAMPLE);
  probe.step();
  const tracks = probe.get('Object.keys(SOUNDTRACKS)');
  const picked = new Set(Array.from({ length: 300 }, () => probe.get('{ const p = pickTrack(); Object.keys(SOUNDTRACKS).find(k => SOUNDTRACKS[k] === p); }')));
  if (picked.size !== tracks.length) fail('default sound', `300 picks reached only ${[...picked].join(', ')}`);
  for (const name of tracks) {
    const s = boot(SAMPLE);
    s.step();
    const why = text => fail(`${name} soundtrack`, text);
    for (const role of ['open', 'year']) {
      const lengths = s.get(`SOUNDTRACKS[${JSON.stringify(name)}].${role}()[0].map(t => t.notes.length)`);
      if (lengths.some(n => n !== 128)) why(`${role} has tracks of ${lengths.join(', ')} steps`);
    }
    s.posted.length = 0;
    s.get(`track = SOUNDTRACKS[${JSON.stringify(name)}]; tune = undefined; theme('open');`);
    const loops = () => s.posted.filter(m => m.type === 'music');
    const length = role => Math.round(22050 * 128 * s.get(`track.${role}()[1]`));
    const open = loops().at(-1);
    if (loops().length !== 1 || open.samples.length !== length('open') || !open.samples.some(v => Math.abs(v) > 0.1) ||
        !open.samples.every(v => Number.isFinite(v) && Math.abs(v) < 1) || open.samples.at(-1) !== 0) {
      why('the title should send one audible loop with a quiet edge');
    }
    if (s.posted.some(m => m.type === 'sfx')) why('effects were sent before Sound was on');
    s.fire('message', { source: s.sandbox.parent, data: { type: 'sound', on: true } });
    const names = s.get('scenes.map(f => f.name)');
    const want = { title: 'open', end: 'open', receipts: null, coverage: null };
    for (let i = 1; i < names.length; i++) {
      const before = s.posted.length;
      s.key('ArrowRight');
      const sent = s.posted.slice(before);
      if (!sent.some(m => m.type === 'sfx')) why(`no effect on arriving at ${names[i]}`);
      const role = names[i] in want ? want[names[i]] : 'year';
      const loop = loops().at(-1);
      if (role === null ? loop.samples !== null : loop.samples?.length !== length(role)) why(`${names[i]} plays the wrong music`);
      if (role && !loop.samples.every(v => Number.isFinite(v) && Math.abs(v) < 1)) why(`${names[i]}: samples out of range`);
      if (sent.filter(m => m.type === 'music').length > 1) why(`${names[i]} made the music twice`);
    }
    if (loops().length !== 4) why(`expected 4 theme changes over the sample year, saw ${loops().length}`);
    for (const e of s.errors()) why('cart error: ' + e);
  }
}
{
  const s = boot(FIXTURE);
  s.step();
  s.get(NIGHT_SHIFT);
  const loop = s.posted.at(-1);
  const length = Math.round(22050 * 8 * 4 * 60 / 114);
  if (loop?.type !== 'music' || loop.samples.length !== length ||
      loop.samples[0] !== 0 || loop.samples.at(-1) !== 0 ||
      !loop.samples.every(Number.isFinite) || !loop.samples.some(v => Math.abs(v) > 0.1)) {
    fail('Night Shift', 'expected eight bars of finite, audible samples with quiet loop edges');
  }
  s.get('music()');
  if (s.posted.at(-1)?.type !== 'music' || s.posted.at(-1).samples !== null) {
    fail('music()', 'did not stop the loop');
  }
  s.posted.length = 0;
  s.get('beep(0)');
  if (s.posted.length) fail('muted sound', 'beep posted samples while muted');
  s.fire('message', { source: s.sandbox.parent, data: { type: 'sound', on: true } });
  s.get('play([0, null, 7], 0.1)');
  const sfx = s.posted.at(-1);
  if (sfx?.type !== 'sfx' || sfx.samples.length !== 6615 || sfx.samples[3000] !== 0 ||
      !sfx.samples.some(v => v !== 0)) {
    fail('play', 'expected a one-shot phrase with a rest in the middle');
  }
  // Too-long audio fails the cart with a reason instead of reaching the player.
  for (const [code, why] of [['music([{notes: new Array(601).fill(0)}], 0.1)', 'music over 60 s'],
    ['play(new Array(51).fill(0), 0.1)', 'play over 5 s'], ['beep(0, 6)', 'beep over 5 s']]) {
    const t = boot(FIXTURE);
    t.step();
    t.fire('message', { source: t.sandbox.parent, data: { type: 'sound', on: true } });
    t.posted.length = 0;
    let thrown = '';
    try { t.get(code); } catch (e) { thrown = String(e && e.message); }
    if (t.posted.some(m => m.type === 'music' || m.type === 'sfx')) fail(why, 'samples were sent');
    if (!/most is/.test(thrown)) fail(why, 'no error explained the limit');
  }
}
if (failures) {
  console.log(`\n${failures} failure(s)`);
  process.exit(1);
}
console.log(`\nAll ${YEARS.length} years rendered every scene.`);
