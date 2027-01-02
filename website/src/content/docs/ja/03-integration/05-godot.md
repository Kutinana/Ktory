---
title: Godot
sidebar:
  order: 5
---

Godot 統合はプレビュー段階で、Godot 4.2 以降に対応しています。エクスポート先は Windows、macOS、Linux、Android、iOS、Web です。Web へのエクスポートには Godot 4.3 以降が必要です。

現在、ダウンロードできる公開パッケージはありません。正式版の公開までは、[リポジトリのビルドガイド](https://github.com/Kutinana/Ktory/blob/main/docs/ktory-godot-package.md)に沿ってビルドできます。`addons/ktory/` をディレクトリごとプロジェクトにコピーし、**Project Settings → Plugins** で **Ktory** を有効にします。Godot が対象プラットフォームの拡張ライブラリを読み込めるように、プラグイン内の `bin/` は残してください。

| API | 使い方 |
| --- | --- |
| `KtoryPlayer` | シーン内でネイティブシグナルを通じて台詞、選択肢、タグを受け取ります。 |
| `KtorySession` | シーンツリーを使わずに、自作の GDScript フレームワークからセッションを進め、返された辞書を順に処理します。 |

インポートした `.ktr` リソースを `KtoryPlayer` ノードの **Story** スロットにドラッグします。このノードに次のスクリプトをアタッチすると、出力パネルに台詞が表示されます。

```gdscript
extends KtoryPlayer

func _ready():
    line_shown.connect(func(_track_id, line): print(line.text.primary))
    play()
```

編集可能な MinimalUI テンプレート（`addons/ktory/examples/minimal_ui/minimal_ui.tscn`）をゲームのディレクトリにコピーして、レイアウトを調整できます。サンプルプロジェクトで **F5** を押すとメニューが開きます。「磷光」では 3 言語の台詞と BGM に同期する字幕を、「灯室」では条件判定、選択肢、セーブとロードを試せます。

`evaluation_requested(requests)` は条件分岐の並び、または入れ子を含むメニューごとに未解決の条件をまとめて通知します。`provide_evaluations(session_id, answers)` で一括して答えます。**条件評価でゲーム状態を変更してはいけません。** 最終的に使われない条件も評価対象に含まれます。

独自の画面では `line.text.primary.segments` を読み取り、副言語、話者名、選択肢も同じように処理できます。Godot Minimal UI は、ルビを本文の横に小さな括弧付き文字で表示します。

[Godot ネイティブ API リファレンス](https://github.com/Kutinana/Ktory/blob/main/docs/phase-2/godot-api.md)

## Stage Standard v1

同じリビジョンからアドオンとネイティブライブラリをビルドし、`res://addons/ktory/examples/stage_standard/stage_standard.tscn` を開いて **F6** で First Light を再生します。ルートノードの **Story** にシナリオを割り当てます。素材の検索先は **Asset Root** で変更できます。`save_stage()` と `restore_stage(saved)` で物語の進行、舞台の状態、音声の再生位置をまとめて保存・復元できます。

リリース済みのテンプレートでは 25 個の標準タグを使えます。未リリースのローカル開発版では、[立ち絵の登退場とアニメーションプリセット](/ja/02-syntax/05-speaker-defaults/)を追加しました。BGM は既定でループします。一度だけ再生する場合は `.playBgm(theme, loop=false)` と書きます。
