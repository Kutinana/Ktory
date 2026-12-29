---
title: Unity の C# API
description: 共有コア API、評価の拡張とホストの時間制御
sidebar:
  order: 2
---

Unity の UPM パッケージには `Ktory.Core` マネージドアセンブリと Rust ネイティブプラグインが含まれます。独立した .NET コアは提供を終了しました。自分で作成したシーケンサーは `using var` または `Dispose()` で解放してください。[Unity パッケージの導入](/ja/03-integration/01-unity-upm/)

| 操作 | API と結果 |
| --- | --- |
| 解析 | `KtoryParser.Parse(source)` が `KtoryFile` を返す |
| 作成 | `new KtorySequencer(file)` |
| 開始 | `Start(requestedLocale: "ja")` が最初の出力まで進む |
| 通常の拍を進める | `Step(token)` |
| 現在の選択を確定 | `SubmitChoice(option.Id, token)` が選択先の最初の出力まで進む |
| 言語切替 | `SetLanguage("en", token)` の後に現在の出力を読み直す |
| 出力を読む | `Status`、`CurrentPayload`、`CurrentChoice` |
| 演出意図を受け取る | `TurnResult.TagDispatches` |

## 条件とゲーム状態

`SetVariable(name, value)` で既知の真偽値を設定します。既定の `AskHost` では、条件分岐の並び、または入れ子を含むメニューの未解決の条件を `EvaluationRequests` の 1 バッチとして返し、`WaitingForEvaluation` になります。`ProvideEvaluations(sessionId, answers)` ですべての答えをまとめて渡します。試読では `TreatUnknownAsTrue` を使います。未知の条件を偽として扱い、警告を出す場合は `TreatUnknownAsFalse` を選びます。

**条件評価でゲーム状態を変更してはいけません。** 最終的に使われない条件も評価対象に含まれます。同じゲーム状態を参照して答え、アイテムの消費、クエストの進行、ダイスを振る処理は評価の外で行います。

## 時間と入力

クリック、タイマー終了、コアの進行は別の操作です。`.next`、`.wait`、`.skippable` には表示時間の処理が必要です。共通 `PresentationController` の接続は [Unity 接続ページ](/ja/03-integration/01-unity-upm/) の表を参照してください。API 自体は Unity に依存しません。

セリフ、話者名、選択肢は、出力言語ごとに `Segments` を持てます。本文の断片には文字どおりに表示するかを示すフラグ、開始タグには名前と引数、終了タグには名前が入ります。Unity Minimal UI は、ルビを括弧付きの上付き文字で表示します。

表示または処理の予約時に `var token = player.CurrentPresentationToken` を保存し、非同期コールバックにはこの完全なトークンを渡します。Start ごとに新しいセッションになり、終了・置換前には `InvalidateSession()` とホスト側のコールバック解除を行います。古い入力や処理済み送信の再送はバックグラウンドの `InputIgnored` 診断だけとなり、現在のメニューに対する不正な選択は引き続きエラーです。トークンなし、または `PresentationId` だけの旧 API は同期互換用で、セッション間の隔離を保証しません。トークンは恒久的な内容 ID やセーブデータではありません。

トップページと[オンライン試読器](https://reader.ktory.ink)は、共通の JavaScript API を通して Rust コアを実行します。トップページで脚本を編集し、診断を確認しながら一拍ずつ進めたり、分岐を選んだりできます。


`SetLanguage(locale, token)` はセッション設定です。同じ有効なセッションなら、拍が進んだ後や自然終了後も言語を変更できますが、古いセッションからの要求は無視します。

## Main／補助の接入

上の単一軌例は Main の例です。複数ヘッドでは `TurnResult.Outputs` を順番に処理し、CurrentPayload や最終活動一覧だけに頼らないでください。補助は末句の直後に終了できます。保留表示は GetRetainedPresentations／ReleaseOutput、入力は Main だけに対応させます。wait／next は Main に適用し、duration は進行を止めません。独立 # は自動、空 : は手動が既定です。[実行と時計](/ja/04-architecture/01-discrete-steps/)も参照してください。新 API は検証中で、インストール済みパッケージの版は別途確認が必要です。

## セーブとロード

拍の出力後、または選択や条件評価の待機中に `sequencer.ExportSnapshot()` を呼び出します。返された文字列を、ゲームや演出の状態と同じセーブファイルに保存してください。ロード時は、スクリプトを読み込み、ホストの状態や言語設定、条件変数を用意します。`sequencer.RestoreSnapshot(snapshot)` を呼び出し、戻り値の `Turn.Outputs` にある `SnapshotRestored` から現在の台詞や選択肢を再表示します。タグは再実行されず、その後の入力にはロード後のセッションのトークンを使います。 復元後も条件の評価を待っている場合は、新しいセッション ID を使って保留中のリクエストに答えます。

戻り値の `ScriptChanged` は、スクリプトが変更されていても保存位置を解決できたことを示します。形式、バージョン、位置に互換性がない場合は `KtorySnapshotException` が発生します。

低レベルの `RestoreSnapshot` は v1 の構造上の位置を使うため、同じ種類の台詞を挿入すると別の台詞を指すことがあります。`0.5.0-preview.1` 以降では、リリース時に `ExportReleaseBaseline()` の結果を保存し、新版で `BuildSnapshotMigration(oldBaseline)` を呼び出してから `RestoreReleaseSnapshot(snapshot, migration)` で復元します。シナリオが変わっている場合は該当する対応表が必要です。`KtoryPlayer` を使うゲームでは Unity パッケージが自動で処理します。
