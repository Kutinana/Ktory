---
title: Unity UPM 統合ガイド
description: 生成済み Unity パッケージ、実際のコア API と既存ホストの接続境界
sidebar:
  order: 1
---

> このページは [Ktory の設計原則](/ja/01-overview/03-design-principles/) に従い、現在の契約と長期目標を区別します。

# Unity UPM 統合

UPM パッケージには C# API、インポーター、Rust ネイティブプラグインが含まれます。iOS 用は実機 arm64 スライスを収録しています。

## 生成済みパッケージを導入する

既存の依存を残し、`Packages/manifest.json` に次の依存を追加します。

```json
{
  "dependencies": {
    "com.ktory.unity": "https://github.com/Kutinana/Ktory.git#upm"
  }
}
```

UPM パッケージには C# API、インポーター、Rust ネイティブプラグインが含まれます。iOS 用は実機 arm64 スライスを収録しています。

## ウェルカムウィンドウ

初回インストール時に開く **Ktory for Unity** で UI テンプレートの依存関係を確認し、必要に応じて TMP 基本リソースをインポートします。自作の `.ktr` ファイルを `Assets` に追加します。**Stage Standard UI** または **Minimal UI** をインポートし、**場所を表示** でプレハブを探します。プレハブをシーンに配置し、KtoryPlayer の **Script** にファイルを設定して再生します。

**Window → Ktory → Welcome** から再度開けます。**更新を確認** を押すと GitHub の `upm` ブランチを参照し、Git からのインストールではコミット、ローカルパッケージではバージョン番号を比較します。依存関係やインポート済みのテンプレートは変更しません。

## Stage Standard v1

`StageStandard.prefab` をシーンに配置し、スクリプトを割り当て、**Asset Root** に `Resources/` からの相対パスを設定します。日本語などの表示には対応する TMP フォントが必要です。`SaveStage()` と `RestoreStage(save)` で物語の進行、舞台の状態、音声の再生位置をまとめて保存・復元できます。

リリース済みのテンプレートでは 25 個の標準タグを使えます。未リリースのローカル開発版では、[立ち絵の登退場とアニメーションプリセット](/ja/02-syntax/05-speaker-defaults/)を追加しました。BGM は既定でループします。一度だけ再生する場合は `.playBgm(theme, loop=false)` と書きます。

## コアの呼び出し順

以下は、実際の API と選択の確定順を示す最小のログ確認用コンポーネントです。会話 UI や立ち絵を実装せず、既存の Unity 接続を置き換えません。Inspector で `.ktr` からインポートされた `TextAsset` を指定してください。

```csharp
using Ktory.Core.Parser;
using Ktory.Core.Runtime;
using UnityEngine;

public sealed class KtoryCoreProbe : MonoBehaviour
{
    [SerializeField] private TextAsset script;
    private KtorySequencer player;
    public PresentationToken DisplayedToken { get; private set; }

    private void OnEnable()
    {
        player = new KtorySequencer(KtoryParser.Parse(script.text));
        LogTags(player.Start(requestedLocale: "zh"));
        LogCurrent();
    }

    public void AdvanceDisplayedBeat(PresentationToken token)
    {
        LogTags(player.Step(token));
        LogCurrent();
    }

    public void SubmitOption(string optionId, PresentationToken token)
    {
        LogTags(player.SubmitChoice(optionId, token));
        LogCurrent();
    }

    private void OnDisable() => player?.InvalidateSession();

    private static void LogTags(TurnResult turn)
    {
        foreach (var tags in turn.TagDispatches)
            foreach (var tag in tags) Debug.Log($"[Ktory tag] {tag.Name}");
    }

    private void LogCurrent()
    {
        DisplayedToken = player.CurrentPresentationToken;
        if (player.Status == ExecutionStatus.AwaitingChoice)
        {
            foreach (var option in player.CurrentChoice.Options)
                Debug.Log($"{option.Id}: {option.Label} / {option.CanSelect}");
        }
        else if (player.CurrentPayload != null)
            Debug.Log(player.CurrentPayload.Content);
    }
}
```

表示時に完全な `DisplayedToken` を保存し、選択ボタンには同じメニューのトークンと項目の `Id` を渡します。コールバック作成前にローカル変数へトークンを保存し、実行時に変更後のプロパティを読み直さないでください。`SubmitChoice()` は選択先の最初の拍まで進むため、同じ選択に追加の `Step()` を送らないでください。入力側は、全文即時表示や外部の進行条件を判定してから通常の進行を送ります。

条件を評価するときは、ゲーム状態を読み取るだけにします。 [C# の条件評価 API](/ja/03-integration/02-standalone-csharp/#条件とゲーム状態)

## 共通の表示時間制御

ホストは次のように `PresentationController` を使うか、同じ契約を独自に実装できます。表の `token` は表示処理や入力の予約時に保存した `presentation.CurrentPresentationToken` で、セッションと拍の両方を含みます。

| ホストの処理 | インターフェース |
| --- | --- |
| 作成済みプレイヤーを接続 | `new PresentationController(player)` |
| `Start()` または選択確定後の状態設定 | `SetupForCurrentBeat()` の後で現在の出力を読む |
| 毎フレームの時計更新 | `Update(Time.unscaledDeltaTime)` |
| 通常のクリック入力 | `HandleUserClick(token)` |
| タイプライターの自然終了 | `NotifyPrintingFinished(token)` |
| 自動またはクリック進行後の再描画 | `BeatChanged` を処理し、各 `TurnCompleted` の `Turn` を順に適用 |
| 現在の全文を即時表示 | `FastForwardRequested` のトークンに対応する全文を表示。表示完了はコントローラーが処理 |
| 実行中の言語変更 | `player.SetLanguage(...)`、`RefreshLanguage()`、表示更新 |

最低待機時間と自動進行は別の条件です。`.wait` は終了時に入力制限を解除するだけで、クリックを保留しません。`.wait.next` は待機後に自動進行します。AUTO 領域やホストの自動再生も自動進行を指定できます。`.wait(seconds=s).next(seconds=t)` は全文表示完了時に同時に計時し、順序には依存しません。入力は `HandleUserClick(token)` に渡し、`Step()` で表示制御を迂回しないでください。互換性のための `QueuedAdvance` は常に `false` です。

各操作は `PresentationResult` を返します。`Deliveries` を格納順に処理してください。既定の `AutoStepSequencer == true` ではコントローラーが進行し、ホストは返された `TurnResult` を処理します。ホストが進行を担当する場合は `false` に設定します。有効な `AdvanceRequested` を受け取ったら、付属のトークンを `Step(token)` に渡し、進行に成功した後で次の拍を設定します。古い要求を受け取った場合は現在の計時を維持します。リソースと立ち絵の対応付け、世界状態、外部演出の条件はホストが管理します。

`Start()` ごとに新しいセッション識別子を生成します。終了・置換・再起動前に `InvalidateSession()` を呼び、古い入力、購読、非同期処理を取り消します。古い入力や処理済み入力の再送はバックグラウンドの `InputIgnored` 診断だけとなり、現在のメニューに対する不正な選択はエラーのままです。トークンなし、または拍番号だけの旧 API は同期互換用で、セッション間の隔離を保証しません。実際の Unity ライフサイクルは Unity 上での検証が必要です。

## Play Mode デバッグウィンドウ

**Window → Ktory → Debugging** から開きます。既存ホストに `IKtoryDebugTarget` を実装し、実際のセッションを開始する前に `KtoryDebugRegistry` へ登録します。無効化、破棄、セッション差し替え時に登録を Dispose してください。ホストの asmdef で `Ktory.Unity` を参照し、アダプターのコードは `#if UNITY_EDITOR` で囲みます。Package Manager に **Debugging host probe** の接続例があります。

複数インスタンス、ノードとソース行、本文と話者、実際のコントローラーの入力制限と AUTO タイマー、デフォルト言語への追従と言語指定、通常の全文表示・送り、有効な選択と再起動、呼び出しスタック、ループ、消費済み選択肢を表示します。言語変更はホストの `SetLanguage`、`RefreshLanguage(false)`、UI 更新を使用し、進行やタグの再発行を行いません。標準タイマーの表示には、実際の `PresentationController` の公開が必要です。

履歴は登録後から収集し、全インスタンス合計で最大 2000 件です。フィルター、消去、コピーに対応し、ウィンドウの開閉は進行に影響しません。アニメーション、追加の入力制限、独自 AUTO は `InputBlockReason` と任意の `IKtoryDebugInfoProvider` でプロジェクト側が提供します。Package は独自修飾子の意味を推測しません。強制スキップは提供せず、UI・登録表・ログは正式ビルドに含まれません。接続と Unity 検証項目は生成パッケージ内の `DEBUGGING.md` を参照してください。Core テストは Unity UI や実際の演出の検証を代替しません。

## Main／補助の接入

上の単一軌例は Main の例です。複数ヘッドでは `TurnResult.Outputs` を順番に処理し、CurrentPayload や最終活動一覧だけに頼らないでください。補助は末句の直後に終了できます。保留表示は GetRetainedPresentations／ReleaseOutput、入力は Main だけに対応させます。wait／next は Main に適用し、duration は進行を止めません。独立 # は自動、空 : は手動が既定です。[実行と時計](/ja/04-architecture/01-discrete-steps/)も参照してください。新 API は検証中で、インストール済みパッケージの版は別途確認が必要です。

## セーブとロード

`KtoryPlayer.SaveSnapshot()` を呼び出し、返された文字列を、所持品や立ち絵、BGM などのホスト側の状態と同じセーブファイルに保存します。ロード時はプレイヤーにスクリプトを設定し、ホストの状態を復元してから `KtoryPlayer.LoadSnapshot(snapshot)` を呼び出します。現在の台詞や選択肢が再表示され、タグや拍の演出は再実行されません。カスタムの台詞プレゼンターは `KtoryLine.IsRestored` でロード時の出力を判別できます。

戻り値が `true` の場合、スクリプトが変更されていても保存位置を解決できています。形式、バージョン、位置に互換性がない場合は `KtorySnapshotException` が発生します。

`0.5.0-preview.1` 以降では、開発用を除くビルドが成功すると `ProjectSettings/KtoryReleases/` にシナリオの構造が記録されます。このディレクトリとシナリオの `.meta` を一緒にバージョン管理してください。次回のビルドで各旧版から新版への対応表が自動生成されます。台詞の前に行を追加しても、元の台詞を一意に特定できれば同じ呼び出しで復元できます。旧版の記録がない場合や、台詞が削除された場合、対応が曖昧な場合は現在のセッションを維持して `KtorySnapshotException` を送出します。元のセーブを残し、ホスト側の状態も元に戻せるようにしてください。
