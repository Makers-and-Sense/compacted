// Night Shift — original 114 BPM dance-funk loop. Paste this below your cart code.
// Eight bars of sixteenth notes. Offsets are semitones from C4; [note, length] holds a note.
{
  const r = null;
  const hook = [
    [r, r, 18, r, 21, r, 18, 16, r, 13, r, 16, [18, 2], r, r, r],
    [r, 13, r, 16, r, 18, r, 21, r, r, 23, 21, [18, 2], r, 16, r],
    [r, r, 18, r, 21, r, 18, 16, r, 14, r, 16, [18, 2], r, r, r],
    [r, 14, r, 16, r, 18, r, 21, 23, r, 21, r, [16, 2], r, r, r],
    [r, r, 18, r, 21, r, 18, 16, r, 13, r, 16, [18, 2], r, 21, r],
    [r, 13, r, 16, r, 18, r, 21, r, r, 25, 23, [21, 2], r, 18, r],
    [r, r, 16, r, 18, r, 16, 14, r, 11, r, 14, [16, 2], r, r, r],
    [r, 11, r, 14, r, 16, r, 18, r, 21, r, 18, 16, r, 13, r],
  ];
  const bassBar = root => [root, r, root + 12, r, r, root, r, root + 7, root + 10, r, root + 7, r, root, r, root + 12, r];
  const bass = [-18, -18, -22, -20, -18, -18, -25, -20].map(bassBar);
  bass[7][14] = -17; // lead back into F# on the downbeat
  const stab = n => [r, r, [n, 0.5], r, r, r, [n, 0.75], r, r, r, [n, 0.5], r, r, [n, 0.5], r, r];
  const drums = bar => Array.from({ length: 8 }, () => bar).flat();
  const kick = [-29, r, r, r, r, r, -29, r, -29, r, r, -29, r, r, r, r];
  const snare = [r, r, r, r, [0, 0.75], r, r, r, r, r, r, r, [0, 0.75], r, r, r];
  const hat = [r, [0, 0.2], [0, 0.4], r, r, r, [0, 0.45], [0, 0.2], r, r, [0, 0.4], r, r, [0, 0.2], [0, 0.5], [0, 0.2]];
  music([
    { wave: 'square', volume: 0.13, notes: hook.flat() },
    { wave: 'triangle', volume: 0.26, notes: bass.flat() },
    { wave: 'square', volume: 0.045, notes: [9, 9, 9, 11, 9, 9, 6, 8].flatMap(stab) },
    { wave: 'square', volume: 0.035, notes: [13, 13, 14, 14, 13, 13, 14, 11].flatMap(stab) },
    { wave: 'triangle', volume: 0.35, notes: drums(kick) },
    { wave: 'noise', volume: 0.22, notes: drums(snare) },
    { wave: 'noise', volume: 0.13, notes: drums(hat) },
  ], 60 / 114 / 4);
}
