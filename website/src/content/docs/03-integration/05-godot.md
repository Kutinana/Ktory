---
title: Godot
sidebar:
  order: 5
---

Godot 接入目前处于预览阶段，支持 Godot 4.2 及以上版本。导出目标包括 Windows、macOS、Linux、Android、iOS 和 Web。Web 导出需要 Godot 4.3 及以上版本。

目前还没有公开下载包。正式包发布前，可以按[仓库构建指南](https://github.com/Kutinana/Ktory/blob/main/docs/ktory-godot-package.md)自行构建。将完整的 `addons/ktory/` 合并到项目中，在 **Project Settings → Plugins** 启用 **Ktory**。保留插件内的 `bin/`，Godot 会从中加载目标平台的扩展库。

| API | 用法 |
| --- | --- |
| `KtoryPlayer` | 在场景中通过原生信号接收对白、选项和标签。 |
| `KtorySession` | 在自己的 GDScript 框架中直接驱动会话，按顺序处理返回的字典，无需场景树。 |

将导入的 `.ktr` 资源拖到 `KtoryPlayer` 的 **Story** 槽。把以下脚本挂到该节点，即可在 Output 中看到对白：

```gdscript
extends KtoryPlayer

func _ready():
    line_shown.connect(func(_track_id, line): print(line.text.primary))
    play()
```

可以将可编辑的 MinimalUI 模板（`addons/ktory/examples/minimal_ui/minimal_ui.tscn`）复制到游戏目录，自行调整布局。在示例项目中按 **F5** 打开菜单。《磷光》展示三语对白和随 BGM 同步的字幕，灯室展示条件、选项和存读档。

`evaluation_requested(requests)` 会交付一个条件链或一个菜单（含嵌套条件）的整批未知表达式。调用 `provide_evaluations(session_id, answers)` 一次性答复。**条件求值不得改变游戏状态。** 某个条件即使最终未被采用，也可能要求宿主作答。

自定义界面可读取 `line.text.primary.segments`，并以相同方式处理副语言、显示名和选项。Godot Minimal UI 将注音以小字括注显示。

[Godot 原生 API 文档](https://github.com/Kutinana/Ktory/blob/main/docs/phase-2/godot-api.md)

## Stage Standard v1

从同一版源码构建插件和原生库后，打开 `res://addons/ktory/examples/stage_standard/stage_standard.tscn`，按 **F6** 试播 First Light。给根节点的 **Story** 指定剧本，用 **Asset Root** 覆盖默认素材目录。用 `save_stage()` 和 `restore_stage(saved)` 一起存取剧情、舞台和音频位置。

已发布的模板支持 25 个标准标签。尚未发布的本地开发版新增了 [立绘登退场与动画预设](/02-syntax/05-speaker-defaults/)。配乐默认循环，只播放一次请写 `.playBgm(theme, loop=false)`。
