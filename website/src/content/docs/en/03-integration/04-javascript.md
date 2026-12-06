---
title: JavaScript and TypeScript
sidebar:
  order: 4
---

Use `ktory-wasm` to run the Rust core in browsers, Node.js or Electron. The package includes the WASM binary, ES modules and type declarations.

```sh
npm install https://github.com/Kutinana/Ktory/releases/download/js-v0.1.0/ktory-wasm-0.1.0.tgz
```

```js
import { createKtoryWasm } from 'ktory-wasm';

const runtime = await createKtoryWasm();
const session = runtime.createSession();
try {
  const first = await session.start(': Hello!\n: Welcome aboard.');
  console.log(first.payload.content);
  const second = await session.step(first.presentationId, first.sessionId);
  console.log(second.payload.content);
} finally {
  session.dispose();
}
```

Run `node node_modules/ktory-wasm/examples/node.mjs` in the project where you installed the package. Serve its `examples/browser.html` over HTTP to try the interactive version.

Pass both IDs captured when rendering the beat. Unknown conditions wait for host answers by default. For clocks, snapshots, lint and asset URLs, see [the package guide](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md).
