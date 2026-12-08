---
title: JavaScript と TypeScript
sidebar:
  order: 4
---

ブラウザー、Node.js、Electron から `ktory-wasm` で Rust コアを利用できます。パッケージには WASM、ES モジュール、型定義が含まれます。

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

インストール先で `node node_modules/ktory-wasm/examples/node.mjs` を実行します。ブラウザーで操作するにはパッケージ内の `examples/browser.html` を HTTP で開きます。

表示時に取得した両方の ID を渡します。

既定では、未解決の式が `evaluationRequests` の 1 バッチとして返ります。`provideEvaluations(sessionId, answers)` で一括して答えます。**条件評価でゲーム状態を変更してはいけません。** 最終的に使われない条件も評価対象に含まれます。

`payload.text.primary`、`payload.text.secondary` など、言語ごとの出力から `content` と任意の `segments` を読み取ります。断片は表示順に並び、種類は `text`、`tag`、`endTag` です。

時計、スナップショット、Lint、アセットの配置は次のガイドを参照してください。 [パッケージガイド](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md)。
