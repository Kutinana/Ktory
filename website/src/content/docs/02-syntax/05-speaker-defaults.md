---
title: Speaker 默认修饰符
---

在 `@speaker` 声明下缩进写默认修饰符。每句该说话人的对白会应用这些默认值，本句同名修饰符整组覆盖默认，下一句重新从默认值计算。

```ktory
@speaker alice: zh="爱丽丝" | en="Alice"
  .portrait(normal).emotion(calm).voice(soft)

alice: 默认呈现。
alice: 本句覆盖。 .portrait(happy).emotion(happy)
Alice: 再次使用默认值。
```

定义只在当前文件生效，同一 speaker 的 ID 和所有名字别名共用；声明顺序不影响引用。默认区不产生执行拍，不影响旁白、指令拍或选项项；选项分支中的该 speaker 对白仍会使用默认。

按修饰符名称（不区分大小写）整组替换，不逐个合并参数。同名修饰符在本句出现多次时都保留。最终顺序是未被覆盖的默认组，再接本句修饰符；`TextPayload.Tags` 已是合并结果，接入端不需要再次合并。

默认区允许任意修饰符，等同在每句显式书写。`.wait/.next/.loop` 保留原有规则；若你把 `.sfx(bell)` 定义为播放一次铃声，放入默认区便会每句播放一次。切语言不会再次触发这些动作。

资源名和动作由宿主实现。Web Reader 与 Unity Minimal UI 读取每句的有效 `.portrait`，无局部值时使用说话人默认值，并隐藏本句未指定的一侧。在 Unity 中，通过 Portrait Set 把立绘 ID 绑定到 Sprite。

匿名指令锚点 `#` 可以直接接修饰符，例如 `#.sfx("wind.ogg").wait(seconds=1).next()`。网站、Reader 源码编辑框与 VS Code 均使用同一份 TextMate grammar；不同主题可以采用不同配色。

## 让角色留在场上

> 需要 Ktory 0.7.0 或更高版本。

要让两位角色在对话和旁白之间都留在场上，在独立的 `#` 指令拍中用 `.portraitEnter` 指定说话人 ID。示例假设宿主已提供 `April` 和 `June` 两张立绘。

```ktory
@defaultLang: zh
@speaker april: zh="四月"
  .portrait(April, left)
@speaker june: zh="六月"
  .portrait(June, right)

#.portraitEnter(april, animation=fade(from=0.5, to=1)).portraitEnter(june, animation=slide(from=right))
april: 灯还亮着。
: 两人停在门口。
june: 我去看看。
#.portraitExit(june, animation=slide(to=right, seconds=0.4))
#.portraitExit()
```

登场时从说话人的首个默认 `.portrait` 读取立绘和布局，也可以在 `.portraitEnter` 里用 `id`、`side` 覆盖。站位可选 `left`、`center`、`right`。旁白保留两人。是否突出发言人由游戏决定。`.portraitExit(june)` 只让六月退场，`.portraitExit()` 让所有常驻角色退场。退场后该角色再次说话，仍会按逐句规则显示默认立绘。

在 `animation` 内设置参数。`fade` 的 `from` 和 `to` 是 0 至 1 的透明度，`scale` 则使用大于零的缩放倍率。`slide` 和 `jump` 入场用 `from`，退场用 `to`，可选 `left`、`right`、`top`、`bottom`。`jump` 还可用 `height` 指定跳跃高度占画面高度的比例。`instant` 立即生效，不带参数。

除 `instant` 外，可设置 `seconds` 与 `easing`（`linear`、`easeIn`、`easeOut` 或默认的 `easeInOut`）。`.portraitEnter` 和 `.portraitExit` 默认淡入淡出，不自动等待动画结束。`.showUi` 和 `.hideUi` 也接受相同预设，例如 `#.showUi(animation=slide(from=bottom))`。此时请把时长写在预设内，省略外层的 `seconds`。

## 按角色指定表情和动作（开发版）

`.expression(smile)` 和 `.portraitMotion(nod)` 默认作用于本句发言人。要让两人在旁白时同时吃惊，可以写 `.expression(shock, april).expression(shock, speaker=june)`。第二个参数是角色 ID，站位变化不会影响目标。

如果四月的 `@speaker` 声明下写了 `.expression(smile)`，她入场时会微笑。她吃惊后，旁白和六月的台词都保留这个表情。四月下一次发言时，省略她自己的表情就会重新微笑。也可以直接写 `.expression(smile, april)`。`default` 是普通表情名。
