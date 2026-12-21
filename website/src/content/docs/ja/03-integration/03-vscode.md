---
title: VS Code のハイライトと試読
description: VSIX をインストールし、編集中の Ktory 脚本をオフラインで試読する
sidebar:
  order: 3
---

このページは [Ktory の設計原則](/ja/01-overview/03-design-principles/) に従います。拡張はスタンドアロン Reader と同じ Rust Wasm モジュールとフロントエンドを使用します。

## インストールと起動

VS Code 1.97 以降で **Extensions: Install from VSIX…** を実行し、ビルド済みの `ktory-vscode-<version>.vsix` を選びます。`.ktr` または `.ktory` ファイルを開き、エディター上部の試読アイコン、または **Ktory: Open Preview to the Side** を実行します。

VSIX には Rust 製の WebAssembly コアが含まれています。利用者は .NET、Unity、ローカルサーバー、オンライン試読器を必要としません。ローカル VSIX の提供は Marketplace への公開を意味しません。

## 執筆と試読

- 読書領域のクリック、Space／Enter で全文表示と進行、選択肢ボタンまたは数字キーで分岐を選びます。
- 入口セクションとスクリプトの言語を選べます。「自動」は各セクションの設定に従います。再読み込みや再生のやり直しでは言語の指定が保たれ、プレビューを閉じて開き直すと「自動」に戻ります。
- 編集後に **Reload** または **Ktory: Reload Preview from Editor** を実行します。一つの台詞の文言や既存の訳を直した場合は、現在の分岐と時計を保って更新します。選択肢やタグなどの構造を変えた場合は入口から再生します。未保存の編集も反映されます。
- 入力だけでは試読を再起動しません。古い版を試読中の場合はパネルに表示します。RESTART は読込済みの内容を再生します。
- 行と列があるエラーはパネルと Problems に表示し、編集時に古い診断を消去します。

試読では共通 Reader の文字表示を使い、インラインの待機、基本書式、ルビを反映します。未知の外部条件を真として扱い、最初に成立した分岐に入ります。未知の演出はスキップします。エディター内では実行可能な HTML、リソースを読み込む要素、任意の HTML 属性を除去します。

## 開発と配布

`src/Ktory.VSCode` で `pnpm install --frozen-lockfile`、`pnpm build`、`pnpm test`、`pnpm test:integration`、`pnpm package` を実行します。ビルドには Node.js 20+、pnpm 10、Rust ツールチェーンが必要です。ビルド前にリポジトリのルートで `rustup toolchain install` を実行してください。

TextMate grammar は拡張側だけで管理し、ポータルが直接参照します。生成された `reader/` や VSIX を別のソースとして修正しません。詳細は [拡張 README](https://github.com/Kutinana/Ktory/blob/main/src/Ktory.VSCode/README.md) を参照してください。
