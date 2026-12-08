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

在安装目录运行 `node node_modules/ktory-wasm/examples/node.mjs`。浏览器示例位于同目录的 `examples/browser.html`，通过 HTTP 打开即可交互。

收到新拍时，从 `outputEvents` 取出内容和令牌，开始显示。整句显示完后调用 `printed(presentationId, sessionId)`，点击或按空格时调用 `click(presentationId, sessionId)`。每帧或定时调用 `tick(deltaSeconds, sessionId, sourcePositions?)` 一次，同时推进故事时钟。

按顺序处理 `presentationEvents`，用 `fastForward` 快显整句，用 `hide` 隐藏对应内容并调用 `releaseOutput`。从会话（Main）或轨道的 `timing` 读取阶段、倒计时和 `canClick` 来显示提示。宿主自动播放可在打完后调用 `requestAdvance(presentationId, sessionId)`，仍受最短停留时间限制。

默认会话将未知表达式作为一批 `evaluationRequests` 交付。使用 `provideEvaluations(sessionId, answers)` 一次性答复。**条件求值不得改变游戏状态。** 批次可能包含最终未使用的表达式。

从 `payload.text.primary`、`payload.text.secondary` 等语言值读取 `content` 和可选的 `segments`。片段按显示顺序依次包含 `text`、`tag` 与 `endTag`。

时钟、快照、Linter 与资源路径详见 [包使用指南](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md)。
