import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildReaderWasm } from '../../scripts/reader-assets.mjs';

// An immutable build from the Reader release workflow. Update both values together.
const release = 'a4110ed54cb41caf66c180853fe3136d5867433b';
const sha256 = '71c31b3543eb3c177a70c553fd21cb05deff7c999aa2a717b970711e08b36c22';
const directory = new URL('../.ktory/', import.meta.url);
const file = new URL('ktory_wasm.wasm', directory);
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const root = fileURLToPath(new URL('../../', import.meta.url));

async function writeRuntime(bytes) {
  await mkdir(directory, { recursive: true });
  const temp = new URL(`ktory_wasm.${process.pid}.tmp`, directory);
  await writeFile(temp, bytes);
  await rename(temp, file);
}

export function hasLocalRuntime() {
  if (process.env.KTORY_DEMO_WASM) return true;
  if (process.env.VERCEL) return false;
  const tools = join(root, 'scripts', 'reader-tools');
  if (!existsSync(join(tools, 'node_modules', 'binaryen', 'bin', 'wasm-opt'))) return false;
  const sysroot = spawnSync('rustc', ['--print', 'sysroot'], {
    cwd: tools, encoding: 'utf8'
  });
  return sysroot.status === 0 && existsSync(join(sysroot.stdout.trim(), 'lib', 'rustlib', 'src', 'rust', 'library'));
}

export async function prepareRuntime() {
  if (hasLocalRuntime()) {
    const localPath = process.env.KTORY_DEMO_WASM || buildReaderWasm(root);
    const bytes = await readFile(localPath);
    if (!WebAssembly.validate(bytes)) throw new Error(`Invalid local demo WASM at ${localPath}`);
    await writeRuntime(bytes);
    return;
  }
  try {
    if (digest(await readFile(file)) === sha256) return;
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  const url = `https://raw.githubusercontent.com/Kutinana/Ktory/${release}/ktory_wasm.wasm`;
  const response = await fetch(url, { signal: AbortSignal.timeout(60_000) });
  if (!response.ok) throw new Error(`Reader WASM download failed (HTTP ${response.status}) at ${url}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (digest(bytes) !== sha256) throw new Error(`Reader WASM SHA-256 mismatch at ${url}`);
  await writeRuntime(bytes);
}
