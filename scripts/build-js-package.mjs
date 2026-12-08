import { copyFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { buildFullWasm } from './reader-assets.mjs';

const root = new URL('../', import.meta.url);
const pkg = new URL('packages/ktory-wasm/', root);
copyFileSync(buildFullWasm(fileURLToPath(root)), new URL('ktory_wasm.wasm', pkg));
copyFileSync(new URL('LICENSE', root), new URL('LICENSE', pkg));
