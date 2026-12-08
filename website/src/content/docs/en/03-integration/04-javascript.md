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

const session = (await createKtoryWasm()).createSession();
try {
  const first = await session.start(': Hello! .next(2)\n: Welcome aboard.');
  console.log(first.payload.content);
  await session.printed(first.presentationId, first.sessionId);
  const second = await session.tick(2, first.sessionId);
  console.log(second.payload.content);
  await session.printed(second.presentationId, second.sessionId);
} finally {
  session.dispose();
}
```

Run `node node_modules/ktory-wasm/examples/node.mjs` in the project where you installed the package. Serve its `examples/browser.html` over HTTP to try the interactive version.

When a new beat arrives, read its content and token from `outputEvents` and start rendering. Call `printed(presentationId, sessionId)` when the line is fully visible. Send clicks and spacebar presses to `click(presentationId, sessionId)`. Call `tick(deltaSeconds, sessionId, sourcePositions?)` once per frame or timer interval to advance presentation and story clocks together.

Process `presentationEvents` in order. Reveal the full text on `fastForward`, and hide the matching display on `hide` before calling `releaseOutput`. Use `timing` on the session (Main) or lane to show phases, countdowns and `canClick` hints. For host autoplay, call `requestAdvance(presentationId, sessionId)` after printing. The minimum hold still applies.

By default, the session returns unknown expressions in one batch of `evaluationRequests`. Answer the complete batch with `provideEvaluations(sessionId, answers)`. **Condition evaluation must not mutate game state.** A batch can include expressions whose results are never used.

Read `content` and optional `segments` from values such as `payload.text.primary` and `payload.text.secondary`. The ordered fragments have kinds `text`, `tag`, and `endTag`.

For clocks, snapshots, lint and asset URLs, see [the package guide](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md).
