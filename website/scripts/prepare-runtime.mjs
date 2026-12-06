import { createHash } from 'node:crypto';
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';

// An immutable build from the Reader release workflow. Update both values together.
const release = '0a61b010ff1ea2c7b42656dcf4d76b90efdfe3aa';
const sha256 = '939277c09fd7510db645d8ee05e9bc2ef0610b5544d2baf754d8a524d3943092';
const directory = new URL('../.ktory/', import.meta.url);
const file = new URL('ktory_wasm.wasm', directory);
const digest = bytes => createHash('sha256').update(bytes).digest('hex');

export async function prepareRuntime() {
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
  await mkdir(directory, { recursive: true });
  const temp = new URL(`ktory_wasm.${process.pid}.tmp`, directory);
  await writeFile(temp, bytes);
  await rename(temp, file);
}
