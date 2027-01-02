---
title: Unity UPM 接入指南
description: 生成后的 Unity 包、真实核心 API 与已有宿主的接入边界
sidebar:
  order: 1
---

KtoryPlayer 和导入器通过随包分发的原生库执行 Rust 核心。iOS 插件提供真机 arm64 切片。

## 安装 UPM 包

使用 Package Manager，使用 "Add package from git URL ..." 添加 `"https://github.com/Kutinana/Ktory.git#upm"`。

或者将以下依赖合并到工程的 `Packages/manifest.json`，保留已有依赖：

```json
{
  "dependencies": {
    "com.ktory.unity": "https://github.com/Kutinana/Ktory.git#upm"
  }
}
```

## 欢迎窗口

首次安装后，在 **Ktory for Unity** 窗口检查 UI 模板依赖，按提示导入 TMP 基础资源。把自己的 `.ktr` 剧本放入 `Assets`，导入 **Stage Standard UI** 或 **Minimal UI**，点击 **定位资源** 找到预制件。将它放入场景，把剧本赋给 KtoryPlayer 的 **Script**，按 Play。

用 **Window → Ktory → Welcome** 可重新打开窗口。**检查更新** 按需查询 GitHub 上的 `upm` 分支。Git 安装会比对提交，本地包只比对版本号。检查不会更改项目依赖或覆盖已导入的模板。

## Stage Standard v1

将 `StageStandard.prefab` 放入场景，绑定剧本并将 **Asset Root** 设为相对 `Resources/` 的素材目录。中文和日文需配置对应的 TMP 字体。用 `SaveStage()` 和 `RestoreStage(save)` 一起存取剧情、舞台和音频位置。

`0.7.0-preview.1` 的模板支持 27 个标准标签，包括[立绘登退场与动画预设](/02-syntax/05-speaker-defaults/)。配乐默认循环，只播放一次请写 `.playBgm(theme, loop=false)`。

## 核心调用顺序

下面是可放入宿主项目的最小日志探针，展示真实 API 与提交顺序。它不是对话框或立绘实现，也不代替已有 Unity 接入；需要在 Inspector 赋予 `.ktr` 导入得到的 `TextAsset`。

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

显示内容时保存完整的 `DisplayedToken`；选项按钮保存同一菜单的令牌和项 `Id`。按钮闭包应先用局部变量捕获令牌，不能在执行时读取已改变的属性。`SubmitChoice()` 已输出分支的第一拍，不要再为同一次选择调用 `Step()`。原始点击必须先由现有宿主完成快显、输入与外部推进条件判断。

在条件决定剧情的项目中，条件求值必须只读。 [C# 条件求值协议](/03-integration/02-standalone-csharp/#条件与游戏状态)

## 接入配套表现时序

若宿主采用共享的 `PresentationController`，其接线如下；也可以自己实现相同契约。表中的 `token` 是创建显示任务或排队输入时保存的 `presentation.CurrentPresentationToken`，包含会话和拍号：

| 宿主动作 | 配套接口 |
| --- | --- |
| 绑定已创建的播放器 | `new PresentationController(player)` |
| `Start()` 或有效选择后建立呈现状态 | `SetupForCurrentBeat()`，随后读取当前输出 |
| 每帧更新时钟 | `Update(Time.unscaledDeltaTime)` |
| 原始普通点击 | `HandleUserClick(token)` |
| 打字机自然完成 | `NotifyPrintingFinished(token)` |
| 自动或点击推进后的重绘 | 消费 `BeatChanged`，并按序处理各 `TurnCompleted` 中的 `Turn` |
| 快显当前文本 | 按 `FastForwardRequested` 的令牌显示全文，控制器已处理打印完成 |
| 当前语言变化 | `player.SetLanguage(...)` 后 `RefreshLanguage()`，并刷新显示 |

最低停留与自动推进分别处理：`.wait` 到期仅解除限制，期间点击不排队；`.wait.next` 才在停留结束后自动推进（AUTO 区域或宿主自动模式也可提供自动策略）。`.wait(seconds=s).next(seconds=t)` 从全文显示完成时同时计时，顺序无关。`HandleUserClick(token)` 接收原始用户输入；不要直接用 `Step()` 绕过呈现策略。`QueuedAdvance` 为兼容保留，始终为 `false`。

每次操作返回 `PresentationResult`，宿主按 `Deliveries` 的顺序处理。默认 `AutoStepSequencer == true` 时，控制器自己推进，宿主消费返回的 `TurnResult`。宿主管理推进时将其设为 `false`，接受 `AdvanceRequested` 后用交付的令牌调用 `Step(token)`，成功推进后建立下一拍。过期投递应保留当前计时。资源与立绘映射、世界状态和外部演出限制仍由宿主持有。

每次 `Start()` 生成新的会话标识；关闭、替换或重启前调用 `InvalidateSession()`，并撤销旧输入、订阅与异步工作。过期／重复输入仅产生后台 `InputIgnored`，不弹出剧情错误；当前有效菜单的非法选项仍报错。无令牌或仅拍号的旧接口保留同步兼容，不能承诺跨会话隔离。实际 Unity 的生命周期仍需实机复验。

## Play Mode 调试窗口

通过 **Window → Ktory → Debugging** 打开窗口。现有宿主实现 `IKtoryDebugTarget`，在真实会话 Start 前注册到 `KtoryDebugRegistry`，在禁用、销毁或替换会话时 Dispose；宿主 asmdef 引用 `Ktory.Unity`，适配代码放在 `#if UNITY_EDITOR` 内。Package Manager 提供 **Debugging host probe** 接线样例。

窗口支持多实例、节点与源码跳行、正文／Speaker、真实控制器的推进阻塞与 AUTO 计时、跟随默认或指定语言、正常快显／推进、合法选项及重启，以及调用栈、循环和消费历史。切语言通过宿主调用 `SetLanguage`、`RefreshLanguage(false)` 并刷新 UI，不能重跑标签或推进。标准计时仅在宿主提供真实 `PresentationController` 时可用。

标签等执行记录在注册后开始收集，全部实例最多 2000 条，支持筛选、清空和复制；窗口开关不改变剧情。自定义动画、额外输入锁、项目 AUTO 通过 `InputBlockReason` 和可选 `IKtoryDebugInfoProvider` 提供，Package 不推测其语义。本版没有强制跳过；UI 与注册日志不进入正式构建。详细接线和真实 Unity 验收清单位于生成包的 `DEBUGGING.md`。Core 测试通过不代表 Unity 窗口与实际演出已经实机验证。

## Main／辅助接入补充

以上单轨示例展示 Main。多轨请按顺序处理 `TurnResult.Outputs`，不能只读 CurrentPayload 或最终活动头快照；辅助可输出末句后立即结束。保留显示用 GetRetainedPresentations／ReleaseOutput 管理，输入只路由 Main。wait／next 只用于 Main，duration 不阻挡推进，普通独立 # 默认自动、空 : 默认手动。详见[执行与时钟](/04-architecture/01-discrete-steps/)。新接口的实现验证进行中，安装包版本须另核对。

## 存档与读档

用 `KtoryPlayer.SaveSnapshot()` 导出字符串，与好感度、背包、立绘、BGM 等宿主状态存入同一份存档。读档时在播放器上配置剧本，恢复宿主状态，再调用 `KtoryPlayer.LoadSnapshot(snapshot)`。播放器会恢复显示当前对白或选择，标签和单拍效果不会重放。自定义台词 presenter 可读取 `KtoryLine.IsRestored`。

返回 `true` 表示剧本变化但存档位置仍可对应。格式、版本或位置不兼容时会抛出 `KtorySnapshotException`。

从 `0.5.0-preview.1` 开始，每次非开发版构建成功后，Unity 包都会把结构基线保存到 `ProjectSettings/KtoryReleases/`。将该目录和剧本的 `.meta` 一起纳入版本控制。后续构建自动生成每个旧版到本版的映射。无需改写 `.ktr`，也无需增加读档代码。原句前增删台词后，只要仍能唯一对应，读档就会显示原句。缺少旧版基线、原句被删或位置有歧义时，播放器会保留当前会话并抛出 `KtorySnapshotException`。请保留原档，宿主状态也要能恢复到读档前。
