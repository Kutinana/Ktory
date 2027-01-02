---
title: 話者の既定修飾子
---

`@speaker` 宣言の下にインデントして既定修飾子を記述します。各台詞に適用され、同じ名前の局所修飾子が既定の同名グループ全体を置き換えます。次の台詞では再び既定値から計算します。

```ktory
@speaker alice: zh="爱丽丝" | en="Alice"
  .portrait(normal).emotion(calm).voice(soft)

alice: 默认呈现。
alice: 本句覆盖。 .portrait(happy).emotion(happy)
Alice: 再次使用默认值。
```

定義は現在のファイル内で有効で、ID とすべての別名に適用されます。宣言順序には依存しません。定義自体は拍を生成せず、地の文、指令拍、選択肢項目には適用しません。選択肢内の同じ話者の台詞には適用します。

修飾子名は大文字と小文字を区別せず比較し、引数単位ではなく同名グループ全体を置き換えます。同じ名前を局所で複数回指定した場合はすべて保持します。未上書きの既定修飾子、局所修飾子の順になります。`TextPayload.Tags` は解決済みの一覧です。

任意の修飾子を指定でき、各文に明記した場合と同じ効果になります。`.wait/.next/.loop` の既存の意味は変わりません。宿主が `.sfx(bell)` を一度だけ音を鳴らす操作として実装した場合、既定値に置くと各台詞で鳴ります。言語切替では再実行しません。

素材の ID と動作はホストが解決します。Web Reader と Unity Minimal UI は、ローカルな指定がなければ話者の既定値を含む有効な `.portrait` タグを文ごとに使い、指定のない側を非表示にします。Unity では Portrait Set で立ち絵 ID と Sprite を関連付けます。

名前のない `#` アンカーにも直接修飾子を続けられます：`#.sfx("wind.ogg").wait(seconds=1).next()`。ポータル、Reader のソース編集欄、VS Code は同一の TextMate grammar を使用します。テーマによる色の違いは許容されます。

## 話者の立ち絵を舞台に残す

> Ktory 0.7.0 以降で利用できます。

台詞や地の文をまたいで二人を表示し続けるには、独立した `#` 指令で `.portraitEnter` に話者 ID を渡します。例では、ホストに `April` と `June` の立ち絵があるものとします。

```ktory
@defaultLang: ja
@speaker april: ja="エイプリル"
  .portrait(April, left)
@speaker june: ja="ジューン"
  .portrait(June, right)

#.portraitEnter(april, animation=fade(from=0.5, to=1)).portraitEnter(june, animation=slide(from=right))
april: まだ灯りがついてる。
: 二人は扉の前で立ち止まった。
june: 見てくるね。
#.portraitExit(june, animation=slide(to=right, seconds=0.4))
#.portraitExit()
```

登場時には、話者の最初の既定 `.portrait` から画像と配置を読み取ります。`.portraitEnter` の `id` と `side` で上書きできます。位置は `left`、`center`、`right` から選びます。地の文でも二人の立ち絵は残ります。話者を強調するかどうかはゲーム側で決めます。`.portraitExit(june)` でジューンだけが退場し、`.portraitExit()` で登場中の全員が退場します。退場後に再び台詞があれば、その台詞には通常どおり話者の既定の立ち絵が適用されます。

設定は `animation` の中に書きます。`fade` の `from` と `to` は 0 から 1 の不透明度、`scale` では正の倍率です。`slide` と `jump` では登場時に `from`、退場時に `to` を使い、`left`、`right`、`top`、`bottom` から方向を選びます。`jump` の `height` は画面の高さに対する跳躍の高さの割合です。`instant` は引数を取りません。

それ以外のプリセットでは `seconds` と `easing`（`linear`、`easeIn`、`easeOut`、既定の `easeInOut`）を指定できます。立ち絵の登退場は既定でフェードし、完了を待たずに次の拍へ進みます。`.showUi` と `.hideUi` も `#.showUi(animation=slide(from=bottom))` のように同じプリセットを使えます。この場合、`seconds` はプリセットの内側だけに記述してください。

## 話者 ID で表情と動きを指定する（開発版）

`.expression(smile)` と `.portraitMotion(nod)` はその台詞の話者に適用されます。地の文で二人を同時に驚かせるには `.expression(shock, april).expression(shock, speaker=june)` と書きます。第 2 引数は話者 ID なので、立ち位置が変わっても対象は同じです。

`april` の宣言に `.expression(smile)` があれば、登場時は笑顔です。驚いた後は地の文や `june` の台詞でもその表情を保ちます。次に `april` が話すとき、本人の表情を省略すると笑顔に戻ります。先に戻すには `.expression(smile, april)` と書きます。`default` も通常の表情名として使えます。
