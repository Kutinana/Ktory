---
title: JavaScript 与 TypeScript
sidebar:
  order: 4
---

使用 `ktory-wasm` 在浏览器、Node.js 或 Electron 中运行同一套 Rust 核心。包内包含 WASM、ESM 和类型声明。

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

在安装目录运行 `node node_modules/ktory-wasm/examples/node.mjs`。浏览器示例位于同目录的 `examples/browser.html`，通过 HTTP 打开即可交互。

将显示时捕获的两个 ID 一起传回。未知条件默认等宿主答复。时钟、快照、Linter 与资源路径详见 [包使用指南](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md)。
