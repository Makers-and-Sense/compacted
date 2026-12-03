#!/usr/bin/env node
// Run the prebuilt compacted binary for this computer with the same arguments.
'use strict';
const { spawnSync } = require('node:child_process');

const names = {
  'darwin-arm64': 'darwin-arm64',
  'darwin-x64': 'darwin-x64',
  'linux-arm64': 'linux-arm64',
  'linux-x64': 'linux-x64',
  'win32-x64': 'windows-x64',
};
const here = `${process.platform}-${process.arch}`;
const name = names[here];
let bin;
try {
  bin = require.resolve(`compacted-${name}/bin/compacted${process.platform === 'win32' ? '.exe' : ''}`);
} catch {
  console.error(name
    ? `The compacted-${name} package is missing. Reinstall without --omit=optional or --no-optional.`
    : `compacted has no build for ${here} yet. Supported: macOS, Linux and Windows on x64, and macOS and Linux on arm64.`);
  process.exit(1);
}
const run = spawnSync(bin, process.argv.slice(2), { stdio: 'inherit' });
if (run.error) {
  console.error(run.error.message);
  process.exit(1);
}
process.exit(run.status ?? 1);
