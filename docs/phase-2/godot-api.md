# Godot 原生 API

按照[冒烟工程指南](godot-smoke.md)构建当前平台的扩展。将 `addons/ktory` 及目标平台的库放入 Godot 工程，在 **Project Settings → Plugins** 启用 **Ktory**。编辑器会把 `.ktr` 导入为 `KtoryScript`。在文件系统面板把它拖到 `KtoryPlayer` 的 **Story** 槽。外部编辑器保存 `.ktr` 后，Godot 重新导入时会读取项目内的 `ktory.tags.json`，在 Output 中报告源路径、行列和诊断。可在 Import 面板手动重新导入，例如只改了标签声明时。

项目检查由 `Ktory.inspect_project(files, current, navigation = true)` 提供。`files` 按项目相对路径映射脚本正文。默认返回完整导航信息。源码版导入器传入 `false`，只请求诊断、标题和标签检查开关。更新插件时一并更新对应的原生库。接入与版本见 [STATUS](../STATUS.md)。

## KtorySession

`RefCounted` 会话适用于自定义播放器、调度器和无头测试。调用同步完成。游戏提供输入、delta、外部钟样本与条件答案。Core 保持剧情位置、选择消费、时钟和轨道。

| 方法 | 行为 |
| --- | --- |
| `start(source, entry = "", primary = "", secondary = "")` | 用脚本文本开始新会话。空入口使用根节 |
| `step(token)`、`submit_choice(option_id, token)` | 提交 Main 输入。同步调用可传 `{}` 取当前令牌，延迟回调应传触发时捕获的完整令牌 |
| `update_clocks(delta, source_positions, session_id = "")` | 更新内置钟和外部样本，尝试解除门控。样本是名称到秒数或 `null` 的字典，`null` 清除样本，省略的名称保留最近值。无新交付时返回 `{}` |
| `set_languages(primary, secondary = "", session_id = "")` | 刷新当前内容，空副语言关闭副语言 |
| `provide_evaluations(session_id, answers)` | 按请求 ID 提交本批条件的布尔答案 |
| `save_snapshot()` | 返回含 `snapshot` 字符串的字典 |
| `load_snapshot(snapshot, source = "", primary = "", secondary = "")` | 恢复并返回 `scriptChanged` 与重新交付的内容。填写源文本可载入新实例，已有会话可省略源文本以沿用当前脚本和语言。成功后换发会话令牌 |
| `lint(source, declarations = "")` | 返回带行列的诊断数组。可传一份标签声明 JSON 文本 |

每次剧情操作返回的字典包含 `status`、`sessionId`、`token`、有序的 `deliveries` 及本次 `evaluationRequests`。令牌包含 `sessionId` 和 `presentationId`。按顺序消费 `deliveries` 中的 `{kind, value}`，其中 `kind` 为 `output`、`tags`、`diagnostic` 或 `clockReset`。`output.value` 有 `trackId`、`token`，以及按需出现的 `payload` 或 `choice`。输出的数字 `kind` 依次是 `0` 新内容、`1` 语言刷新、`2` 轨结束、`3` 会话结束、`4` 快照恢复。失败返回 `error`，Core 已产生的部分交付仍随结果返回。快照只持久化 Core 的会话状态，宿主负责保存世界状态和展示进度。

**条件求值不得改变游戏状态。** 同一条条件链或一个菜单里的未知表达式作为一批交付，其中可能有最终未采用的条件。读档恢复待求值状态后，用恢复后的会话 ID 答复。

```gdscript
var session := KtorySession.new()
var first := session.start(": First\n: Second")
for delivery in first.deliveries:
    if delivery.kind == "output" and delivery.value.payload != null:
        print(delivery.value.payload.content)
var second := session.step(first.token)
```

## KtoryPlayer

Add Node 中可添加 `KtoryPlayer`。连接信号后调用 `play()` 运行 **Story**，也可用 `start(source, entry, primary, secondary)` 传入脚本文本。**Play On Ready** 可在进入场景时开始。播放器在 `_process(delta)` 中驱动内置钟和呈现策略。使用 **Manual Tick** 的宿主按自己的更新顺序调用 `tick(delta)`。

| 信号 | 宿主动作 |
| --- | --- |
| `stage_started()`、`stage_frame(frame)`、`stage_skip()` | 播放前启用 `stage_enabled` 时，分别通知启动、按序交付持续状态和新动作、结束可跳过的过渡。可用 `reduce_stage_motion` 关闭额外转场等待。详见[舞台模板](../ktory-godot-package.md) |
| `line_shown(track_id, line)` | 在该轨显示新对白。使用 `line.text.primary`、`line.text.secondary` 与 `line.speakerName` 选择布局。每轨可独立显示 |
| `line_refreshed(track_id, line)` | 更新翻译和说话人，沿用原令牌 |
| `line_hidden(track_id)` | 撤下该轨的上一句 |
| `choices_presented(choice)` | 显示 `choice.options`，点击可选项时调用 `submit_choice(option.id, choice.token)` |
| `tags_dispatched(dispatch)` | 将 `dispatch.tags` 交给游戏的演出处理器，按来源轨路由 |
| `evaluation_requested(requests)` | 读取实际游戏状态，用 `provide_evaluations(session_id, answers)` 回答 |
| `clock_reset_requested(source_name)` | 重置实际外部钟，并使用 `update_clocks(session_id, samples)` 推送新位置 |
| `fast_forward_requested(track_id, token)` | 文本表现层直接显示该拍全文 |
| `completed`、`stopped`、`error(message)` | 分别处理自然结束、显式停止或出错 |

默认 `auto_complete_printing` 适合立即显示全文。接入打字机时将其关闭，使用 `notify_printing_finished(line.token)` 回报该句全文完成，并用发起输入时捕获的令牌调用 `advance(token)`。辅助轨的显示寿命仍认自己的令牌，剧情推进和选择输入只由 Main 接收。自然完成后，最后一条显示仍可按它的 `.duration` 收尾。语言切换用 `set_languages(primary, secondary)`，更新译文不重放标签。

从 `line.text.primary` 等各语言结果读取 `segments`。按顺序显示 `text`，保留 `isLiteral=true` 的字面文本和空白，使用 `tag` 中的参数调节停顿或样式，并在 `endTag` 中关闭样式。Godot Minimal UI 将 `b`、`i`、`s` 映射为 BBCode，将 `ruby` 注音作为小字括注显示。报告全文显示完成前，将 `<.wait>` 计入打字阶段。

游戏在提交当前可选项时撤下自己的选择界面。分支可能先等待时钟，后续对白会在门控解除时到达。

### 播放器存读档

- `save_snapshot()` 返回含 `snapshot` 字符串的字典。
- `load_snapshot(snapshot, source = "", primary = "", secondary = "", stage_state = "")` 的末参为可选的舞台持续状态 JSON。方法返回恢复后的会话交付及 `scriptChanged`。省略源文本时优先使用当前剧本，尚未启动的播放器使用 **Story** 槽。两种语言都留空时使用节点配置。指定任一语言时应用这组语言，空主语言取脚本默认值，空副语言关闭副语言。
- 读档成功后，播放器换发会话令牌，按原呈现顺序发出恢复的 `line_shown` / `choices_presented`，并重建呈现策略。已派发过的剧情标签不会重放。读档失败返回 `error`，当前会话仍可继续。两个方法都应在信号批次之外调用，可用 `call_deferred` 从信号回调安排存读档。

每批最多处理 64 条命令。到达上限且仍有工作时，Godot Output 会报告警告。剩余命令在下一次 `tick(delta)` 或播放器命令执行时继续。

## 本地回归

```sh
python3 scripts/build-godot.py macos
"$GODOT" --headless --path godot --editor --quit-after 120 --max-fps 60
"$GODOT" --headless --path godot --script "$PWD/godot/sandbox/api.gd"
```

Godot 4.7.2 的 `--import` 在首次导入完成后可能退出崩溃，本机 Steam 版和 Linux CI 均有记录。以上用带帧数上限的普通编辑器启动流程完成首轮导入。测试通过时输出 `KTORY_GODOT_API_OK`。
