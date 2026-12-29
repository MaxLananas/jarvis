// Rebuilds the frontend only when a source file is newer than the last build in dist/.
// Usage: node scripts/build-if-needed.mjs [--force]
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const dist = join(root, 'dist');
const force = process.argv.includes('--force');

function newest(target) {
  let best = 0;
  if (!existsSync(target)) return best;
  const stat = statSync(target);
  if (stat.isFile()) return stat.mtimeMs;
  for (const entry of readdirSync(target)) {
    const value = newest(join(target, entry));
    if (value > best) best = value;
  }
  return best;
}

const inputs = ['src', 'index.html', 'package.json', 'vite.config.ts', 'tsconfig.json']
  .map((name) => join(root, name))
  .filter((path) => existsSync(path));
const sourceTime = inputs.reduce((best, path) => Math.max(best, newest(path)), 0);
const outputTime = newest(join(dist, 'index.html'));

if (!force && outputTime > 0 && outputTime >= sourceTime) {
  console.log('Frontend is up to date — skipping the build (use --force to rebuild).');
  process.exit(0);
}

const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';
const result = spawnSync(npm, ['run', 'build'], { cwd: root, stdio: 'inherit', shell: process.platform === 'win32' });
process.exit(result.status ?? 1);
