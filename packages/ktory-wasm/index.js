import { createKtoryWasm as loadRuntime } from './ktory-wasm.js';

export { KtoryError } from './ktory-wasm.js';

// Games supply their own world state when a condition needs evaluation.
export function createKtoryWasm(source) {
  return loadRuntime(source, 0);
}
