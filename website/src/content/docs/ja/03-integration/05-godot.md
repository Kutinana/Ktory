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

[Godot ネイティブ API リファレンス](https://github.com/Kutinana/Ktory/blob/main/docs/phase-2/godot-api.md)
