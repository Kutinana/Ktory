import { spawnSync } from 'node:child_process';
import { readFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync, brotliCompressSync, constants } from 'node:zlib';

const root = fileURLToPath(new URL('../', import.meta.url));
const build = spawnSync('cargo', ['build', '-p', 'ktory-wasm', '--release', '--target', 'wasm32-unknown-unknown'], {
  cwd: root, stdio: ['ignore', 'inherit', 'inherit']
});
if (build.error || build.status !== 0) {
  if (build.error) console.error(build.error.message);
  process.exit(build.status || 1);
}

const wasm = join(root, 'target', 'wasm32-unknown-unknown', 'release', 'ktory_wasm.wasm');
const sizes = bytes => ({
  raw: bytes.length,
  gzip: gzipSync(bytes, { level: 9 }).length,
  brotli: brotliCompressSync(bytes, { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length,
});
const results = { budget: 300 * 1024, wasm: sizes(readFileSync(wasm)) };
const probe = spawnSync('wasm-opt', ['--version'], { stdio: 'ignore' });
if (probe.status === 0) {
  const temp = mkdtempSync(join(tmpdir(), 'ktory-wasm-'));
  try {
    const optimized = join(temp, 'optimized.wasm');
    const opt = spawnSync('wasm-opt', ['-Oz', wasm, '-o', optimized], { stdio: 'inherit' });
    if (opt.status !== 0) process.exitCode = 1;
    else results.wasmOpt = sizes(readFileSync(optimized));
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}
if (process.argv.includes('--json')) console.log(JSON.stringify(results));
else {
  for (const [name, result] of Object.entries(results)) {
    if (name === 'budget') continue;
    console.log(name);
    for (const [kind, bytes] of Object.entries(result)) console.log(`  ${kind}: ${bytes} bytes (${(bytes / 1024).toFixed(2)} KB)`);
  }
  console.log(`Brotli budget: ${results.budget} bytes (300 KB)`);
}
if (results.wasm.brotli > results.budget) {
  console.error('WASM Brotli budget exceeded.');
  process.exitCode = 1;
}
