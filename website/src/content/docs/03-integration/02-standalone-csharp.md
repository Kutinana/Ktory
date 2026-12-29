---
title: Unity 中的 C# 接口
description: 共享核心 API、求值扩展和宿主时序
sidebar:
  order: 2
---

Unity 的 UPM 包提供 `Ktory.Core` 托管程序集和 Rust 原生库。原独立 .NET 核心已退役。独立创建的 sequencer 请用 `using var` 或在结束时调用 `Dispose()`。[安装 Unity 包](/03-integration/01-unity-upm/)

| 操作 | API 与结果 |
| --- | --- |
| 解析 | `KtoryParser.Parse(source)` 返回 `KtoryFile` |
| 创建 | `new KtorySequencer(file)` |
| 启动 | `Start(requestedLocale: "zh")` 已执行到首个输出 |
| 普通推进 | `Step(token)` |
| 提交当前菜单 | `SubmitChoice(option.Id, token)`，已执行到分支首个输出 |
| 语言切换 | `SetLanguage("en", token)`，重新读取当前载荷或菜单 |
| 输出 | `Status`、`CurrentPayload`、`CurrentChoice` |
| 演出意图通知 | `TurnResult.TagDispatches` |

## 条件与游戏状态

用 `SetVariable(name, value)` 设置已知布尔变量。默认的 `AskHost` 把一条条件链或一个菜单内（含嵌套条件）的未知表达式一起放入 `EvaluationRequests`，会话进入 `WaitingForEvaluation`。用 `ProvideEvaluations(sessionId, answers)` 提交整批答案。独立试读使用 `TreatUnknownAsTrue`。需要警告并将未知视为不满足时使用 `TreatUnknownAsFalse`。

**条件求值不得改变游戏状态。** 宿主可能收到最终未采用的条件。求值只读同一份游戏状态，不在此期间扣除物品、推进任务或掷骰。

## 时序与输入

原始点击、计时结束与核心推进是不同操作。控制台例子只做手动停止；要采用 `.next`、`.wait`、`.skippable`，需接入表现时序。配套 `PresentationController` 的结果与调用顺序见 [Unity 接入中的时序表](/03-integration/01-unity-upm/#接入配套表现时序)，这些接口本身不依赖 Unity。

正文、显示名和选项的主／副语言值各自带有可选的 `Segments`。文本片段保留纯文本标志，修饰符片段给出标签名和参数，结束片段给出标签名。Unity Minimal UI 将注音用上标括注显示。

显示内容或安排任务时保存 `var token = player.CurrentPresentationToken`；异步回调携带这份完整令牌。每次 Start 更换会话，关闭／替换前调用 `InvalidateSession()` 并清理宿主回调。过期或重复提交仅产生后台 `InputIgnored`，不进入剧情错误；当前有效菜单的非法选项仍报错。无令牌或仅 `PresentationId` 的旧接口只用于同步兼容，不能保证跨会话隔离。令牌不是永久内容 ID 或存档格式。

官网首页和[在线试读器](https://reader.ktory.ink)都通过共享 JavaScript 接口运行 Rust 核心。首页可以直接编辑剧本，查看诊断并逐拍选择分支。


`SetLanguage(locale, token)` 是会话设置：只要捕获的会话仍有效，同会话已换拍或自然结束后仍可修改语言；旧会话的请求会被忽略。

## Main／辅助接入补充

以上单轨示例展示 Main。多轨请按顺序处理 `TurnResult.Outputs`，不能只读 CurrentPayload 或最终活动头快照；辅助可输出末句后立即结束。保留显示用 GetRetainedPresentations／ReleaseOutput 管理，输入只路由 Main。wait／next 只用于 Main，duration 不阻挡推进，普通独立 # 默认自动、空 : 默认手动。详见[执行与时钟](/04-architecture/01-discrete-steps/)。新接口的实现验证进行中，安装包版本须另核对。

## 存档与读档

在拍输出后、等待选择或等待条件求值时，调用 `sequencer.ExportSnapshot()`，把返回的字符串和游戏、演出状态存入同一份存档。读档时加载剧本，配置宿主状态、变量和语言，再调用 `sequencer.RestoreSnapshot(snapshot)`。从返回值的 `Turn.Outputs` 处理 `StoryOutputKind.SnapshotRestored`，重画对白或选择。标签不会重放，后续输入使用本次读档的新会话令牌。若恢复时仍有条件待求值，使用新会话 ID 对待答请求提交整批答案。

返回值的 `ScriptChanged` 表示剧本变化但存档位置仍可对应。格式、版本或位置不兼容时会抛出 `KtorySnapshotException`。

低层 `RestoreSnapshot` 保留 v1 结构路径校验，插删同类型台词可能使旧路径指向另一句。从 `0.5.0-preview.1` 开始，自定义宿主可在发行时保存 `ExportReleaseBaseline()`，更新后通过 `BuildSnapshotMigration(oldBaseline)` 生成映射，并用 `RestoreReleaseSnapshot(snapshot, migration)` 读档。异版缺少匹配映射时会拒绝恢复。使用 `KtoryPlayer` 的游戏由包自动处理。
