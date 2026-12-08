---
title: JavaScript and TypeScript
sidebar:
  order: 4
---

Use `ktory-wasm` to run the Rust core in browsers, Node.js or Electron. The package includes the WASM binary, ES modules and type declarations.

```sh
npm install ktory-wasm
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

Pass both IDs captured when rendering the beat.

By default, the session returns unknown expressions in one batch of `evaluationRequests`. Answer the complete batch with `provideEvaluations(sessionId, answers)`. **Condition evaluation must not mutate game state.** A batch can include expressions whose results are never used.

Read `content` and optional `segments` from values such as `payload.text.primary` and `payload.text.secondary`. The ordered fragments have kinds `text`, `tag`, and `endTag`.

For clocks, snapshots, lint and asset URLs, see [the package guide](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md).
