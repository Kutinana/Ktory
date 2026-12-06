import { readFile } from 'node:fs/promises';
import { createKtoryWasm as loadRuntime, KtoryError } from './index.js';

export { KtoryError };

export async function createKtoryWasm(source = new URL('./ktory_wasm.wasm', import.meta.url)) {
  if (source instanceof URL && source.protocol === 'file:') {
    try {
      source = await readFile(source);
    } catch (cause) {
      throw new KtoryError('WASM_LOAD', cause.message, { cause });
    }
  }
  return loadRuntime(source);
}
