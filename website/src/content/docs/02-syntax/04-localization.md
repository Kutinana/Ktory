---
title: 本地化
description: 原生单文件多语言变体与无副作用即时热切换
sidebar:
  order: 4
---

本节介绍如何在 Ktory 中实现单文件的多语言编写。

## 同文件多语言

在对白和选项标签中，用 `@locale:` 标注每个译文的语言。如果段落有基准语言，未标注的文字归入该语言。

原文语言可以暂时留空。试试这个没有 `@defaultLang` 的片段。

```ktory
@speaker saki: en=Sakiko | zh=丰川 祥子

saki: Good morning.
  @zh: 早上好。
```

主语言和基准都未指定时，显示 `Sakiko` 和 `Good morning.`。名字取声明中第一个有效值，实际语言是 `en`。正文优先使用未标注原文，实际语言为 `null`。选择 `zh` 后，名字变成「丰川 祥子」，对白变成「早上好。」选回「自动」就能再读原文。

确定原文语言后，可以用 `@defaultLang` 设置基准。下例将中文设为基准，并给对白和选项都添加了译文。

```ktory
@defaultLang: zh

爱丽丝:
  @zh: 你好，旅行者。
  @en: Hello, traveler.
  @ja: こんにちは、旅人さん。
  .expression(smile)

#choice
  * [@zh: "继续"]
    [@en: "Continue"]
    [@ja: "続ける"]
    爱丽丝: 我们出发吧。
```

## 人名与别名

角色的人名在剧本中高频出现，因此，Ktory 为角色名及其译名的定义设计了一种特殊的语法。

`@speaker` 声明定义角色名、译名、与别名，大小写严格。名字与别名的定义在整个文件内有效，显示名按该句所在段落的语言设置解析。其中，别名为可选项，不作为输出语言，仅可作为调用输入。

以随附的《磷光》为例，省略别名时可用磷光、燐光或 Phosphorescence 指定同一位说话人。

```ktory
@speaker: zh="磷光" | ja="燐光" | en="Phosphorescence"

磷光:
  @zh: 不是，你尝尝就知道了。
  @ja: 違うって、食べてみれば分かるよ。
  @en: No, no. Just try it and you'll see.
```

若希望定义别名，只需在 `@speaker` 声明后加上别名与冒号即可。但是，`@speaker alice:` 这类没有任何非空显示名的声明会报出行号并停止加载。

```ktory
@speaker phos: zh="磷光" | ja="燐光" | en="Phosphorescence"
  .portrait(phos, right)
@speaker hakumei: zh="薄明" | ja="薄明" | en="Hakumei"
  .portrait(hakumei, left)

phos: 不是，你尝尝就知道了。  // 可以使用别名调用
```

这一语法也支持定义角色在演出时使用的默认修饰符。


## 段落语言与固定主／副语言

- `@defaultLang: <locale>` 指定原文的基准语言，用于未标注文本的归属和缺译回退。
- `@primaryLang: <locale>` 固定主语言。
- `@secondaryLang: <locale|off>` 固定副语言。`off` 固定为只显示主语言。

声明名与 `off` 都不区分大小写，分隔符可以用 `:` 或 `=`。声明只能写在文件头（与 `@tagCheck` 同属文件头元数据），或 `=== 段落名 ===` 之后、缩进在该段内容之前的开头几行。其他位置会报出行和列。根段落 `root` 使用文件头的设置，命名段落逐项继承文件头中未被覆盖的设置。项目中的文件还可继承 `_project.ktr` 的设置。段落、文件、项目都未声明 `@defaultLang` 时，基准为 `null`。译文和角色名不会改变基准。

```ktory
@defaultLang: ja
: 本文
  @zh: 正文
  @en: Prose

=== Lyrics ===
  @defaultLang: en
  @primaryLang: en
  : English lyrics
    @ja: 歌詞
    @zh: 歌词
```

每句对白、说话人显示名和选项标签都按其所在的源码段落解析，主轨和辅助轨使用同一规则。宿主的段落覆盖优先，直接指定主／副两种语言。其余段落按以下规则处理。

1. 主语言优先取段落固定主语言，其次取整场主语言。整场主语言为 `null` 时，未固定主语言的段落跟随各自的基准语言。没有基准时该段落的主语言请求也为 `null`。
2. 段落固定了副语言就用它，`off` 则关闭副位置。只固定主语言时，按整场主、整场副的顺序，选第一个非空且与固定主语言不同的语言，两者均不符合时关闭副位置。两项均未固定时，沿用整场副语言。比较语言时忽略大小写。

| 整场主／副 | 歌词主／副 | 正文主／副 |
| --- | --- | --- |
| zh / en | en / zh | zh / en |
| ja / 关 | en / ja | ja / 关 |
| en / zh | en / zh | en / zh |
| en / 关 | en / 关 | en / 关 |

宿主用 `SetSectionLanguageOutput(section, primaryLocale, secondaryLocale)` 覆盖一整对设置，副语言传 `null` 时关闭。覆盖优先于脚本固定值，`ClearSectionLanguageOutput(section)` 恢复脚本声明和整场设置。未知段落名会触发 `ArgumentException`，根段落名为 `root`。两种方法都有 `PresentationToken` 重载，重新 `Start` 会清除覆盖。Unity 的对应方法是 `SetSectionLanguages` 和 `ClearSectionLanguages`。宿主可从 `KtoryBlock.DeclaredLanguages` 和 `KtoryBlock.Languages` 读取声明值和继承后的有效值。

## 输出与回退

正文和选项先尝试生效的主语言及其回退链、段落基准语言，再选未标注原文，最后取源码中第一个可用译文。`@speaker` 的显示名在段落基准之后还会尝试文件基准，最后取声明中的第一个有效名字。只有存在有效请求且最后需要按声明顺序选择译文或名字时，才会发出带源码位置的缺译 `Warning`。

新剧本使用带连字符的 BCP 47 标签，旧写法如 `zh_tw` 会归一为 `zh-TW`。主语言精确匹配后，`zh-TW`、`zh-HK`、`zh-MO` 可回退到 `zh-Hant`，繁体译文缺失时接着尝试段落基准语言。`zh-CN` 和 `zh-SG` 依次回退到 `zh-Hans` 和 `zh`，其他区域标签通常回退到主语言，例如 `en-GB` → `en`。

副语言先尝试精确标签，再使用同一条语言回退链。候选标签与段落基准相同时，未标注文本可作为该候选的译文。候选均缺译，或实际选中语言与该字段的主位置相同，结果为 `null`。正文和名字独立判断。不同语言的文字即使相同也会保留。未本地化文字和未声明说话人的字面名字可保持 `ActualLanguage` 为 `null`。

`KtorySequencer.RequestedLanguage` 表示整场请求，省略时返回入口文件的有效基准，两者都没有时返回 `null`。跨文件时请读取每份内容自己的语言字段。入口文件的默认语言只在本文件生效。

`TextPayload.Text`、可空的 `TextPayload.SpeakerName` 和 `ChoiceOption.Text` 分别包含 `Primary` 和可空的 `Secondary`。每份结果有 `Content`、生效的 `RequestedLanguage` 和译文的 `ActualLanguage`。旧 `Content`、`Speaker`、`Label` 等属性映射到主位置。渲染器可独立显示或排版两份结果。

检查器在有语言标注的对白和选项中，检查已设置的段落基准语言、固定主语言或固定副语言是否缺译。`off` 关闭固定副语言检查。

## 播放中切换语言

```csharp
sequencer.Start(requestedLocale: "zh", secondaryLocale: "en");
sequencer.SetSecondaryLanguage("ja");
presentations.RefreshLanguage();
```

`SetLanguage(locale)` 更新整场主语言，`SetLanguage(null)` 清除整场主语言偏好。`SetSecondaryLanguage(locale)` 更新整场副语言，`SetLanguageOutput(primary, secondary)` 一次更新两者。带 `PresentationToken` 的接口按会话校验，同会话已换拍或自然结束后仍可使用。设置和清除段落覆盖也使用相同的刷新机制。

`LanguageRefresh` 按原来的 token 交付每条保留内容，`LanguageChange` 标记实际变化（`PrimaryChanged`、`SecondaryOnly` 或 `Unchanged`）。主位置比较正文和说话人名的内容、实际语言、纯文本／富文本片段。单轨和多轨控制器根据实际变化处理快显与阅读进度。只有副位置变化或显示无变化时，打字与计时继续运行。预估阅读时间只使用主位置实际内容。

刷新保留选项身份、条件和消费状态，执行位置、标签派发与显示寿命也保持原样。后一句进入时替换同一播放头的前一句，空拍同样替换。等待下一句的 `at`／`await` 或播放头结束时，仍显示的原句可继续刷新。宿主移除内容后调用 `ReleaseOutput(token)` 结束该句的刷新。

## 各语言的片段

`@locale:` 写在围栏外，每个版本独立包围需要原样显示的片段；详见[纯文本片段与区块](/02-syntax/01-anchor-decorator/#纯文本片段与区块)。围栏内的 `@en:` 仅是文字，不声明新译文。选择普通或纯文本写法不改变回退、副语言缺译省略或切语言时的副作用规则。

`Primary`／`Secondary` 可携带各自的 `Segments`，包含文字、修饰符与结束标签。每个脚本语言版本可单独标注停顿、样式或注音。实际选中的译文决定输出哪份片段和主语言阅读估时。说话人声明中的显示名也可包含片段，去掉句中标签后的名字可作别名。
