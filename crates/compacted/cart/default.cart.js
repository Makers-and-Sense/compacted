// COMPACTED: the default cart. Your year with coding agents, one screen at a time.
// Remix me: change anything, press Run. The year is in Y; README.md lists every field.
// Draw: cls pset pget line rect rectfill circ circfill print textw
// Input: btn btnp (0 ← 1 → 2 ↑ 3 ↓ 4 Z 5 X)   Time: t() frame
// Sound: beep play (once) · music(tracks, step) loops, music() stops; heard after the Sound button.
//   Each page load picks a soundtrack (SOUNDTRACKS, below): one theme under the opening and the
//   end, one under the year; the fine print drops the music. Each screen marks its arrival with
//   an effect (SOUND).

const MON = ['JAN', 'FEB', 'MAR', 'APR', 'MAY', 'JUN', 'JUL', 'AUG', 'SEP', 'OCT', 'NOV', 'DEC'];
const MONTH = ['JANUARY', 'FEBRUARY', 'MARCH', 'APRIL', 'MAY', 'JUNE', 'JULY', 'AUGUST', 'SEPTEMBER',
  'OCTOBER', 'NOVEMBER', 'DECEMBER'];
const DAY = ['MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT', 'SUN'];
const WEEKDAY = ['MONDAY', 'TUESDAY', 'WEDNESDAY', 'THURSDAY', 'FRIDAY', 'SATURDAY', 'SUNDAY'];

// ---------------------------------------------------------------- numbers and words

const num = n => (Number.isFinite(n) ? n : 0);
const per = (a, b) => (b > 0 ? num(a) / b : 0);
const pct = x => Math.round(num(x) * 100) + '%';
const commas = n => Math.round(num(n)).toLocaleString('en-US');
const sum = a => a.reduce((s, v) => s + num(v), 0);
const plural = (n, word, many = word + 'S') => count(n) + ' ' + (n === 1 ? word : many);
// Counts stay exact up to a million, then shorten like token totals.
const count = n => (num(n) >= 1e6 ? big(n) : commas(n));
function big(n) {
  n = num(n);
  const lead = x => (x >= 100 ? Math.round(x) : x.toFixed(1));
  if (n >= 1e12) return lead(n / 1e12) + 'T';
  if (n >= 1e9) return lead(n / 1e9) + 'B';
  if (n >= 1e6) return lead(n / 1e6) + 'M';
  if (n >= 1e4) return Math.round(n / 1e3) + 'K';
  return commas(n);
}
// The font is uppercase ASCII and a few symbols. Accents are dropped; anything else prints '?'.
const SWAP = { 'ß': 'SS', 'Æ': 'AE', 'æ': 'AE', 'Ø': 'O', 'ø': 'O', 'Œ': 'OE', 'œ': 'OE', 'Ł': 'L', 'ł': 'L',
  'Đ': 'D', 'đ': 'D', 'Þ': 'TH', 'þ': 'TH', 'ı': 'I' };
const up = s => String(s ?? '').normalize('NFD').replace(/[\u0300-\u036f]/g, '')
  .replace(/[ßÆæØøŒœŁłĐđÞþı]/g, c => SWAP[c]).toUpperCase();
function fit(s, n) {
  const a = [...up(s)];
  return a.length > n ? a.slice(0, n - 1).join('') + '.' : a.join('');
}
const isDay = s => typeof s === 'string' && /^\d{4}-\d\d-\d\d/.test(s);
const date = s => (isDay(s) ? MON[+s.slice(5, 7) - 1] + ' ' + +s.slice(8, 10) : '');
const ease = x => 1 - Math.pow(1 - mid(0, x, 1), 3);
const blink = (n = 4) => (frame >> n) & 1;

// ---------------------------------------------------------------- drawing helpers

const center = (s, y, c, sc = 1) => print(s, 128 - textw(s, sc) / 2, y, c, sc);
const shadow = (s, y, c, sc) => { center(s, y + sc, 2, sc); center(s, y, c, sc); };
const right = (s, x, y, c, sc = 1) => print(s, x - textw(s, sc), y, c, sc);
// Words for lines of at most `cols` characters; long words break after a hyphen.
function lines(s, cols) {
  const out = [];
  let ln = '';
  for (const w of up(s).split(/\s+/).flatMap(w => w.split(/(?<=-)(?=.)/)).filter(Boolean)) {
    const next = !ln ? w : ln.endsWith('-') ? ln + w : ln + ' ' + w;
    if ([...next].length > cols && ln) { out.push(ln); ln = w; } else ln = next;
  }
  if (ln) out.push(ln);
  return out.map(l => fit(l, cols));
}
function wrap(s, x, y, c, cols, most = 9) {
  for (const l of lines(s, cols).slice(0, most)) { print(l, x, y, c); y += 7; }
  return y;
}
// A sprite: rows of hex colour digits, '.' is see-through.
function spr(rows, x, y, scale = 1) {
  rows.forEach((r, j) => [...r].forEach((ch, i) => {
    if (ch !== '.') rectfill(x + i * scale, y + j * scale, x + i * scale + scale - 1, y + j * scale + scale - 1, parseInt(ch, 16));
  }));
}
// Every eighth pixel left out: a month still in progress.
function bar(x0, y0, x1, y1, c, partial) {
  rectfill(x0, y0, x1, y1, c);
  if (partial) for (let y = y0; y <= y1; y += 2) for (let x = x0 + (y & 2 ? 1 : 0); x <= x1; x += 3) pset(x, y, 1);
}

// Each club has its own motif in an embroidery hoop.
const MOTIFS = [
  ['...a...', '..333..', '.33833.', '..333..', '.33c333', '3333333', '...4...'], // tree
  ['...a...', '...a...', 'aaaaaaa', '.aaaaa.', '..aaa..', '.aa.aa.', 'a.....a'], // star
  ['c..c..c', '.c.c.c.', '..ccc..', 'ccc7ccc', '..ccc..', '.c.c.c.', 'c..c..c'], // snowflake
  ['...a...', '.aa.aa.', '8888888', '888a888', '888a888', '888a888', '8888888'], // gift
  ['..777..', '..888..', '..888..', '..888..', '.8888..', '88888..', '8888...'], // stocking
  ['..777..', '.7...8.', '.8....7', '.....8.', '....7..', '....8..', '....7..'], // candy cane
  ['...a...', '..aaa..', '.aaaaa.', '.aaaaa.', 'aaaaaaa', '...9...', '.......'], // bell
  ['.33.33.', '3333333', '.33.33.', '...8...', '..888..', '...8...', '.......'], // holly
];
function hoop(x, y, kind) {
  circfill(x, y, 10, 4); circfill(x, y, 8, 15);
  rectfill(x - 1, y - 13, x + 1, y - 10, 9);
  spr(MOTIFS[kind % MOTIFS.length], x - 3, y - 3);
}

const TREE_COLOURS = [8, 12, 10, 14];
const flakes = [];
function snow(c = 7) { for (const k of flakes) pset(k.x, k.y, k.s > 0.6 ? c : 6); }

// ---------------------------------------------------------------- the year, worked out once

let D;
function derive() {
  const tk = Y.tokens, byMonth = tk.by_month, N = tk.by_day.length;
  const madeYear = +Y.made.slice(0, 4), madeMonth = +Y.made.slice(5, 7) - 1;
  // Months before the one the year was counted in are full; the counting month is partial.
  const current = madeYear > Y.year ? 12 : madeYear < Y.year ? -1 : madeMonth;
  const full = [];
  for (let i = 0; i < 12; i++) if (i < current && byMonth[i] > 0) full.push(i);
  const billion = full.filter(i => byMonth[i] >= 1e9);
  const jan1 = Date.UTC(Y.year, 0, 1);
  const today = mid(-1, Math.round((Date.UTC(madeYear, madeMonth, +Y.made.slice(8, 10)) - jan1) / 864e5), N - 1);
  const offset = (new Date(jan1).getUTCDay() + 6) % 7;
  const prompts = sum(Y.hour_of_week);
  const share = keep => per(sum(Y.hour_of_week.filter((_, i) => keep(i))), prompts);
  const p = Y.parallel, rec = Y.records;

  // Traits that reach 80% of a fixed reference level; each needs enough data behind it.
  const traits = [];
  const trait = (score, id, title, n, why) => { if (score >= 0.8) traits.push({ id, title, num: n, why }); };
  const streak = rec.longest_streak;
  if (streak >= 14) trait(streak / 60, 'streak', 'THE STEADY HAND', String(streak), 'YOU SHOWED UP DAY AFTER DAY.');
  if (p.during >= 50) {
    const j = per(p.during, p.prompts);
    trait(j / 0.5, 'parallel', 'THE JUGGLER', pct(j), 'YOU KEPT SEVERAL CONVERSATIONS MOVING AT ONCE.');
  }
  if (Y.crew.length >= 3) trait(Y.crew.length / 4, 'crew', 'THE POLYGLOT', String(Y.crew.length), 'YOU WORKED WITH WHICHEVER AGENT FIT THE JOB.');
  if (Y.multi_agent >= 10) {
    const h = per(Y.multi_agent, Y.sessions);
    trait(h / 0.35, 'handoff', 'THE DELEGATOR', pct(h), 'YOUR AGENTS HAD AGENTS.');
  }
  if (prompts >= 50) {
    const night = share(i => [22, 23, 0, 1, 2, 3].includes(i % 24));
    const early = share(i => i % 24 >= 5 && i % 24 <= 7);
    const weekend = share(i => i >= 120);
    trait(night / 0.35, 'night', 'THE NIGHT OWL', pct(night), 'YOUR BEST HOURS STARTED WHEN THE DAY ENDED.');
    trait(early / 0.3, 'early', 'THE EARLY BIRD', pct(early), 'YOU WERE AT IT BEFORE MOST PEOPLE HAD COFFEE.');
    trait(weekend / 0.4, 'weekend', 'THE WEEKENDER', pct(weekend), 'SATURDAYS AND SUNDAYS WERE FOR BUILDING.');
  }

  // Clubs: fixed thresholds anyone can check, the highest tier cleared on each.
  const clubs = [];
  const club = (kind, value, steps, detail) => {
    const hit = steps.filter(([at]) => value >= at).pop();
    if (hit) clubs.push({ kind, label: hit[1], detail });
  };
  const rotation = Y.skills.filter(s => s.sessions >= 3).length;
  club(0, tk.total, [[1e6, 'MILLION-TOKEN YEAR'], [1e7, '10-MILLION-TOKEN YEAR'], [1e8, '100-MILLION-TOKEN YEAR'],
    [1e9, 'BILLION-TOKEN YEAR'], [1e10, '10-BILLION-TOKEN YEAR'], [1e11, '100-BILLION-TOKEN YEAR'],
    [1e12, 'TRILLION-TOKEN YEAR']], big(tk.total) + ' TOKENS');
  club(1, billion.length, [[1, 'BILLION-A-MONTH'], [6, 'SIX BILLION-TOKEN MONTHS'], [11, 'BILLION-A-MONTH, ALL YEAR']],
    billion.length + ' OF ' + full.length + ' MONTHS');
  club(2, tk.billion_days, [[1, 'BILLION-TOKEN DAY'], [5, 'FIVE BILLION-TOKEN DAYS'], [25, '25 BILLION-TOKEN DAYS']],
    plural(tk.billion_days, 'DAY'));
  club(3, Y.prompt_days, [[1, 'FIRST DAY WITH AGENTS'], [7, 'A WEEK WITH AGENTS'], [30, 'A MONTH WITH AGENTS'],
    [50, '50 DAYS WITH AGENTS'], [100, '100 DAYS WITH AGENTS'], [200, '200 DAYS WITH AGENTS'],
    [300, '300 DAYS WITH AGENTS']], plural(Y.prompt_days, 'DAY'));
  club(4, Y.multi_agent, [[1, 'FIRST HAND-OFF'], [10, 'DELEGATOR'], [100, '100 MULTI-AGENT SESSIONS'],
    [500, '500 MULTI-AGENT SESSIONS']], plural(Y.multi_agent, 'SESSION'));
  club(5, rotation, [[1, 'FIRST SKILL IN ROTATION'], [10, '10 SKILLS IN ROTATION'], [50, '50 SKILLS IN ROTATION'],
    [100, '100 SKILLS IN ROTATION']], plural(rotation, 'SKILL'));

  let gh = null;
  if (Y.github) {
    const g = Y.github.by_day;
    let run = 0, ghStreak = 0;
    for (const v of g) { run = v > 0 ? run + 1 : 0; ghStreak = Math.max(ghStreak, run); }
    const months = new Array(12).fill(0);
    g.forEach((v, i) => { months[new Date(jan1 + i * 864e5).getUTCMonth()] += num(v); });
    gh = {
      months, streak: ghStreak, active: g.filter(v => v > 0).length,
      // Days with agent tokens logged that also had a GitHub contribution.
      both: tk.by_day.filter((v, i) => v > 0 && g[i] > 0).length,
      agentDays: tk.by_day.filter(v => v > 0).length,
    };
    club(6, Y.github.total, [[1e3, '1,000 GITHUB CONTRIBUTIONS'], [5e3, '5,000 GITHUB CONTRIBUTIONS'],
      [1e4, '10,000 GITHUB CONTRIBUTIONS']], commas(Y.github.total));
    club(7, ghStreak, [[30, '30-DAY GITHUB STREAK'], [100, '100-DAY GITHUB STREAK'], [365, 'YEAR-LONG GITHUB STREAK']],
      plural(ghStreak, 'DAY'));
  }

  // Day grid levels from the year's own quartiles of token days.
  const nz = tk.by_day.filter(v => v > 0).sort((a, b) => a - b);
  const q = k => nz[Math.min(Math.floor((k * nz.length) / 4), nz.length - 1)] || 0;
  const cuts = [q(1), q(2), q(3)];
  const desc = nz.slice().reverse();
  const typical = desc.length ? Math.max(1, desc[Math.floor(desc.length / 2)]) : 1;

  // History on this machine that starts after January is called out up front.
  const firsts = Y.coverage.map(([, d]) => d).filter(isDay).sort();
  const started = firsts.length && +firsts[0].slice(0, 4) === Y.year &&
    Math.round((Date.UTC(Y.year, +firsts[0].slice(5, 7) - 1, +firsts[0].slice(8, 10)) - jan1) / 864e5) >= 31
    ? +firsts[0].slice(5, 7) - 1 : -1;

  const hours = new Array(24).fill(0), days = new Array(7).fill(0);
  Y.hour_of_week.forEach((v, i) => { hours[i % 24] += num(v); days[Math.floor(i / 24)] += num(v); });
  const busiest = a => a.indexOf(Math.max(...a));
  const sub = Y.subagents;
  const habit = sub.share_by_month.findIndex(s => s >= 0.4);

  return {
    N, current, full, billion, today, offset, prompts, traits, clubs, gh, cuts, typical, started,
    hours, days, busiest, habit, rotation,
    peakMonth: busiest(byMonth.map(num)),
    tasks: sum(sub.delegations_by_month),
    aster: Y.claude_pruned ? '*' : '',
  };
}

// ---------------------------------------------------------------- sound

// 80s-rock themes as 8-bar loops. A part is [pitch, steps] pairs; pitch is semitones from
// middle C, null rests. A bar of chord, bass or drums is 16 sixteenth-note steps; chord and bass
// steps are how long each hit rings. Power chords are a root and a fifth on two square voices.
const r = null;
const seq = parts => parts.flatMap(([n, len]) => [n === r ? r : [n, len * 0.9], ...new Array(len - 1).fill(r)]);
const eight = x => [x, r, x, r, x, r, x, r, x, r, x, r, x, r, x, r];
const BACKBEAT = [r, r, r, r, [0, 0.8], r, r, r, r, r, r, r, [0, 0.8], r, r, r];
const ROLL = [r, r, r, r, [0, 0.8], r, r, r, r, r, r, r, [0, 0.5], [0, 0.5], [0, 0.5], [0, 0.5]];
// Sleigh bells: a shaken sixteenth-note pattern on the hi-hat track.
const SLEIGH = [[0, 0.5], [0, 0.2], [0, 0.3], [0, 0.2], [0, 0.5], [0, 0.2], [0, 0.3], [0, 0.2],
  [0, 0.5], [0, 0.2], [0, 0.3], [0, 0.2], [0, 0.5], [0, 0.2], [0, 0.3], [0, 0.2]];
function band({ bpm, roots, lead, chord, kick, bass = eight(0.7), snare = BACKBEAT, fill = ROLL, hat = eight([0, 0.3]), loud = 1 }) {
  const bars = roots.length;
  const drum = (bar, last) => roots.flatMap((_, i) => (i === bars - 1 ? last : bar));
  const voice = (gates, up) => roots.flatMap(n => gates.map(g => (g ? [n + up, g] : r)));
  return [[
    { wave: 'square', volume: 0.07 * loud, notes: seq(lead) },
    { wave: 'square', volume: 0.028, notes: voice(chord, 12) },
    { wave: 'square', volume: 0.022, notes: voice(chord, 19) },
    { wave: 'triangle', volume: 0.14, notes: voice(bass, 0) },
    { wave: 'triangle', volume: 0.18, notes: drum(kick, kick) },
    { wave: 'noise', volume: 0.1, notes: drum(snare, fill) },
    { wave: 'noise', volume: 0.04, notes: roots.flatMap(() => hat) },
  ], 60 / bpm / 4];
}

// A soundtrack is two themes: one for the opening and the end, one under the year.
const SOUNDTRACKS = {
  // An anthem in E (I, bVII, IV, I, then bVI, bVII back home), then a road song in A.
  'ARENA ROCK': {
    open: () => band({ bpm: 128, roots: [-20, -22, -15, -20, -20, -22, -24, -22], lead: [
    [16, 3], [16, 1], [18, 2], [20, 4], [18, 2], [16, 4],
    [14, 2], [18, 2], [21, 4], [23, 2], [21, 2], [18, 4],
    [13, 3], [16, 1], [21, 4], [20, 2], [18, 2], [16, 4],
    [20, 6], [18, 2], [16, 8],
    [16, 3], [16, 1], [18, 2], [20, 4], [18, 2], [16, 4],
    [14, 2], [18, 2], [21, 4], [23, 2], [21, 2], [18, 4],
    [16, 2], [19, 2], [24, 4], [23, 4], [21, 4],
    [21, 2], [23, 2], [26, 4], [28, 8],
    ], chord: [3, r, r, 1, r, r, 2, r, 4, r, r, r, 1, r, 2, r],
    kick: [-29, r, r, r, r, r, r, r, -29, r, -29, r, r, r, r, r] }),
    // Palm-muted eighths under a pentatonic riff, a V turnaround at the end.
    year: () => band({ bpm: 152, loud: 0.85, roots: [-15, -15, -19, -17, -15, -15, -22, -20], lead: [
    [21, 2], [19, 2], [16, 2], [19, 2], [21, 4], [r, 4],
    [r, 4], [16, 2], [14, 2], [12, 2], [14, 2], [9, 4],
    [21, 4], [17, 2], [16, 2], [17, 8],
    [19, 4], [21, 2], [23, 2], [26, 8],
    [21, 2], [19, 2], [16, 2], [19, 2], [21, 4], [r, 4],
    [r, 4], [16, 2], [14, 2], [12, 2], [14, 2], [9, 4],
    [21, 2], [18, 2], [14, 4], [18, 8],
    [16, 2], [20, 2], [23, 4], [r, 8],
    ], chord: eight(0.5), kick: [-29, r, r, r, r, r, -29, r, -29, r, r, r, r, r, r, r] }),
  },
  // A half-time anthem in E minor with held chords, then a galloping riff with a double kick.
  'METAL': {
    open: () => band({ bpm: 112, roots: [-20, -22, -24, -22, -20, -22, -24, -25], lead: [
      [16, 6], [19, 2], [23, 8],
      [21, 6], [18, 2], [14, 8],
      [19, 6], [16, 2], [12, 4], [16, 4],
      [18, 8], [21, 8],
      [28, 6], [26, 2], [23, 8],
      [26, 6], [21, 2], [18, 8],
      [24, 4], [23, 4], [19, 4], [16, 4],
      [23, 8], [27, 4], [r, 4],
    ], chord: [7, r, r, r, r, r, r, r, 6, r, r, r, r, r, 1, r],
    kick: [-29, r, r, r, r, r, r, r, r, r, -29, r, r, r, r, r],
    snare: [r, r, r, r, r, r, r, r, [0, 0.9], r, r, r, r, r, r, r],
    fill: [r, r, r, r, r, r, r, r, [0, 0.9], r, r, r, [0, 0.5], [0, 0.5], [0, 0.5], [0, 0.5]] }),
    year: () => band({ bpm: 168, loud: 0.85, roots: [-20, -20, -24, -22, -20, -20, -17, -22], lead: [
      [16, 2], [19, 2], [21, 2], [23, 2], [21, 2], [19, 2], [16, 4],
      [23, 4], [21, 2], [19, 2], [21, 4], [16, 4],
      [19, 4], [16, 2], [12, 2], [16, 4], [19, 4],
      [18, 4], [21, 2], [26, 2], [21, 4], [18, 4],
      [16, 2], [19, 2], [21, 2], [23, 2], [21, 2], [19, 2], [16, 4],
      [23, 4], [21, 2], [19, 2], [21, 4], [16, 4],
      [19, 2], [23, 2], [26, 4], [23, 4], [19, 4],
      [21, 2], [18, 2], [14, 4], [r, 8],
    ], chord: [1.5, r, 0.5, 0.5, 1.5, r, 0.5, 0.5, 1.5, r, 0.5, 0.5, 1.5, r, 0.5, 0.5],
    bass: [0.7, r, 0.4, 0.4, 0.7, r, 0.4, 0.4, 0.7, r, 0.4, 0.4, 0.7, r, 0.4, 0.4],
    kick: eight(-29) }),
  },
  // A keyboard-stab anthem in A (I, V, vi, IV), then a driving road riff in D mixolydian.
  'SYNTH ROCK': {
    open: () => band({ bpm: 120, roots: [-15, -20, -18, -22, -15, -20, -18, -22], lead: [
      [13, 2], [16, 2], [21, 4], [20, 2], [18, 2], [16, 4],
      [20, 4], [16, 4], [11, 4], [16, 4],
      [18, 2], [21, 2], [25, 4], [23, 2], [21, 2], [18, 4],
      [21, 6], [18, 2], [14, 8],
      [13, 2], [16, 2], [21, 4], [20, 2], [18, 2], [16, 4],
      [20, 2], [23, 2], [28, 4], [23, 4], [20, 4],
      [25, 4], [23, 2], [21, 2], [23, 4], [18, 4],
      [21, 2], [18, 2], [16, 4], [r, 8],
    ], chord: eight(1.6), kick: [-29, r, r, r, r, r, r, r, -29, r, r, r, r, r, r, r] }),
    year: () => band({ bpm: 144, loud: 0.85, roots: [-22, -24, -17, -22, -22, -24, -17, -15], lead: [
      [26, 2], [24, 2], [21, 2], [18, 2], [21, 4], [r, 4],
      [24, 2], [21, 2], [19, 2], [16, 2], [19, 4], [r, 4],
      [19, 2], [23, 2], [26, 4], [24, 2], [23, 2], [19, 4],
      [21, 8], [18, 4], [14, 4],
      [26, 2], [24, 2], [21, 2], [18, 2], [21, 4], [r, 4],
      [24, 2], [21, 2], [19, 2], [16, 2], [19, 4], [r, 4],
      [23, 2], [24, 2], [26, 4], [28, 4], [26, 4],
      [25, 4], [28, 4], [r, 8],
    ], chord: [2, r, 1, 2, r, 1, 2, r, 2, r, 1, 2, r, 1, 2, r],
    kick: [-29, r, r, r, r, r, r, -29, -29, r, r, r, r, r, r, r] }),
  },
};
// Holiday soundtracks: public-domain carols arranged as 80s rock, with sleigh bells.
// God Rest Ye Merry Gentlemen as an anthem in E minor, then Jingle Bells rocked up in D.
SOUNDTRACKS['HOLIDAY ROCK'] = {
  open: () => band({ bpm: 120, roots: [-20, -15, -22, -25, -24, -20, -25, -20], lead: [
    [16, 4], [16, 4], [23, 4], [23, 4],
    [21, 4], [19, 4], [18, 4], [16, 4],
    [14, 4], [16, 4], [18, 4], [19, 4],
    [21, 4], [23, 12],
    [23, 4], [24, 4], [23, 4], [21, 4],
    [19, 4], [18, 4], [16, 4], [14, 4],
    [19, 4], [18, 4], [16, 4], [18, 4],
    [16, 16],
  ], chord: [3, r, r, 1, r, r, 2, r, 4, r, r, r, 1, r, 2, r],
  kick: [-29, r, r, r, r, r, r, r, -29, r, -29, r, r, r, r, r], hat: SLEIGH }),
  year: () => band({ bpm: 160, loud: 0.85, roots: [-22, -22, -22, -22, -17, -22, -20, -15], lead: [
    [18, 4], [18, 4], [18, 8],
    [18, 4], [18, 4], [18, 8],
    [18, 4], [21, 4], [14, 6], [16, 2],
    [18, 16],
    [19, 4], [19, 4], [19, 6], [19, 2],
    [19, 4], [18, 4], [18, 4], [18, 2], [18, 2],
    [18, 4], [16, 4], [16, 4], [18, 4],
    [16, 8], [21, 8],
  ], chord: eight(0.5), kick: [-29, r, r, r, r, r, -29, r, -29, r, r, r, r, r, r, r], hat: SLEIGH }),
};
// The Carol of the Bells ostinato in E minor over a falling bass, then Deck the Halls in G.
SOUNDTRACKS['CAROL METAL'] = {
  open: () => band({ bpm: 132, roots: [-20, -22, -24, -25, -20, -22, -24, -25], lead: [
    [7, 2], [6, 2], [7, 2], [4, 2], [7, 2], [6, 2], [7, 2], [4, 2],
    [7, 2], [6, 2], [7, 2], [4, 2], [7, 2], [6, 2], [7, 2], [4, 2],
    [7, 2], [6, 2], [7, 2], [4, 2], [7, 2], [6, 2], [7, 2], [4, 2],
    [7, 2], [6, 2], [7, 2], [4, 2], [7, 2], [6, 2], [7, 2], [4, 2],
    [19, 2], [18, 2], [19, 2], [16, 2], [19, 2], [18, 2], [19, 2], [16, 2],
    [19, 2], [18, 2], [19, 2], [16, 2], [19, 2], [18, 2], [19, 2], [16, 2],
    [23, 2], [23, 2], [23, 2], [21, 2], [19, 2], [18, 2], [16, 4],
    [19, 2], [18, 2], [19, 2], [16, 2], [r, 8],
  ], chord: [7, r, r, r, r, r, r, r, 6, r, r, r, r, r, 1, r],
  bass: [0.7, r, 0.4, 0.4, 0.7, r, 0.4, 0.4, 0.7, r, 0.4, 0.4, 0.7, r, 0.4, 0.4],
  kick: [-29, r, r, r, r, r, r, r, -29, r, -29, r, r, r, r, r], hat: SLEIGH }),
  year: () => band({ bpm: 150, loud: 0.85, roots: [-17, -17, -22, -17, -17, -17, -24, -22], lead: [
    [26, 6], [24, 2], [23, 4], [21, 4],
    [19, 4], [21, 4], [23, 4], [19, 4],
    [21, 2], [23, 2], [24, 2], [21, 2], [23, 6], [21, 2],
    [19, 4], [18, 4], [19, 8],
    [26, 6], [24, 2], [23, 4], [21, 4],
    [19, 4], [21, 4], [23, 4], [19, 4],
    [21, 2], [23, 2], [24, 2], [21, 2], [23, 6], [21, 2],
    [19, 4], [18, 4], [19, 8],
  ], chord: eight(0.5), kick: [-29, r, r, r, r, r, -29, r, -29, r, r, r, r, r, r, r], hat: SLEIGH }),
};
// Each time the page opens, the cart picks one soundtrack at random.
const pickTrack = () => Object.values(SOUNDTRACKS)[flr(rnd(Object.keys(SOUNDTRACKS).length))];
let track;

// Which theme plays under a screen (null: none), and the effect that marks arriving there.
// Screens not named here are the year: its theme under them, a page-turn blip on arrival.
const SOUND = {
  title: ['open', () => {}],
  clubs: ['year', () => play([12, 16, 19, 24], 0.07, 'triangle')],
  standouts: ['year', () => play([9, 16, 21, [28, 3], r, r], 0.07)],
  receipts: [r, turn],
  coverage: [r, turn],
  end: ['open', () => play([4, 11, [16, 6], r, r, r, r, r], 0.07, 'sawtooth')],
};
function turn() { beep(7 + (S % 12) * 2, 0.08, 'square', 0.08); }
const soundOf = s => SOUND[s.name] || ['year', turn];

let tune;
// music() makes the whole loop, so call it only when the theme changes.
function theme(name) {
  if (name === tune) return;
  tune = name;
  if (name) music(...track[name]()); else music();
}

// ---------------------------------------------------------------- scenes

let S = 0, f = 0, wipe = 0;
let scenes;

function _init() {
  for (let i = 0; i < 90; i++) flakes.push({ x: rnd(256), y: rnd(144), s: 0.2 + rnd(0.6) });
  D = derive();
  // A screen shows only when it has data, and is skipped when the author left its part out.
  const out = Array.isArray(Y.left_out) ? Y.left_out : [];
  scenes = [title, months, farther, calendar, records, written, subagents, juggle, skillset, primetime, github,
    clubs, standouts, crew, models, receipts, coverage, end].filter(s => !(s.part && out.includes(s.part)) && (!s.when || s.when()));
  track = pickTrack();
  theme(soundOf(scenes[0])[0]);
}

function go(n) {
  n = mid(0, n, scenes.length - 1);
  if (n === S) return;
  S = n; f = 0; wipe = 8;
  const [name, arrive] = soundOf(scenes[S]);
  theme(name);
  arrive();
}

function _update() {
  if (btnp(1) || btnp(4)) go(S + 1);
  if (btnp(0)) go(S - 1);
  if (btnp(5) && S === scenes.length - 1) go(0);
  for (const k of flakes) {
    k.y += k.s; k.x += Math.sin((frame + k.y) / 30) * 0.2;
    if (k.y > 144) { k.y = -2; k.x = rnd(256); }
  }
  if (wipe > 0) wipe--;
  f++;
}

function chrome() {
  print('COMPACTED ' + Y.year, 4, 3, 13);
  if (Y.login) right('@' + fit(Y.login, 24), 252, 3, 13);
  const w = scenes.length * 5;
  for (let i = 0; i < scenes.length; i++) rectfill(128 - w / 2 + i * 5, 138, 130 - w / 2 + i * 5, 140, i === S ? 10 : 5);
  if (S < scenes.length - 1 && blink()) print('→', 248, 136, 6);
  if (S > 0) print('←', 5, 136, 5);
}

function heading(s, sub, c = 6) {
  print(s, 8, 14, 7, 2);
  if (sub) print(fit(sub, 60), 8, 26, c);
}

// Earned traits, as gold ribbons along the bottom of the screen that shows them.
function ribbons(ids) {
  let x = 8;
  for (const s of D.traits) {
    if (!ids.includes(s.id)) continue;
    const label = '★ ' + s.title, w = textw(label) + 6;
    rectfill(x, 126, x + w, 133, 2); print(label, x + 3, 127, 10);
    x += w + 4;
  }
}

function _draw() {
  cls(1);
  scenes[S]();
  chrome();
  // Blinds open onto each new screen.
  if (wipe > 0) for (let y = 0; y < 144; y += 8) rectfill(0, y, 255, y + wipe - 1, 0);
}

// The opening: total tokens under the tree.
function title() {
  snow();
  rectfill(0, 126, 255, 143, 7);
  for (let k = 0; k < 44; k++) line(36 - k * 0.55, 80 + k, 36 + k * 0.55, 80 + k, k % 6 < 4 ? 3 : 11);
  rectfill(33, 124, 39, 130, 4);
  pset(36, 78, blink(3) ? 10 : 9); line(34, 79, 38, 79, 10); line(36, 76, 36, 80, 10);
  for (let k = 0; k < 7; k++) pset(26 + ((k * 37) % 21), 92 + k * 5, TREE_COLOURS[(k + (frame >> 4)) % 4]);
  [[198, 112, 14, 8], [214, 106, 20, 12], [236, 116, 12, 11]].forEach(([x, y, w, c]) => {
    rectfill(x, y, x + w, 128, c); rectfill(x + w / 2 - 1, y, x + w / 2, 128, 10); rectfill(x, y + 4, x + w, y + 5, 10);
  });
  center(D.started >= 0 ? 'YOUR HISTORY HERE STARTS IN ' + MONTH[D.started] : 'YOUR YEAR WITH CODING AGENTS', 30, 6);
  shadow(big(Y.tokens.total * ease(f / 45)) + D.aster, 42, 10, 4);
  center('TOKENS', 66, 7, 2);
  center(plural(Y.sessions, 'SESSION') + ' · ' + plural(Y.projects, 'PROJECT'), 82, 6);
  center(Y.tokens.billion_days > 0 ? plural(Y.tokens.billion_days, 'BILLION-TOKEN DAY')
    : plural(Y.prompt_days, 'DAY') + ' WITH AGENTS', 90, 6);
  if (Y.claude_pruned) center('* CLAUDE CODE MAY BE UNDERCOUNTED', 112, 13);
  if (blink()) center('PRESS → TO UNWRAP', 102, 7);
}

function months() {
  const m = Y.tokens.by_month, max = Math.max(1, ...m), B = D.billion.length;
  if (B) {
    heading('THE BILLION-A-MONTH CLUB', B === D.full.length
      ? B + ' FOR ' + D.full.length + ': EVERY FULL MONTH CLEARED A BILLION TOKENS'
      : B + ' FOR ' + D.full.length + ': ' + B + ' OF YOUR ' + D.full.length + ' FULL MONTHS CLEARED A BILLION');
  } else {
    heading('MONTH BY MONTH', plural(m.filter(v => v > 0).length, 'MONTH') + ' WITH AGENTS · PEAK ' +
      MON[D.peakMonth] + ' · ' + big(m[D.peakMonth]));
  }
  const cols = [8, 12, 11, 14];
  for (let i = 0; i < 12; i++) {
    const x = 22 + i * 18, h = Math.round((m[i] / max) * 78 * ease((f - i * 2) / 18));
    const lit = B ? m[i] >= 1e9 : m[i] > 0;
    if (h > 0) {
      const c = i === D.peakMonth && blink(3) ? 7 : lit ? cols[i % 4] : 5;
      bar(x, 124 - h, x + 13, 124, c, i === D.current);
      rectfill(x + 6, 124 - h, x + 7, 124, lit ? 10 : 6);
      if (h > 3) { pset(x + 5, 123 - h, 10); pset(x + 8, 123 - h, 10); pset(x + 4, 122 - h, 10); pset(x + 9, 122 - h, 10); }
    }
    print(MON[i], x + 1, 127, i === D.peakMonth ? 10 : 6);
  }
  if (B && max >= 1e9) {
    const y = 124 - Math.round((1e9 / max) * 78);
    for (let x = 18; x < 240; x += 4) pset(x, y, 10);
    print('1B', 6, y - 2, 10);
  }
}
months.part = 'months';
months.when = () => Y.tokens.by_month.some(v => v > 0);

// The highest token lines the year crossed, and when.
const MILES = [[1e6, '1M'], [1e7, '10M'], [1e8, '100M'], [1e9, '1B'], [5e9, '5B'], [1e10, '10B'], [1.5e10, '15B'],
  [2.5e10, '25B'], [5e10, '50B']];
function farther() {
  const m = Y.tokens.by_month, first = D.full[0], last = D.full[D.full.length - 1];
  const ratio = m[last] / m[first];
  heading('HOW FAR YOU CAME', ratio >= 1.2 ? ratio.toFixed(1) + '× BIGGER BY ' + MONTH[last] + '.'
    : plural(D.full.length, 'MONTH') + ' AND COUNTING.');
  print(big(m[first]) + ' IN ' + MONTH[first] + '. ' + big(m[last]) + ' IN ' + MONTH[last] + '.', 8, 33, 6);
  const reached = MILES.map(([at, label]) => [label, m.findIndex(v => v >= at)]).filter(([, i]) => i >= 0).slice(-4);
  line(16, 122, 240, 52, 7); line(16, 123, 240, 53, 6);
  reached.forEach(([label, i], k) => {
    const u = (k + 1) / (reached.length + 1), x = 16 + u * 224, y = 122 - u * 70;
    if (f < k * 8) return;
    line(x, y, x, y - 14, 4);
    rectfill(x + 1, y - 14, x + 9, y - 9, [8, 11, 12, 10][k]);
    print(label, x - textw(label) / 2, y - 22, 10);
    print(MON[i], x + 3, y + 3, 6);
  });
  // A sled climbs the slope.
  const u = ease(f / 90), x = 16 + u * 224, y = 122 - u * 70;
  rectfill(x - 6, y - 5, x + 2, y - 2, 8); line(x - 7, y - 1, x + 3, y - 1, 10); pset(x + 3, y - 2, 10);
  if (!reached.length) center('THE YEAR BEFORE THE FIRST MILLION', 70, 13);
}
farther.part = 'growth';
farther.when = () => D.full.length > 1 && Y.tokens.by_month[D.full[0]] > 0;

function grid(by, y0, levels, reveal, hot) {
  for (let i = 0; i < by.length; i++) {
    const col = Math.floor((i + D.offset) / 7), row = (i + D.offset) % 7;
    if (col > reveal) continue;
    const x = 22 + col * 4, y = y0 + row * 4;
    if (i > D.today) { pset(x + 1, y + 1, 5); continue; }
    const v = num(by[i]);
    let c = 0;
    if (v > 0) c = levels[1 + D.cuts.filter(t => v > t).length];
    if (hot && v >= hot) c = blink(3) ? 7 : 8;
    rectfill(x, y, x + 2, y + 2, c);
  }
}
function calendar() {
  const streak = Y.records.longest_streak;
  heading('DAY BY DAY', plural(Y.prompt_days, 'DAY') + ' WITH AGENTS · LONGEST RUN ' + streak +
    (Y.tokens.billion_days ? ' · ' + plural(Y.tokens.billion_days, 'DAY') + ' OVER 1B' : ''));
  const reveal = f * 2;
  for (let m = 0; m < 12; m++) {
    const d = Math.round((Date.UTC(Y.year, m, 1) - Date.UTC(Y.year, 0, 1)) / 864e5);
    print(MON[m][0], 22 + Math.floor((d + D.offset) / 7) * 4, 36, 13);
  }
  grid(Y.tokens.by_day, 44, [0, 3, 11, 10, 9], reveal, 1e9);
  print('AGENT TOKENS, UTC DAYS, MONDAY ON TOP', 22, 74, 6);
  if (Y.github && Y.github.total > 0) {
    grid(Y.github.by_day, 84, [0, 2, 13, 14, 15], reveal - 10, 0);
    print(fit('GITHUB @' + Y.github.logins.join(' + @') + ' · ' + plural(Y.github.total, 'CONTRIBUTION'), 56), 22, 114, 6);
  }
  ribbons(['streak']);
}
calendar.part = 'days';
calendar.when = () => Y.tokens.by_day.some(v => v > 0);

function records() {
  heading('PERSONAL RECORDS', 'YOUR OWN HIGH-WATER MARKS, ACROSS ' + plural(Y.prompt_days, 'DAY') + '.');
  const r = Y.records, cards = [];
  if (r.biggest_day) {
    const times = r.biggest_day[0] / D.typical;
    cards.push(['BIGGEST DAY', big(r.biggest_day[0]), date(r.biggest_day[1]) + (times >= 2 ? ' · ' + Math.round(times) + '× TYPICAL' : '')]);
  }
  if (r.streak_end && r.longest_streak > 0) cards.push(['LONGEST RUN', plural(r.longest_streak, 'DAY'), 'IN A ROW, THROUGH ' + date(r.streak_end)]);
  if (r.most_sessions_day && r.most_sessions_day[0] > 1) cards.push(['MOST SESSIONS IN A DAY', commas(r.most_sessions_day[0]), date(r.most_sessions_day[1])]);
  if (r.biggest_session > 0) cards.push(['BIGGEST SINGLE SESSION', big(r.biggest_session), 'TOKENS IN ONE CONVERSATION']);
  cards.forEach(([label, value, detail], i) => {
    const x = i % 2 ? 132 : 8, y = (i < 2 ? 36 : 80) + Math.round((1 - ease((f - i * 5) / 12)) * 120);
    rectfill(x, y, x + 115, y + 39, 7); rect(x + 2, y + 2, x + 113, y + 37, 8);
    for (let k = 4; k < 112; k += 6) pset(x + k, y + 2, 3);
    print(label, x + 6, y + 6, 5);
    print(fit(value, 13), x + 6, y + 15, 8, 2);
    print(fit(detail, 26), x + 6, y + 29, 1);
  });
}
records.part = 'records';
records.when = () => {
  const r = Y.records;
  return !!(r.biggest_day || (r.streak_end && r.longest_streak > 0) || (r.most_sessions_day && r.most_sessions_day[0] > 1) || r.biggest_session > 0);
};

function written() {
  const L = Y.lines;
  const parts = [plural(L.files, 'FILE')];
  if (Y.commits) parts.push(plural(Y.commits, 'COMMIT'));
  if (Y.pushes) parts.push(plural(Y.pushes, 'PUSH', 'PUSHES'));
  heading('WHAT GOT WRITTEN', parts.join(' · '));
  const k = ease(f / 40), n = v => (v >= 1e8 ? big(v) : commas(v));
  shadow('+' + n(L.added * k), 38, 11, 3);
  center('LINES ADDED', 60, 6);
  if (L.removed > 0) center('-' + n(L.removed * k) + ' REMOVED', 68, 8);
  const fm = L.formats.slice(0, 5), max = Math.max(1, ...fm.map(([, v]) => v));
  fm.forEach(([name, v], i) => {
    const y = 80 + i * 9, w = Math.round((v / max) * 110 * ease((f - 20 - i * 3) / 15));
    print(fit(name, 12), 40, y, 6);
    rectfill(92, y, 92 + w, y + 4, [11, 12, 14, 9, 10][i]);
    if (w > 0) print('+' + big(v), 96 + w, y, 13);
  });
}
written.part = 'lines';
written.when = () => Y.lines.added + Y.lines.removed > 0;

function subagents() {
  const s = Y.subagents, a = s.adopted;
  heading('YOUR AGENTS GOT AGENTS', a && D.habit >= 0
    ? 'IN USE BY ' + MONTH[+a.slice(5, 7) - 1] + '. BY ' + MONTH[D.habit] + ', PART OF ' + pct(s.share_by_month[D.habit]) + ' OF SESSIONS.'
    : a ? 'ALREADY IN USE IN ' + MONTH[+a.slice(5, 7) - 1] + '.' : 'FROM EXPERIMENT TO HABIT.');
  for (let i = 0; i < 12; i++) {
    const v = num(s.share_by_month[i]), h = Math.round(v * 50 * ease((f - i * 2) / 16));
    const x = 8 + i * 9;
    rectfill(x, 89, x + 6, 89, 5);
    if (h > 0) bar(x, 89 - h, x + 6, 89, v >= 0.4 ? 11 : 12, i === D.current);
    print(MON[i][0], x + 2, 92, i === D.habit ? 10 : 13);
  }
  print('SHARE OF SESSIONS', 8, 36, 13);
  print(plural(Y.multi_agent, 'SESSION') + ' FANNED OUT', 8, 101, 7);
  print(plural(D.tasks, 'TASK') + ' HANDED OFF', 8, 109, 7);
  const [w, wo] = Y.median_tokens;
  if (w > 0 && wo > 0) print(Math.round(w / wo) + '× MORE TOKENS A SESSION', 8, 117, 10);
  print('HOW YOU DID IT', 132, 36, 13);
  let y = 45;
  for (const [name, n] of Y.mechanisms.slice(0, 6)) {
    print(fit(name, 20), 132, y, 7); right(count(n), 250, y, 10); y += 8;
  }
  print('CHILD SESSIONS', 132, y, 7); right(count(Y.child_sessions), 250, y, 10);
  // A busy agent hands a present to a smaller one.
  const gx = 160 + ((f * 1.5) % 60);
  spr(['.666.', '6c6c6', '66666', '.6.6.'], 150, 112, 2);
  spr(['8a8', '888'], gx, 116, 2);
  spr(['.66.', 'c66c', '6666'], 222, 114, 2);
  ribbons(['handoff']);
}
subagents.part = 'subagents';
subagents.when = () => Y.multi_agent > 0;

function juggle() {
  const p = Y.parallel, j = per(p.during, p.prompts);
  heading('RUNNING IN PARALLEL', pct(j) + ' OF YOUR PROMPTS, MID-JUGGLE.');
  const n = Math.max(3, Math.min(13, p.peak ? p.peak[0] : 3));
  for (let i = 0; i < n; i++) {
    const a = frame / 18 + (i * 6.2832) / n;
    circfill(58 + Math.cos(a) * 34, 78 + Math.sin(a) * 30 - Math.abs(Math.cos(a)) * 8, 3, [8, 9, 10, 11, 12, 14, 15][i % 7]);
  }
  circfill(58, 84, 5, 15); rectfill(55, 90, 61, 112, 12); line(55, 94, 44, 86, 15); line(61, 94, 72, 86, 15);
  line(56, 112, 52, 122, 12); line(60, 112, 64, 122, 12);
  rectfill(53, 76, 63, 78, 8); pset(63, 75, 7);
  print(count(p.during), 116, 38, 10, 3);
  print('PROMPTS SENT WHILE SWITCHING', 116, 56, 6);
  print('BETWEEN SESSIONS INSIDE 30 MIN', 116, 63, 6);
  print(plural(p.days, 'DAY') + ' WITH PARALLEL SESSIONS', 116, 76, 7);
  print(plural(p.sessions, 'SESSION') + ' IN THE MIX', 116, 84, 7);
  if (p.peak) {
    print('PEAK: ' + plural(p.peak[0], 'SESSION') + ' AT ONCE', 116, 96, 14);
    print('ON ' + date(p.peak[1]), 116, 104, 6);
  }
  ribbons(['parallel']);
}
juggle.part = 'parallel';
juggle.when = () => Y.parallel.during > 0;

// Colour by when a skill joined: before this year, then each quarter.
const QUARTER = [13, 12, 11, 10, 14];
const quarter = s => (!s.new || !isDay(s.first) ? 0 : Math.ceil(+s.first.slice(5, 7) / 3));
function skillset() {
  const sk = Y.skills, fresh = sk.filter(s => s.new).length;
  heading('YOUR SKILL SET', plural(D.rotation, 'SKILL') + ' IN ROTATION.' +
    (fresh > 0 && fresh < sk.length ? ' ' + fresh + ' NEW THIS YEAR.' : ''));
  // The podium: second, first, third.
  const podium = [[1, 8, 28], [0, 46, 40], [2, 84, 20]];
  for (const [i, x, h] of podium) {
    const s = sk[i];
    if (!s) continue;
    const top = 112 - Math.round(h * ease((f - i * 4) / 14));
    rectfill(x, top, x + 34, 112, QUARTER[quarter(s)]);
    print(String(i + 1), x + 15, top + 3, 1, 1);
    const name = fit(s.name || 'A SKILL', 9);
    print(name, x + 17 - textw(name) / 2, top - 14, 7);
    const n = count(s.sessions);
    print(n, x + 17 - textw(n) / 2, top - 7, 10);
  }
  if (sk[0] && blink(3)) spr(['.a.', 'aaa', '.a.'], 62, 112 - 40 - 22);
  // The rest of the kit: named skills in rotation, coloured by when they joined.
  let x = 132, y = 38;
  for (const s of sk.slice(3)) {
    if (!s.name || s.sessions < 3) continue;
    const w = textw(fit(s.name, 14));
    if (x + w > 250) { x = 132; y += 7; }
    if (y > 92) break;
    print(fit(s.name, 14), x, y, QUARTER[quarter(s)]);
    x += w + 5;
  }
  const legend = [['EARLIER', 0], ['Q1', 1], ['Q2', 2], ['Q3', 3], ['Q4', 4]];
  x = 132;
  for (const [label, q] of legend) { rectfill(x, 102, x + 2, 104, QUARTER[q]); print(label, x + 4, 101, 6); x += textw(label) + 9; }
  const take = sk.slice(3).filter(s => s.new && s.sessions >= 5 && s.name).sort((a, b) => b.pace - a.pace)[0];
  const tried = sk.length - D.rotation;
  let ty = 118;
  if (take && isDay(take.first)) {
    print(fit('FASTEST TAKEOFF: ' + take.name + ', ABOUT ' + Math.round(take.pace) + ' A MONTH SINCE ' + MON[+take.first.slice(5, 7) - 1], 60), 8, ty, 14);
    ty += 8;
  }
  if (tried > 0) print('+ ' + plural(tried, 'OTHER') + ' YOU TRIED ONCE OR TWICE', 8, ty, 13);
}
skillset.part = 'skills';
skillset.when = () => Y.skills.length > 0;

function hour(h) { return h === 0 ? '12AM' : h === 12 ? '12PM' : h < 12 ? h + 'AM' : h - 12 + 'PM'; }
function primetime() {
  const h = Y.hour_of_week, max = Math.max(1, ...h), at = h.indexOf(Math.max(...h)), H = D.hours;
  const parts = [['MORNINGS ARE', 'MORNING', 6], ['AFTERNOONS ARE', 'AFTERNOON', 12], ['EVENINGS ARE', 'EVENING', 18],
    ['LATE NIGHTS ARE', 'SMALL HOURS', 0]].map(([a, b, from]) => [a, b, sum(H.slice(from, from + 6))]).sort((a, b) => b[2] - a[2]);
  heading('WHEN YOU WORK', parts[0][0] + ' YOUR PRIME TIME: ' + pct(per(parts[0][2], D.prompts)) + ' OF PROMPTS.');
  const ramp = [0, 2, 4, 8, 9, 10, 7];
  for (let d = 0; d < 7; d++) {
    print(DAY[d], 20, 38 + d * 8, 6);
    for (let hr = 0; hr < 24; hr++) {
      if (hr > f) continue;
      const v = h[d * 24 + hr], c = v ? ramp[1 + Math.min(5, Math.floor((v / max) * 6))] : 0;
      rectfill(40 + hr * 8, 36 + d * 8, 46 + hr * 8, 42 + d * 8, c);
    }
  }
  const x = 40 + (at % 24) * 8, y = 36 + Math.floor(at / 24) * 8;
  if (blink(3)) rect(x - 1, y - 1, x + 7, y + 7, 7);
  for (const hr of [0, 6, 12, 18]) print(hour(hr), 40 + hr * 8, 94, 13);
  print('BUSIEST HOUR ' + hour(D.busiest(H)) + ' · BUSIEST DAY ' + WEEKDAY[D.busiest(D.days)], 20, 104, 7);
  print(Y.placed_by_commit > 0 ? 'LOCAL CLOCK: ' + pct(Y.placed_by_commit) + " PLACED BY YOUR COMMITS' TIME ZONE"
    : "ON THIS COMPUTER'S TIME ZONE", 20, 112, 6);
  ribbons(['night', 'early', 'weekend']);
}
primetime.part = 'hours';
primetime.when = () => D.prompts > 0;

function github() {
  const g = Y.github, G = D.gh;
  heading('SHIPPING ALONGSIDE', fit('GITHUB @' + g.logins.join(' + @'), 60));
  print(count(g.total * ease(f / 30)), 8, 36, 11, 3);
  print('CONTRIBUTIONS', 8, 54, 6);
  print(plural(G.active, 'CONTRIBUTION DAY'), 8, 66, 7);
  print('LONGEST STREAK ' + plural(G.streak, 'DAY'), 8, 74, 7);
  print('ON ' + commas(G.both) + ' OF ' + plural(G.agentDays, 'AGENT DAY'), 8, 82, 7);
  print('YOU SHIPPED ON GITHUB TOO', 8, 89, 7);
  if (g.public_totals) {
    const [c, pr, r] = g.public_totals;
    print('PUBLIC: ' + plural(c, 'COMMIT') + ' · ' + plural(pr, 'PR'), 8, 101, 13);
    print(plural(r, 'REPOSITORY', 'REPOSITORIES'), 8, 108, 13);
  }
  const max = Math.max(1, ...G.months);
  for (let i = 0; i < 12; i++) {
    const x = 140 + i * 9, h = Math.round((G.months[i] / max) * 66 * ease((f - i * 2) / 16));
    if (h > 0) bar(x, 104 - h, x + 6, 104, G.months[i] === max ? 11 : 3, i === D.current);
    print(MON[i][0], x + 2, 107, 13);
  }
  print('BY MONTH', 140, 115, 6);
}
github.part = 'github';
github.when = () => !!(Y.github && Y.github.total > 0);

function clubs() {
  heading("CLUBS YOU'RE IN", plural(D.clubs.length, 'CLUB') + ' EARNED. FIXED LINES ANYONE CAN CHECK.');
  D.clubs.slice(0, 8).forEach((c, i) => {
    if (f < i * 4) return;
    const cx = 35 + (i % 4) * 62, y = i < 4 ? 36 : 80;
    hoop(cx, y + 11, c.kind);
    lines(c.label, 15).slice(0, 2).forEach((l, k) => print(l, cx - textw(l) / 2, y + 24 + k * 7, 7));
    const d = fit(c.detail, 15);
    print(d, cx - textw(d) / 2, y + 38, 13);
  });
}
clubs.part = 'clubs';
clubs.when = () => D.clubs.length > 0;

function standouts() {
  heading('WHAT STOOD OUT', 'EACH CLEARED 80% OF A FIXED LINE: JUDGEMENT CALLS, NOT RANKS.');
  D.traits.forEach((s, i) => {
    if (f < i * 5) return;
    const y = 36 + i * 13;
    print('★ ' + s.title, 8, y, blink(3) && i === 0 ? 7 : 10);
    print(fit(s.why, 50), 16, y + 6, 6);
    right(s.num, 248, y + 1, 11, 2);
  });
}
standouts.when = () => D.traits.length > 0;

function stocking(x, y, c, sway) {
  line(x + 4, 46, x + 4, y, 6);
  rectfill(x, y, x + 8, y + 14, c);
  rectfill(x + sway, y + 10, x + 13 + sway, y + 18, c);
  rectfill(x - 1, y, x + 9, y + 4, 7);
  pset(x + 2 + sway, y + 16, 7); pset(x + 10 + sway, y + 13, 7);
}
function crew() {
  heading('STOCKINGS FOR THE CREW', plural(Y.crew.length, 'AGENT') + ' · ' + plural(Y.sessions, 'SESSION'));
  rectfill(6, 40, 249, 45, 4); rectfill(6, 40, 249, 40, 15);
  const top = Y.crew.slice(0, 6), cols = [8, 3, 12, 14, 9, 13], x0 = 128 - top.length * 41 / 2;
  top.forEach(([name, n], i) => {
    const cx = x0 + i * 41 + 20;
    const y = 50 - Math.round((1 - ease((f - i * 4) / 14)) * 70);
    stocking(cx - 6, y, cols[i], Math.round(Math.sin((frame + i * 9) / 14) * 1.4));
    const nm = fit(name, 9) + (name === 'Claude Code' ? D.aster : '');
    print(nm, cx - textw(nm) / 2, 76, 7);
    const s = count(n);
    print(s, cx - textw(s) / 2, 84, 10);
  });
  const rest = Y.crew.slice(6);
  if (rest.length) print(fit('+ ' + rest.map(([n]) => n).join(' · '), 60), 8, 104, 6);
  ribbons(['crew']);
}
crew.part = 'crew';
crew.when = () => Y.crew.length > 0;

function models() {
  heading('WHERE THE TOKENS WENT', 'THE MODELS DOING THE LIFTING');
  const top = Y.models.slice(0, 6), max = Math.max(1, ...top.map(([, n]) => n)), cols = [12, 14, 11, 9, 10, 8];
  top.forEach(([name, n], i) => {
    const y = 36 + i * 15, w = Math.round((n / max) * 180 * ease((f - i * 3) / 20));
    print(fit(String(name).replace(/^[^/]+\//, ''), 40), 8, y, 7);
    rectfill(8, y + 7, 8 + w, y + 10, cols[i]);
    if (w > 0) print(big(n), 12 + w, y + 6, 6);
  });
}
models.part = 'models';
models.when = () => Y.models.length > 0;

function receipts() {
  const r = Y.receipts, local = r.commit ?? 0, day = r.github_day ?? 0, total = local + day + r.self_reported;
  heading('RECEIPTS', 'EACH SESSION COUNTS ONCE, AT THE STRONGEST LEVEL.');
  const y0 = 34 + Math.round((1 - ease(f / 16)) * 100);
  rectfill(20, y0, 235, y0 + 90, 7);
  for (let x = 20; x < 236; x += 4) { pset(x, y0 + 91, 7); pset(x + 1, y0 + 92, 7); pset(x + 2, y0 + 91, 7); }
  // One bar, split by level.
  let x = 28;
  for (const [n, c] of [[local, 11], [day, 12], [r.self_reported, 13]]) {
    const w = Math.round(per(n, total) * 200);
    if (w > 0) rectfill(x, y0 + 5, x + w - 1, y0 + 11, c);
    x += w;
  }
  const row = (y, c, label, value) => {
    rectfill(28, y + 1, 30, y + 3, c);
    print(fit(label, 40), 34, y, 1);
    right(value, 228, y, 1);
  };
  row(y0 + 17, 11, r.commit == null ? 'LOCAL GIT NOT CHECKED' : 'MATCHED TO YOUR COMMITS', r.commit == null ? '-' : pct(per(local, total)) + ' · ' + commas(local));
  if (r.commit != null && r.by_saved_id) print(fit('  ' + commas(r.by_saved_id) + ' THROUGH COMMIT IDS SAVED IN SESSION HISTORY', 48), 34, y0 + 24, 5);
  row(y0 + 32, 12, r.github_day == null ? 'GITHUB DAYS NOT CHECKED' : 'ON DAYS WITH GITHUB ACTIVITY', r.github_day == null ? '-' : pct(per(day, total)) + ' · ' + commas(day));
  row(y0 + 40, 13, 'SELF-REPORTED', pct(per(r.self_reported, total)) + ' · ' + commas(r.self_reported));
  for (let k = 28; k < 228; k += 3) pset(k, y0 + 49, 5);
  wrap('SELF-REPORTED: EVERY NUMBER HERE COMES FROM YOUR OWN LOGS ON THIS COMPUTER. A COMMIT MATCH IS CONSISTENT WITH YOUR GIT HISTORY, NOT PROOF. GITHUB DAYS ARE COARSE.', 28, y0 + 53, 2, 50, 5);
}
receipts.when = () => (Y.receipts.commit ?? 0) + (Y.receipts.github_day ?? 0) + Y.receipts.self_reported > 0;

function coverage() {
  heading('COVERAGE', 'ONLY HISTORY STILL ON THIS MACHINE COUNTS.');
  const start = Y.year + '-01-01', rows = Y.claude_pruned ? 6 : 10;
  for (let m = 0; m < 12; m++) print(MON[m][0], 108 + m * 11.5, 36, 13);
  Y.coverage.slice(0, rows).forEach(([name, first], i) => {
    const y = 44 + i * 8, late = isDay(first) && first > start && +first.slice(0, 4) === Y.year;
    print(fit(name, 12) + (name === 'Claude Code' ? D.aster : ''), 8, y, 7);
    print(late ? 'FROM ' + date(first) : 'BEFORE JAN', 60, y, late ? 9 : 6);
    const from = late ? Math.round((Date.UTC(Y.year, +first.slice(5, 7) - 1, +first.slice(8, 10)) - Date.UTC(Y.year, 0, 1)) / 864e5) : 0;
    const x0 = 108 + Math.round((from / D.N) * 138), x1 = 108 + Math.round((Math.max(from, D.today) / D.N) * 138);
    rectfill(x0, y + 1, x0 + Math.round((x1 - x0) * ease((f - i * 3) / 20)), y + 3, late ? 9 : 11);
  });
  if (Y.coverage.length > rows) print('+ ' + plural(Y.coverage.length - rows, 'MORE AGENT'), 8, 44 + rows * 8, 6);
  if (Y.claude_pruned) {
    const keep = Y.claude_keep_days ?? 30;
    const y = wrap('* CLAUDE CODE DELETES TRANSCRIPTS OLDER THAN ' + keep + ' DAYS' + (Y.claude_keep_days == null ? ' BY DEFAULT' : '') +
      ', SO EARLIER CLAUDE CODE WORK MAY BE MISSING.', 8, 100, 14, 60, 2);
    wrap('TO KEEP IT: "CLEANUPPERIODDAYS": 3650 IN ~/.CLAUDE/SETTINGS.JSON', 8, y + 1, 6, 60, 2);
  }
}
coverage.when = () => Y.coverage.length > 0 || Y.claude_pruned;

function end() {
  snow(10);
  // Santa's sleigh, pulled across by one reindeer.
  const sx = ((f * 1.2) % 340) - 60, sy = 18 + Math.sin(f / 12) * 3;
  spr(['.4...4', '..444.', '4444..', '.4.4..'], sx + 30, sy, 1);
  line(sx + 18, sy + 3, sx + 30, sy + 2, 6);
  spr(['8888888', '88f8888', '.88888.', 'a.....a', '.aaaaa.'], sx, sy - 1, 2);
  shadow("THAT'S YOUR " + Y.year + '.', 40, 7, 2);
  shadow('COMPACTED', 58, 10, 4);
  center('THIS PAGE IS A CART. REMIX IT.', 92, 6);
  center('MAKE YOURS AT COMPACTED.DEV', 102, 12);
  if (blink()) center('X: PLAY AGAIN', 118, 7);
}
