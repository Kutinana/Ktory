import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { gzipSync, brotliCompressSync, constants } from 'node:zlib';
import { buildReaderWasm } from './reader-assets.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const args = process.argv.slice(2);
const files = args.filter(arg => !arg.startsWith('-'));
if (files.length > 1 || args.some(arg => arg.startsWith('-') && arg !== '--json')) {
  throw new Error('Usage: node scripts/rust-wasm-size.mjs [--json] [ktory_wasm.wasm]');
}
const wasm = files[0] ?? buildReaderWasm(root);
const bytes = readFileSync(wasm);
const results = {
  budget: 173 * 1024,
  wasm: {
    raw: bytes.length,
    gzip: gzipSync(bytes, { level: 9 }).length,
    brotli: brotliCompressSync(bytes, { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length,
  },
};

if (args.includes('--json')) console.log(JSON.stringify(results));
else {
  console.log(wasm);
  for (const [kind, bytes] of Object.entries(results.wasm)) {
    console.log(`  ${kind}: ${bytes} bytes (${(bytes / 1024).toFixed(2)} KiB)`);
  }
  console.log(`Brotli budget: below ${results.budget} bytes (${results.budget / 1024} KiB)`);
}
if (results.wasm.brotli >= results.budget) {
  console.error('WASM Brotli budget exceeded.');
  process.exitCode = 1;
}
