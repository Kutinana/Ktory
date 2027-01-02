# Ktory Unity 包接入

## 欢迎窗口

在本机首次打开安装了此功能的项目时，Unity 会显示 **Ktory for Unity**。关闭后可从 **Window → Ktory → Welcome** 再次打开。窗口按用户和项目记录首次显示，脚本重编译、升级和批处理不会反复弹窗。右上角可切换中文、英文和日文。

1. 把自己的 UTF-8 剧本（`.ktr`）放入 `Assets`。Unity 会把它导入为 TextAsset。
2. 在 **UI 模板依赖** 中检查 uGUI 与 TextMeshPro，点击 **导入** 打开 TMP Essential Resources 的导入对话框。两个 UI 模板还需要 Unity 的 Audio 模块，缺少时窗口会提示。中文和日文剧本需要覆盖相应字符的 TMP 字体。
3. 从 **模板与工具** 导入 **Stage Standard UI** 或 **Minimal UI**，点击 **定位资源** 找到预制件。把它拖入场景，将剧本赋给 KtoryPlayer 的 **Script**，按 Play。**Debugging host probe** 可单独导入，参考 `DebuggableKtoryProbe.cs` 将自有播放器接入调试器。

**检查更新** 仅在点击后访问 GitHub 上的 `upm` 分支。Git 安装比较实际包提交，本地包和归档只能比较版本号。同版本号也可能有新的滚动提交。**复制 Git 地址** 会复制固定到所查提交的 UPM 地址。窗口不会自动改动项目依赖。

欢迎窗口与 Package Manager 使用同一份 Samples。导入的文件位于 `Assets/Samples`，归项目维护。窗口检测到当前版本或旧版本的同名示例目录时会定位已有副本，保留你的修改。需要重新导入时，先备份自己的改动，再使用 Package Manager。

## 三层职责

- **Ktory.Core** 程序集保留已有托管类型和会话观察 API。自 0.1.0-preview.4 起，Unity 播放器通过包内的 Rust 插件执行剧情、语言回退、播放头和逻辑时钟。iOS 和 WebGL 静态链接，桌面及 Android 使用动态库。
- **Ktory.Unity**（2022.3+）：`KtoryPlayer` 统一管理播放、Main 输入、打印完成、显示寿命、时钟采样和会话令牌。无 UI 或输入系统依赖；Play Mode 自动注册到 **Window → Ktory → Debugging**。
- **Minimal UI**：在欢迎窗口导入后，可以修改预制件、样式、输入和资源处理。

iOS 插件仅含真机 `arm64` 切片（`aarch64-apple-ios`），通过 `__Internal` 静态链接。当前包不提供 iOS Simulator 切片。

## Stage Standard UI

在欢迎窗口导入 **Stage Standard UI**，将 `StageStandard.prefab` 拖入场景。也可以通过 Package Manager → Ktory for Unity → Samples 导入。此模板可以单独使用，也可以与 Minimal UI 共存。

1. 给 `KtoryPlayer` 的 Script 或 Project 指定剧本。在 Stage Standard 上设置 **Asset Root**，填相对 `Resources/` 的目录名。示例为 `KtoryStageDemo`，内有 `backgrounds/`、`portraits/`、`cg/` 和 `audio/`。多文件剧本填写共用根目录。
2. Resources 以无扩展名的键读取，构建时每个目录内同一文件主名只放一种格式。WebP 需要可生成 Texture2D 的导入器。需要按完整路径加载时，可实现 `StageAssets.Find` 并绑定 Provider，例如查询项目预加载的 Addressables。
3. 模板内置的 OFL 字体子集只覆盖自带剧本中的字符。接入自己的剧本时，给 Font 指定覆盖目标字形的 TMP 字体，或添加 `LanguageFonts` 分语言配置。开播前可开启 Reduce Motion。默认 `.playBgm` 循环，只播一次请写 `loop=false`。
4. 用 `StageStandard.SaveStage()` 取得可序列化的 Checkpoint，调用 `RestoreStage(save)` 恢复。返回值表示剧本指纹是否变化。单独的 `SaveSnapshot()` 只保存剧情。
5. 自定义渲染可在 Play 前订阅 `KtoryPlayer.StageFrame`，按交付顺序解析 JSON，用 `StageSkip` 收束过渡。普通 Player 默认不启用。完整标签和图层见[舞台规格](https://github.com/Kutinana/Ktory/blob/main/docs/stage-standard-v1.md)。

从 `0.7.0-preview.1` 起，样例附带 `ktory.stage.v1.tags.json` 和 `ktory.stage.v1.animations.json`。前者可按需合并到项目声明中。后者列出内置预设各自接受的参数。常驻立绘与出入场规则见 [Stage Standard §3.2](stage-standard-v1.md#32-立绘与角色表演6-个)。

用 `tag.GetNamed<ParameterizedValue>("animation")` 读取结构化预设。接受简写时，先检查 `tag.NamedArgs` 中的值是否为字符串。自定义预设可设置 `StageStandard.ConfigureAnimation`，检查传入的 `ParameterizedValue.Name` 和参数，给 `StageAnimation.SampleCustom` 赋采样函数。采样结果 `StageSample` 的位移以视口宽高为单位，缩放为倍率，透明度在 0 到 1 之间。自有舞台也可直接调用 `StageAnimation.Evaluate(progress)`。读档恢复目标画面时不进行入场采样。

下面的接入步骤和两侧槽位示例适用于 Minimal UI。

## 最快接入

1. 项目安装 uGUI、TMP（2022.3 使用 TMP 3.0.x；Unity 6 使用 uGUI 2.x），导入 TMP Essential Resources，并给需要的语言配置字体及 fallback。
2. 把模板的 `MinimalUI.prefab` 放入场景（已有 EventSystem 时可用已有输入模块）。将导入的 .ktr TextAsset 指定为 Player 的 script；入口空为根段，主语言空跟随剧本，副语言空关闭。设置 `playOnStart` 或由游戏显式调用 `Play()`。
3. 剧本需要立绘或 BGM 时，通过 Create → Ktory 创建 Portrait Set 和 Audio Set，按脚本中的 ID／文件名绑定 Sprite 和 AudioClip。配置 handler 的资源表。将时钟组件的 `bgm` 指向同一个 `BgmTagHandler`，让 Player 每帧把它的播放位置推送到 `music.position`。
4. 单击、空格和 Enter（含小键盘 Enter）都交给 `Advance()`。对话框右下角的三角指示器读取 `AwaitingAdvance`，主句打印完成、当前没有选项且可以手动推进时才显示。点击选项只调用展示时取得的提交回调。`Stop()` 或重新播放会使旧回调失效。

Minimal UI 把全身立绘放进一个下沿对齐对话框上沿的遮罩里，只露出上半身；对话框里名字、正文、副语言自上而下排列，名字行高度固定，旁白时正文不跳动。默认让立绘淡入上移，离场时淡出，同侧换人时先淡出旧立绘。正文用打字机效果，歌词整句淡入淡出并在换句时交叉过渡。这些效果都在导入后的模板展示层，可以在项目里调整。歌词的 `TickVisuals` 跟随播放器的时间步进，在显示到期或被替换后仍可继续淡出，打印完成和剧本计时独立于歌词的视觉过渡。

`StoryEndPanel` 在剧本正常结束且最后的计时显示到期后清空舞台、淡出立绘与音乐，并在歌词退场过渡结束后淡入随主语言切换的结束标题和重播按钮。导入后可在自己的 prefab 中调整面板样式，或修改组件中的文案和结束行为。

## Minimal UI 的示例标签

此表仅适用于 Minimal UI。Web Reader 和 Stage Standard UI 遵循[标准舞台参数](stage-standard-v1.md)，其中 `.playBgm` 默认循环，立绘支持中间槽位。源码和已发布包的差异见 [STATUS](STATUS.md)。

这些标签是示例自带的约定，不是 Ktory 语法。导入的模板归你的项目所有，可以按游戏改名、改参数或整套换掉；只有 `.wait`、`.at` 等保留字由 Ktory 执行。

| 标签 | 参数和行为 |
| --- | --- |
| `.playBgm(track, volume=0.8, loop=false)` | `track` 必填，可用第一个位置参数或命名参数。再次播放同一首时应用本次音量和循环设置，暂停的曲目从原处续播。 |
| `.setBgmVolume(volume, seconds=0)` | `volume` 必填，可用第一个位置参数或命名参数。`seconds` 是变更音量的时长，默认立即生效。 |
| `.pauseBgm()` | 暂停并保留播放位置。 |
| `.stopBgm(seconds)` | `seconds` 可用第一个位置参数或命名参数，省略时立即停止。 |
| `.portrait(id, side)` | `id` 必填，`side` 可选，两者均可用命名参数。`side` 为 `left` 或 `right`，省略时用 `defaultSlot`。`id=none` 隐藏指定侧。 |
| `.typeMethod(method, charsPerSecond=…, duration=…)` | Minimal UI 专用。`method` 必填，支持 `Typewriter`、`Fade`、`Instant`，可用第一个位置参数或命名参数。后两个参数可选，分别指定每秒字符数和淡入秒数。 |

音量取 0 到 1，时长以秒为单位，`loop` 使用布尔值。无效参数在 Unity Editor 日志中给出行号，剧本继续推进。`music.position` 暂停时保留暂停点，淡出停止后、没有曲目或加载未就绪时无值。

每句对白、旁白和空输入锚点都按本句的有效 `.portrait` 重新决定两侧，省略的一侧隐藏。`@speaker` 声明的说话人默认标签继续参与。指令拍有 `.portrait` 时同样重算两侧，其余指令拍保留立绘。Minimal UI 的立绘位用于 Main 对白。

## 声明项目标签

把 `ktory.tags.json` 放在工程根目录、`Assets` 或工程内的 `Packages` 下。在 JSON 的 `tags` 中填写项目实际处理的标签名和参数，例如 `{"tags":{"shake":{}}}` 声明无参的 `.shake`。Minimal UI 导入后自带一份清单，可按项目需要修改。整个工程共享同一套声明，多份清单会合并并给出提醒。没有清单时，导入不会提示未声明标签。需要关闭单个剧本的标签检查时，在文件开头加一行 `@tagCheck: off`。

导入器复用工程的标签清单。新增、编辑、移动或删除清单后，编辑器会刷新依赖该声明的剧本，工程根目录中的清单也适用。**Tools → Ktory → Recheck Scripts** 可手动触发复查。

## 接自己的 UI

在项目程序集引用 Ktory.Unity 和 Ktory.Core，继承 `KtoryLinePresenter`、`KtoryChoicePresenter`、`KtoryTagHandler`、`KtoryClockSource` 中需要的基类，绑定到 player。文字使用各自语言的结构化 Segments（literal 片段不能解析为富文本）。打印完成由 presenter 的 Tick 单次报告；RevealImmediately 和 Refresh 不应重播入场。默认辅助 presenter（空 trackName）共享一个显示位置，最后送达的语句占用它；多个独立显示位置请分别配置。未配置的辅助轨仍执行。

Player 收到 Core 的 `TurnResult` 后按交付顺序调用标签 handler 和 presenter。`CurrentPayload` 是标签派发时的快照，可能为空；关联的完整拍通过后续 `OnBeat` 提供。切语言只刷新呈现，已开始的固定等待／duration 继续计时。主文本切换时立即显示全文，正在打印的拍从显示完成起开始停留。

自有播放器直接使用 Core 控制器时，按 `PresentationResult.Deliveries` 的顺序消费操作结果。`TurnCompleted` 提供自动推进产生的 `TurnResult`，`FastForwardRequested` 和 `HideRequested` 按令牌作用于对应显示。快显后无需再通知控制器打印完成。若由宿主推进，设置 `PresentationController.AutoStepSequencer = false`，用 `AdvanceRequested` 的令牌提交 Step，再建立下一拍。内置 Player 已处理这些交付。

Player 每帧调用各 `KtoryClockSource.ReadPosition()`，并把样本批量推送给 Core。返回 null 表示暂无值。外部时钟出现重置请求时，Player 调用对应组件的 `ResetPosition()`，随后在帧更新中推送实际位置。Minimal UI 的音频来源把可用的 BGM 播放头归零，暂停中的曲目继续保持暂停。

`conditionMode` 默认是 `AskHost`。游戏可以设置 `player.EvaluateCondition`，在收到请求后根据世界状态返回布尔值。异步接入可读取 `CurrentSequencer.GetPendingEvaluations()`，收齐答案后调用 `player.ProvideEvaluations(sessionId, answers)`。独立试读可选择 `TreatUnknownAsTrue`，需要默认拒绝未知条件的宿主可选择 `TreatUnknownAsFalse`。

时钟返回 null 表示无值，不用 0 代替；`manualTick = true` 后每次显式 Tick 相当于一帧。自然结束触发 Completed，但末句显示及 duration 仍可继续；Stop 清理显示及资源处理器。`HasPendingDisplayLifetime` 是只读属性，表示已绑定展示组件的主轨或辅助轨上仍有有限显示期尚未到期，包括计时开始前正在打印的句子。

## 存档与读档

当前拍已交付或正在等待选择时，可调用 `player.SaveSnapshot()`，把返回的字符串和宿主自己的状态（条件变量、好感度、背包、立绘、BGM 等）存进同一份存档。

1. 设置好 `player.script` 或 `player.project` 和需要的语言。
2. 准备同一存档的宿主状态。若回调需要先看到这些变量，保留可撤回的副本。
3. 调用 `player.LoadSnapshot(snapshot)`。恢复失败时保留原有宿主状态及原档。

读档后，播放器重新交付当前的对白或选择，并换一个新的会话令牌。它不会重放标签、不会调用 `OnBeat`，也不会清理现有标签 handler 已经产生的效果。打字、停留和显示时长由表现层重新计时。自定义的台词 presenter 可以用 `KtoryLine.IsRestored` 判断这一句是不是读档恢复的。

`LoadSnapshot` 同版返回 `false`，成功迁移时返回 `true`。格式错误、未知版本、缺少映射或位置无法对应时抛出 `Ktory.Core.Common.KtorySnapshotException`，原播放会话仍然有效。

如果游戏一启动就读档，可以关掉 `playOnStart`，免得在读档前先播放开头。

### 发行后修改剧本

从 `0.5.0-preview.1` 开始，Unity 包会在构建时处理 `Assets` 下通过 Ktory 导入的 `.ktr`。独立文本和多文件项目入口分别归档。成功的非 Development Build 会把结构基线写入 `ProjectSettings/KtoryReleases/`。把这个目录和原资产的 `.meta` 一起纳入版本控制，换电脑或在 CI 上构建时保留它们。普通导入、Play Mode 和开发构建不会增加发行记录。可以用任意文本编辑器改稿。

构建时 Core 从每个旧版直接生成到当前版的映射。Unity 将映射作为临时 Resources 打包，完成后清理。玩家可跳过中间版本。编辑器根据已保存的基线预览迁移。原句前增删台词不影响唯一对应，继续时会读到原句后新增的内容。原句被删除、同句重复无法区分、控制条件改变、挂起求值跨版或缺少旧基线时可能无法恢复。迁移不补跑旧操作，宿主负责自己的变量和舞台兼容性。请勿用原地重存覆盖失败的存档。

自定义宿主或运行时生成的剧本可通过 `KtorySequencer.ExportReleaseBaseline()` 留存发行基线，在新版本上用 `BuildSnapshotMigration(oldBaseline)` 生成映射，读档时调用 `RestoreReleaseSnapshot(snapshot, migration)`。低层 `RestoreSnapshot(snapshot)` 仍按 v1 旧路径校验，不提供发行版迁移保障。

## 升级迁移（pre-1.0）

### 移除 `LexicalScanner` 与 `TagParser`

为保持原生 Rust Core 作为唯一的剧本解析实现，`Ktory.Core` 在 pre-1.0 移除了旧版托管解析辅助类 `Ktory.Core.Parser.LexicalScanner` 和 `Ktory.Core.Parser.TagParser`（及其全部 6 个 `public static` 方法）。升级 `com.ktory.unity` 时，直接引用这两个类的项目代码会产生编译错误；共享 AST 类型（如 `KtoryFile`、`TextStep`、`DirectiveStep`、`TagData`）与解析入口 `KtoryParser.Parse` 均保持不变。

#### 解析完整剧本：`KtoryParser.Parse`

需要解析 `.ktr` 剧本时，统一调用 `KtoryParser.Parse(string source)`。该方法直接委托给原生 Rust Core，一次性完成 `//` 注释剥离（同时保留引号内容与 `https://` 等 URI）、台词文本提取、多语言变体和标签参数解析：

```csharp
using Ktory.Core.Ast;
using Ktory.Core.Parser;

KtoryFile file = KtoryParser.Parse(source);
foreach (StepNode step in file.RootBlock.Steps)
{
    if (step is TextStep text)
    {
        // 正文已由 Rust Core 剥离注释与尾部标签
        string line = text.GetText(requestedLocale: null, defaultLocale: file.DefaultLang, out _);
        // step.Tags 包含解析后的 TagData 列表（含 PositionalArgs 与 NamedArgs）
        foreach (TagData tag in text.Tags)
        {
            // 处理标签
        }
    }
}
```

如果剧本包含命名段落（`=== label ===`），可继续通过 `file.Blocks` 遍历全部段落；运行时播放与标签派发则直接使用 `KtoryPlayer` 或 `KtorySequencer`（`TurnResult.TagDispatches`）。

#### 独立方法迁移路径与无直接替代的辅助方法

`Ktory.Core` 不再提供独立的 C# 词法或标签字符串解析器，以下 6 个原公开静态方法均没有 1:1 的独立 FFI 替代接口：

| 已移除方法 | 支持的迁移路径 | 是否有直接替代 |
| --- | --- | --- |
| `LexicalScanner.StripComment(string line)` | 整本剧本改用 `KtoryParser.Parse(source)`，Rust Core 会自动剥离 `//` 注释并保留双引号和 URI 中的 `//`。若宿主工具需要在 `.ktr` 剧本之外单独去注释，请在宿主项目内自行维护轻量辅助函数。 | 无直接独立替代 |
| `LexicalScanner.TryExtractTrailingTags(string content, out string cleanContent, out List<TagData> tags)` | 整本剧本改用 `KtoryParser.Parse(source)`，从 `TextStep.GetText(...)` 与 `TextStep.Tags` 读取正文和尾部标签。若确需单独解析一行旁白／对白，可包装为最小剧本片段（如 `KtoryParser.Parse(": " + content)`）后读取 `file.RootBlock.Steps[0]`（`TextStep`）。 | 无直接独立替代 |
| `TagParser.ParseTags(string input)` | 剧本内标签改用 `KtoryParser.Parse(source)` 读取 `StepNode.Tags`（播放期读取 `TurnResult.TagDispatches`）。若确需通过 Rust Core 解析独立标签串（如 `.wait(seconds=2) .sfx("hit")`），可包装为指令行 `KtoryParser.Parse("# " + input)` 后读取 `DirectiveStep.Tags`。 | 无直接独立替代 |
| `LexicalScanner.IsUriScheme(string text, int slashIndex)` | 底层扫描辅助方法。`.ktr` 解析内部已由 Rust Core 处理；剧本外若需识别 URI，请改用 `System.Uri.TryCreate` 或宿主自定义逻辑。 | 无直接替代 |
| `TagParser.TryParseTagSequence(string input, int startIndex, out List<TagData> tags, out int endIndex)` | 底层偏移扫描辅助方法。整本剧本请改用 `KtoryParser.Parse(source)`，独立标签串可包装为 `"# " + input` 解析；如需按字符偏移增量扫描，请在宿主项目自行实现。 | 无直接替代 |
| `TagParser.TryParseArguments(string input, ref int i, TagData tag)` | 底层原地参数扫描辅助方法。请改用 `KtoryParser.Parse` 获取已填充 `TagData.PositionalArgs` 与 `TagData.NamedArgs` 的标签对象。 | 无直接替代 |

## 仓库测试工程

在仓库根目录运行：

```powershell
powershell -File scripts/unity-sandbox.ps1 -Test All
```

默认使用 Unity Hub 的 2022.3.62f3，可用 `-UnityVersion` 指定其他 2022.3 版本。Unity 6（6000.6.0f1）已用工程副本验证通过；Unity 6 打开时会把 TMP 迁入 uGUI 2.x 并改写清单，所以要在副本上验证，不要直接用 Unity 6 打开本工程。不传 Test 只生成工程；EditMode、PlayMode 可分别执行。脚本在本地暂存 UPM 包、导入模板，并把仓库的三语剧本《磷光》和 `phosphorescence.mp3` 复制到 Generated 目录。生成 ReaderSample 场景时，Audio Set 绑定开场循环 BGM，Portrait Set 绑定薄明（`hakumei`，左侧）和磷光（`phos`，右侧）的立绘。

Sandbox 需要安装四个字体文件 `NotoSerifJP-Regular.ttf`、`NotoSerifJP-SemiBold.ttf`、`NotoSerifSC-Regular.ttf` 和 `NotoSerifSC-SemiBold.ttf`。脚本会在 `%WINDIR%\Fonts` 和 `%LOCALAPPDATA%\Microsoft\Windows\Fonts` 查找，把字体复制到受忽略的 Generated 目录，并提示缺失的文件。ReaderSample 为每种字重生成 JP 和 SC 的动态 TMP 字体资产，两者互为回退。主、副语言分别按各自的语言代码选字体，`zh` 开头使用 SC，其余使用 JP。说话人用 SemiBold，其余文本用 Regular，`SetLanguages` 会同步刷新字体。包里模板的 `LanguageFonts` 映射默认留空，字体沿用项目配置。

打开 `unity/Sandbox`，载入 `Assets/ReaderSample/Generated/ReaderSample.unity`，点 Play。测试 XML 与日志位于 `artifacts/unity/`；Generated 和导入的 Samples 都不入库。Unity 必须能正常获取许可证、使用图形设备。
