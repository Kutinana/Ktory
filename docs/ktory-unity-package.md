# Ktory Unity 包接入

## 三层职责

- **Ktory.Core** 程序集保留已有托管类型和会话观察 API。自 0.1.0-preview.4 起，Unity 播放器通过包内的 Rust 插件执行剧情、语言回退、播放头和逻辑时钟。iOS 和 WebGL 静态链接，桌面及 Android 使用动态库。
- **Ktory.Unity**（2022.3+）：`KtoryPlayer` 统一管理播放、Main 输入、打印完成、显示寿命、时钟采样和会话令牌。无 UI 或输入系统依赖；Play Mode 自动注册到 **Window → Ktory → Debugging**。
- **Minimal UI**：Package Manager → Ktory for Unity → Samples → Import。模板复制到项目 Assets/Samples 后归项目维护，可以改 prefab、样式、输入或资源处理；升级包不应覆盖项目自己的改版模板。

iOS 插件仅含真机 `arm64` 切片（`aarch64-apple-ios`），通过 `__Internal` 静态链接。当前包不提供 iOS Simulator 切片。

## 最快接入

1. 项目安装 uGUI、TMP（2022.3 使用 TMP 3.0.x；Unity 6 使用 uGUI 2.x），导入 TMP Essential Resources，并给需要的语言配置字体及 fallback。
2. 把模板的 `MinimalUI.prefab` 放入场景（已有 EventSystem 时可用已有输入模块）。将导入的 .ktr TextAsset 指定为 Player 的 script；入口空为根段，主语言空跟随剧本，副语言空关闭。设置 `playOnStart` 或由游戏显式调用 `Play()`。
3. 剧本需要立绘或 BGM 时，通过 Create → Ktory 创建 Portrait Set 和 Audio Set，按脚本中的 ID／文件名绑定 Sprite 和 AudioClip。配置 handler 的资源表。将时钟组件的 `bgm` 指向同一个 `BgmTagHandler`，让 Player 每帧把它的播放位置推送到 `music.position`。
4. 单击、空格和 Enter（含小键盘 Enter）都交给 `Advance()`。对话框右下角的三角指示器读取 `AwaitingAdvance`，主句打印完成、当前没有选项且可以手动推进时才显示。点击选项只调用展示时取得的提交回调。`Stop()` 或重新播放会使旧回调失效。

Minimal UI 把全身立绘放进一个下沿对齐对话框上沿的遮罩里，只露出上半身；对话框里名字、正文、副语言自上而下排列，名字行高度固定，旁白时正文不跳动。默认让立绘淡入上移，离场时淡出，同侧换人时先淡出旧立绘。正文用打字机效果，歌词整句淡入淡出并在换句时交叉过渡。这些效果都在导入后的模板展示层，可以在项目里调整。歌词的 `TickVisuals` 跟随播放器的时间步进，在显示到期或被替换后仍可继续淡出，打印完成和剧本计时独立于歌词的视觉过渡。

`StoryEndPanel` 在剧本正常结束且最后的计时显示到期后清空舞台、淡出立绘与音乐，并在歌词退场过渡结束后淡入随主语言切换的结束标题和重播按钮。导入后可在自己的 prefab 中调整面板样式，或修改组件中的文案和结束行为。

## Web Reader 与 Minimal UI 的示例标签

这些标签是示例自带的约定，不是 Ktory 语法。导入的模板归你的项目所有，可以按游戏改名、改参数或整套换掉；只有 `.wait`、`.at` 等保留字由 Ktory 执行。

| 标签 | 参数和行为 |
| --- | --- |
| `.playBgm(track, volume=0.8, loop=false)` | `track` 必填，可用第一个位置参数或命名参数。再次播放同一首时应用本次音量和循环设置，暂停的曲目从原处续播。 |
| `.setBgmVolume(volume, seconds=0)` | `volume` 必填，可用第一个位置参数或命名参数。`seconds` 是变更音量的时长，默认立即生效。 |
| `.pauseBgm()` | 暂停并保留播放位置。 |
| `.stopBgm(seconds)` | `seconds` 可用第一个位置参数或命名参数，省略时立即停止。 |
| `.portrait(id, side)` | `id` 必填，`side` 可选，两者均可用命名参数。`side` 为 `left` 或 `right`，省略时 Web Reader 用左侧、Minimal UI 用 `defaultSlot`。`id=none` 隐藏指定侧。 |
| `.typeMethod(method, charsPerSecond=…, duration=…)` | Minimal UI 专用。`method` 必填，支持 `Typewriter`、`Fade`、`Instant`，可用第一个位置参数或命名参数。后两个参数可选，分别指定每秒字符数和淡入秒数。 |

音量取 0 到 1，时长以秒为单位，`loop` 使用布尔值。无效参数在试读器控制台或 Unity Editor 日志中给出行号，剧本继续推进。`music.position` 暂停时保留暂停点，淡出停止后、没有曲目或加载未就绪时无值。

每句对白、旁白和空输入锚点都按本句的有效 `.portrait` 重新决定两侧，省略的一侧隐藏。`@speaker` 声明的说话人默认标签继续参与。指令拍有 `.portrait` 时同样重算两侧，其余指令拍保留立绘。Minimal UI 的立绘位用于 Main 对白。

## 声明项目标签

把 `ktory.tags.json` 放在工程根目录、`Assets` 或工程内的 `Packages` 下。在 JSON 的 `tags` 中填写项目实际处理的标签名和参数，例如 `{"tags":{"shake":{}}}` 声明无参的 `.shake`。Minimal UI 导入后自带一份清单，可按项目需要修改。整个工程共享同一套声明，多份清单会合并并给出提醒。没有清单时，导入不会提示未声明标签。需要关闭单个剧本的标签检查时，在文件开头加一行 `@tagCheck: off`。

清单增删或保存后，选择 **Tools → Ktory → Recheck Scripts** 更新现有剧本的导入警告。菜单也能处理工程根目录和删除的清单，这些变化可能发生在 Unity 资产数据库之外。

## 接自己的 UI

在项目程序集引用 Ktory.Unity 和 Ktory.Core，继承 `KtoryLinePresenter`、`KtoryChoicePresenter`、`KtoryTagHandler`、`KtoryClockSource` 中需要的基类，绑定到 player。文字使用各自语言的结构化 Segments（literal 片段不能解析为富文本）。打印完成由 presenter 的 Tick 单次报告；RevealImmediately 和 Refresh 不应重播入场。默认辅助 presenter（空 trackName）共享一个显示位置，最后送达的语句占用它；多个独立显示位置请分别配置。未配置的辅助轨仍执行。

Player 收到 Core 的 `TurnResult` 后按交付顺序调用标签 handler 和 presenter。`CurrentPayload` 是标签派发时的快照，可能为空；关联的完整拍通过后续 `OnBeat` 提供。切语言只刷新呈现，已开始的固定等待／duration 继续计时。主文本切换时立即显示全文，正在打印的拍从显示完成起开始停留。

自有播放器直接使用 Core 控制器时，按 `PresentationResult.Deliveries` 的顺序消费操作结果。`TurnCompleted` 提供自动推进产生的 `TurnResult`，`FastForwardRequested` 和 `HideRequested` 按令牌作用于对应显示。快显后无需再通知控制器打印完成。若由宿主推进，设置 `PresentationController.AutoStepSequencer = false`，用 `AdvanceRequested` 的令牌提交 Step，再建立下一拍。内置 Player 已处理这些交付。

Player 每帧调用各 `KtoryClockSource.ReadPosition()`，并把样本批量推送给 Core。返回 null 表示暂无值。外部时钟出现重置请求时，Player 调用对应组件的 `ResetPosition()`，随后在帧更新中推送实际位置。Minimal UI 的音频来源把可用的 BGM 播放头归零，暂停中的曲目继续保持暂停。

`conditionMode` 默认是 `AskHost`。游戏可以设置 `player.EvaluateCondition`，在收到请求后根据世界状态返回布尔值。异步接入可读取 `CurrentSequencer.GetPendingEvaluations()`，收齐答案后调用 `player.ProvideEvaluations(sessionId, answers)`。独立试读可选择 `TreatUnknownAsTrue`，需要默认拒绝未知条件的宿主可选择 `TreatUnknownAsFalse`。

时钟返回 null 表示无值，不用 0 代替；`manualTick = true` 后每次显式 Tick 相当于一帧。自然结束触发 Completed，但末句显示及 duration 仍可继续；Stop 清理显示及资源处理器。`HasPendingDisplayLifetime` 是只读属性，表示已绑定展示组件的主轨或辅助轨上仍有有限显示期尚未到期，包括计时开始前正在打印的句子。

## 存档与读档

当前拍已交付或正在等待选择时，可调用 `player.SaveSnapshot()`，把返回的字符串和宿主自己的状态（条件变量、好感度、背包、立绘、BGM 等）存进同一份存档。

读档的顺序：
1. 设置好 `player.script` 和需要的语言。
2. 恢复宿主自己的状态。
3. 调用 `player.LoadSnapshot(snapshot)`。

读档后，播放器重新交付当前的对白或选择，并换一个新的会话令牌。它不会重放标签、不会调用 `OnBeat`，也不会清理现有标签 handler 已经产生的效果。打字、停留和显示时长由表现层重新计时。自定义的台词 presenter 可以用 `KtoryLine.IsRestored` 判断这一句是不是读档恢复的。

`LoadSnapshot` 的结果：
- 返回 `true`：剧本指纹变了，但位置仍能对应上。
- 抛出 `Ktory.Core.Common.KtorySnapshotException`：位置对应不上、快照损坏，或快照版本无法识别。

如果游戏一启动就读档，可以关掉 `playOnStart`，免得在读档前先播放开头。

## 仓库测试工程

在仓库根目录运行：

```powershell
powershell -File scripts/unity-sandbox.ps1 -Test All
```

默认使用 Unity Hub 的 2022.3.62f3，可用 `-UnityVersion` 指定其他 2022.3 版本。Unity 6（6000.6.0f1）已用工程副本验证通过；Unity 6 打开时会把 TMP 迁入 uGUI 2.x 并改写清单，所以要在副本上验证，不要直接用 Unity 6 打开本工程。不传 Test 只生成工程；EditMode、PlayMode 可分别执行。脚本在本地暂存 UPM 包、导入模板，并把仓库的三语剧本《磷光》和 `phosphorescence.mp3` 复制到 Generated 目录。生成 ReaderSample 场景时，Audio Set 绑定开场循环 BGM，Portrait Set 绑定薄明（`hakumei`，左侧）和磷光（`phos`，右侧）的立绘。

Sandbox 需要安装四个字体文件 `NotoSerifJP-Regular.ttf`、`NotoSerifJP-SemiBold.ttf`、`NotoSerifSC-Regular.ttf` 和 `NotoSerifSC-SemiBold.ttf`。脚本会在 `%WINDIR%\Fonts` 和 `%LOCALAPPDATA%\Microsoft\Windows\Fonts` 查找，把字体复制到受忽略的 Generated 目录，并提示缺失的文件。ReaderSample 为每种字重生成 JP 和 SC 的动态 TMP 字体资产，两者互为回退。主、副语言分别按各自的语言代码选字体，`zh` 开头使用 SC，其余使用 JP。说话人用 SemiBold，其余文本用 Regular，`SetLanguages` 会同步刷新字体。包里模板的 `LanguageFonts` 映射默认留空，字体沿用项目配置。

打开 `unity/Sandbox`，载入 `Assets/ReaderSample/Generated/ReaderSample.unity`，点 Play。测试 XML 与日志位于 `artifacts/unity/`；Generated 和导入的 Samples 都不入库。Unity 必须能正常获取许可证、使用图形设备。
