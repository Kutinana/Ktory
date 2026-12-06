---
title: JavaScript と TypeScript
sidebar:
  order: 4
---

ブラウザー、Node.js、Electron から `ktory-wasm` で Rust コアを利用できます。パッケージには WASM、ES モジュール、型定義が含まれます。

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

インストール先で `node node_modules/ktory-wasm/examples/node.mjs` を実行します。ブラウザーで操作するにはパッケージ内の `examples/browser.html` を HTTP で開きます。

表示時に取得した両方の ID を渡します。未知の条件では既定でホストの応答を待ちます。時計、スナップショット、Lint、アセットの配置は次のガイドを参照してください。 [パッケージガイド](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md)。
