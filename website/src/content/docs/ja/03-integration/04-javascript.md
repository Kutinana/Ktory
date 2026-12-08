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

インストール先で `node node_modules/ktory-wasm/examples/node.mjs` を実行します。ブラウザーで操作するにはパッケージ内の `examples/browser.html` を HTTP で開きます。

新しいビートが届いたら、`outputEvents` から本文とトークンを取得して表示を始めます。全文を表示したら `printed(presentationId, sessionId)`、クリックやスペースキーでは `click(presentationId, sessionId)` を呼びます。フレームごと、またはタイマーの間隔ごとに `tick(deltaSeconds, sessionId, sourcePositions?)` を一度呼ぶと、表示タイマーとストーリーの時計が同時に進みます。

`presentationEvents` は順に処理します。`fastForward` では全文を即時表示し、`hide` では対象の表示を消してから `releaseOutput` を呼びます。セッション（Main）またはレーンの `timing` にある状態、残り時間、`canClick` を使って案内を表示します。ホスト側で自動再生する場合は表示完了後に `requestAdvance(presentationId, sessionId)` を呼びます。最短待機時間は引き続き適用されます。

既定では、未解決の式が `evaluationRequests` の 1 バッチとして返ります。`provideEvaluations(sessionId, answers)` で一括して答えます。**条件評価でゲーム状態を変更してはいけません。** 最終的に使われない条件も評価対象に含まれます。

`payload.text.primary`、`payload.text.secondary` など、言語ごとの出力から `content` と任意の `segments` を読み取ります。断片は表示順に並び、種類は `text`、`tag`、`endTag` です。

時計、スナップショット、Lint、アセットの配置は次のガイドを参照してください。 [パッケージガイド](https://github.com/Kutinana/Ktory/blob/main/packages/ktory-wasm/README.md)。
