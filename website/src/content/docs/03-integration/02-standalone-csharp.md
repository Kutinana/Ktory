---
title: C# 独立应用集成
description: 共享核心 API、求值扩展和宿主时序
sidebar:
  order: 2
---

`Ktory.Core` 目标框架为 `netstandard2.1`，无外部 NuGet 依赖。宿主需提供兼容运行时；仓库的控制台式示例与 Web 工具使用 .NET 9。其他引擎可以探索接入，但核心可移植不代表对应适配已经交付。

完整的手动控制台程序见 [快速上手](/01-overview/02-quickstart/)。核心调用契约如下：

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

用 `SetVariable(name, value)` 设置已知布尔变量。默认的 `AskHost` 遇到未知条件时进入 `WaitingForEvaluation`，由结果中的 `EvaluationRequests` 提供表达式。宿主收齐本批答案后用 `ProvideEvaluations(sessionId, answers)` 继续执行。独立试读使用 `TreatUnknownAsTrue`，需要警告并将未知视为不满足时使用 `TreatUnknownAsFalse`。

## 时序与输入

原始点击、计时结束与核心推进是不同操作。控制台例子只做手动停止；要采用 `.next`、`.wait`、`.skippable`，需接入表现时序。配套 `PresentationController` 的结果与调用顺序见 [Unity 接入中的时序表](/03-integration/01-unity-upm/#接入配套表现时序)，这些接口本身不依赖 Unity。

显示内容或安排任务时保存 `var token = player.CurrentPresentationToken`；异步回调携带这份完整令牌。每次 Start 更换会话，关闭／替换前调用 `InvalidateSession()` 并清理宿主回调。过期或重复提交仅产生后台 `InputIgnored`，不进入剧情错误；当前有效菜单的非法选项仍报错。无令牌或仅 `PresentationId` 的旧接口只用于同步兼容，不能保证跨会话隔离。令牌不是永久内容 ID 或存档格式。

官网首页和[在线试读器](https://reader.ktory.ink)都通过共享 JavaScript 接口运行 Rust 核心。首页可以直接编辑剧本，查看诊断并逐拍选择分支。


`SetLanguage(locale, token)` 是会话设置：只要捕获的会话仍有效，同会话已换拍或自然结束后仍可修改语言；旧会话的请求会被忽略。

## Main／辅助接入补充

以上单轨示例展示 Main。多轨请按顺序处理 `TurnResult.Outputs`，不能只读 CurrentPayload 或最终活动头快照；辅助可输出末句后立即结束。保留显示用 GetRetainedPresentations／ReleaseOutput 管理，输入只路由 Main。wait／next 只用于 Main，duration 不阻挡推进，普通独立 # 默认自动、空 : 默认手动。详见[执行与时钟](/04-architecture/01-discrete-steps/)。新接口的实现验证进行中，安装包版本须另核对。

## 存档与读档

在当前拍输出或停在选择后，调用 `sequencer.ExportSnapshot()`，把返回的字符串和游戏、演出状态存入同一份存档。读档时加载剧本，配置宿主状态、变量和语言，再调用 `sequencer.RestoreSnapshot(snapshot)`。从返回值的 `Turn.Outputs` 处理 `StoryOutputKind.SnapshotRestored`，重画对白或选择。标签不会重放，后续输入使用本次读档的新会话令牌。

返回值的 `ScriptChanged` 表示剧本变化但存档位置仍可对应。格式、版本或位置不兼容时会抛出 `KtorySnapshotException`。
