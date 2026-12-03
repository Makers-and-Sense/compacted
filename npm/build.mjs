// Make the npm packages for one release from the built binaries.
// Usage: node npm/build.mjs VERSION DIST OUT
//   DIST holds compacted-darwin-arm64, compacted-darwin-x64, compacted-linux-arm64,
//   compacted-linux-x64 and compacted-windows-x64.exe, as the release workflow builds them. OUT receives compacted/ and one compacted-<platform>/ per binary.
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [version, dist, out] = process.argv.slice(2);
if (!/^\d+\.\d+\.\d+(-[\w.]+)?$/.test(version ?? '') || !dist || !out) {
  console.error('Usage: node npm/build.mjs VERSION DIST OUT');
  process.exit(1);
}
const here = dirname(fileURLToPath(import.meta.url));
const repository = { type: 'git', url: 'git+https://github.com/Makers-and-Sense/compacted.git' };
const platforms = [
  ['darwin-arm64', 'darwin', 'arm64', 'compacted'],
  ['darwin-x64', 'darwin', 'x64', 'compacted'],
  ['linux-arm64', 'linux', 'arm64', 'compacted'],
  ['linux-x64', 'linux', 'x64', 'compacted'],
  ['windows-x64', 'win32', 'x64', 'compacted.exe'],
];
const optionalDependencies = {};
for (const [name, os, cpu, file] of platforms) {
  const from = join(dist, `compacted-${name}${file.endsWith('.exe') ? '.exe' : ''}`);
  if (!existsSync(from)) {
    console.error(`missing ${from}`);
    process.exit(1);
  }
  const dir = join(out, `compacted-${name}`);
  mkdirSync(join(dir, 'bin'), { recursive: true });
  copyFileSync(from, join(dir, 'bin', file));
  chmodSync(join(dir, 'bin', file), 0o755);
  writeFileSync(join(dir, 'package.json'), JSON.stringify({
    name: `compacted-${name}`, version, description: `The compacted binary for ${os} ${cpu}.`,
    license: 'MIT', author: 'compacted.dev', repository, os: [os], cpu: [cpu], files: ['bin'],
  }, null, 2) + '\n');
  writeFileSync(join(dir, 'README.md'), `The compacted binary for ${os} ${cpu}, used by [compacted](https://www.npmjs.com/package/compacted).\n`);
  optionalDependencies[`compacted-${name}`] = version;
}
const main = join(out, 'compacted');
cpSync(join(here, 'compacted'), main, { recursive: true });
writeFileSync(join(main, 'package.json'), JSON.stringify({
  name: 'compacted', version, description: 'Your year with coding agents, stitched into one page. Made on your machine.',
  license: 'MIT', author: 'compacted.dev', repository, homepage: 'https://compacted.dev',
  keywords: ['coding-agents', 'claude-code', 'codex', 'year-in-review', 'wrapped'],
  bin: { compacted: 'bin/compacted.js' }, files: ['bin', 'README.md'],
  engines: { node: '>=18' }, optionalDependencies,
}, null, 2) + '\n');
console.log(`npm packages for ${version} in ${out}`);
