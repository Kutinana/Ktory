---
title: JavaScript 与 TypeScript
sidebar:
  order: 4
---

使用 `ktory-wasm` 在浏览器、Node.js 或 Electron 中运行同一套 Rust 核心。包内包含 WASM、ESM 和类型声明。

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

在安装目录运行 `node node_modules/ktory-wasm/examples/node.mjs`。浏览器示例位于同目录的 `examples/browser.html`，通过 HTTP 打开即可交互。

将显示时捕获的两个 ID 一起传回。

默认会话将未知表达式作为一批 `evaluationRequests` 交付。使用 `provideEvaluations(sessionId, answers)` 一次性答复。**条件求值不得改变游戏状态。** 批次可能包含最终未使用的表达式。

从 `payload.text.primary`、`payload.text.secondary` 等语言值读取 `content` 和可选的 `segments`。片段按显示顺序依次包含 `text`、`tag` 与 `endTag`。

时钟、快照、Linter 与资源路径详见 [包使用指南](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md)。
