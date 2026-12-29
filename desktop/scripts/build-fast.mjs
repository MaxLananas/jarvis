import { spawn } from 'node:child_process';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const bin = (name) => join(root, 'node_modules', '.bin', process.platform === 'win32' ? name + '.cmd' : name);

function run(cmd, args) {
  return new Promise((res) => {
    const child = spawn(cmd, args, { cwd: root, stdio: 'inherit', shell: process.platform === 'win32' });
    child.on('close', (code) => res(code ?? 1));
    child.on('error', () => res(1));
  });
}

const t0 = performance.now();
const [tscCode, viteCode] = await Promise.all([
  run(bin('tsc'), ['--noEmit']),
  run(bin('vite'), ['build']),
]);
const dt = ((performance.now() - t0) / 1000).toFixed(2);
console.log('desktop build (parallel tsc+vite): ' + dt + 's');
process.exit(tscCode !== 0 ? tscCode : viteCode);
