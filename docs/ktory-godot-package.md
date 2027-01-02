# Ktory Godot 包接入

## 安装和打开示例

`ktory-godot-<version>.zip` 同时包含 `project.godot` 和 `addons/ktory/`。解压后用 Godot 项目管理器导入 `project.godot`，按 **F5** 打开示例菜单。接入已有项目时，把 `addons/ktory/` 完整合并到项目的 `addons/` 下，然后在 **Project Settings → Plugins** 启用 **Ktory**。保留插件下的 `bin/`，Godot 会按目标平台选取扩展库。

| 层 | 负责的工作 |
| --- | --- |
| `KtorySession` | 无场景树的 Rust Core 会话和有序 Dictionary 交付，适合自定义播放器和测试 |
| `KtoryPlayer` | Main 输入、选择、两套语言、多轨显示寿命、时钟样本和快照，通过原生信号交付 |
| `MinimalUI` | 可编辑 Control 场景，包含对白、选项、立绘、歌词、音乐和重播界面，由游戏负责素材与呈现 |

已在 **Godot 4.2-stable** 验证 macOS 原生 API 与导入器，六平台冒烟使用 **Godot 4.7.2**。Web 单线程动态扩展的引擎版本下界为 Godot 4.3，现成包的 Web 二进制使用 4.7.2 模板对应的 Emscripten 4.0.20。实际导出使用与编辑器版本一致的模板。[配置和构建记录](phase-2/godot-smoke.md)

示例使用资源类型提示，在 Godot 4.2 首次扫描新项目时延后解析原生类型。4.2 使用串行导入兼容旧版编辑器，在插件退出时恢复设置。用 4.7.2 可以直接打开并按本表导出。

## Stage Standard

使用同一份源码构建原生扩展与插件。打开 `res://addons/ktory/examples/stage_standard/stage_standard.tscn`，按 **F6** 试播 **First Light**。也可将场景实例化到自己的 UI 下。模板复用 Minimal UI 的文字与输入层，保留 `examples/minimal_ui/` 目录。

- 给根节点的 **Story** 绑定剧本。默认从剧本目录或多文件项目根目录找素材，**Asset Root** 可覆盖。按[舞台规格](stage-standard-v1.md)放置图片与音频。按场景依赖导出时，显式包含通过资源名动态查找的素材。
- 需要减少动态效果时，在播放前勾选 **Reduce Motion**。舞台默认循环播放 BGM，单次播放请写 `loop=false`。
- 用 `save_stage()` 与 `restore_stage(saved)` 保存和恢复剧情、舞台、平移及音频位置，检查返回字典的 `error`。若需标签检查，把随包的 `ktory.stage.v1.tags.json` 合并到项目声明。
- 舞台示例目录另含预设表 `ktory.stage.v1.animations.json`。将 `animation` 写在 `portraitEnter`、`portraitExit`、`showUi` 或 `hideUi` 上。下方原有六平台导出矩阵不包含新舞台的逐平台验证。

```ktory
@speaker actor: en="Orbit"
  .portrait(orbit, left)
#.portraitEnter(actor, animation=slide(from=bottom, seconds=0.4))
actor: Hello.
: The portrait stays on stage.
#.portraitExit(actor, animation=fade)
```

这段脚本使用舞台示例的 `observatory` 素材目录。角色在发言时高亮，旁白期间仍然在场。单句 `.portrait` 的作用范围不变。立即跳过、减少动态效果和恢复存档都直接采用目标状态。

通过 `tags_dispatched` 信号接收自定义标签时，`tag.namedArgs.animation` 中的带参数值是一个 Dictionary。读取 `name`、`positionalArgs` 和 `namedArgs` 即可，无需解析字符串。可通过 `view.register_animation("memory", sampler)` 注册项目的 Callable，在标准预设之外自定义动画。它接收原始预设字典、目标槽位或 `ui`、是否进入、缓动后的进度和当前帧的姿态字典。设置 `pose.offset`（以画布宽高为单位的 Vector2）、`pose.opacity` 或 `pose.scale` 后返回 `true`。返回 `false` 则采用标准淡入淡出。

## 从 Minimal UI 接入

1. 将 `addons/ktory/examples/minimal_ui/minimal_ui.tscn` 复制到游戏自己的目录，实例化或继承后调整布局。导入 `.ktr`，把资源指定给 **Story**。
2. 配置左右立绘的纹理资源和 BGM 的音轨资源。示例以标签参数中的资源 ID 查表，不需要为对白逐句绑定节点。
3. 连接游戏输入。按当拍令牌推进 Main，按菜单令牌提交选项。模板的按钮、空格和 Enter 使用同一条推进路径。
4. 在项目内维护 `ktory.tags.json`。保存剧本后的导入会运行 Core Lint，并在 Output 显示路径、行列和诊断码。

模板用 `RichTextLabel` 呈现结构化文字。普通片段可保留 BBCode，`isLiteral` 片段按原文字面显示。辅助轨走独立的歌词区域，Main 仍独占选择和点击。示例内置的 OFL 字体覆盖已附带的中、日、英文文本。接入自己的稿件时，可以在主题里替换字体或增补完整的字体回退。[Godot 原生 API](phase-2/godot-api.md)

### 示例标签和外部钟

`.portrait(id, side)` 取纹理和左右槽，`.playBgm(track, volume, loop)` 由示例的 `AudioStreamPlayer` 处理。标签名称和资源表归项目维护。要让其他脚本复用这些名字，将它们登记在项目标签清单中。

模板将实际 BGM 播放头的秒数推送到 `music.position`。剧本用 `.clock(name=..., source="music.position")` 声明外部钟，在歌词轨用 `.at(..., clock=...)` 等待对应位置。播放器暂停时位置保持，音轨不可用时返回空值。收到 `clock_reset_requested` 后由模板重置实际播放头，再推送新位置。

### 示例

- **First Light** 演示三槽舞台、镜头、CG、配乐与选择分支。
- **《磷光》**使用与 Unity 相同的三语剧本、两张立绘和开场 BGM。Godot 示例还附带一组以同一 BGM 播放头驱动的短字幕，演示带时钟门控的歌词区域。仓库的原始故事和音轨可以继续独立编辑。
- **灯室**演示条件求值、选择首拍停顿和存读档。游戏端的灯状态与 Core 快照一起保存。读档会恢复对应对白或菜单并换发令牌。

## 接自己的 UI 与存档

连接 `line_shown`、`line_refreshed`、`line_hidden`、`choices_presented` 和 `tags_dispatched`。切语言时按原令牌刷新正文和名字，标签只在剧情进入时派发。使用游戏自己的打字机时关闭 `auto_complete_printing`，用 `notify_printing_finished(token)` 回报全文完成。延迟输入必须携带它发起时的原始令牌。

`evaluation_requested` 给出本批需要求值的请求。由游戏读取实际状态，再通过 `provide_evaluations(session_id, answers)` 回答。自定义时钟用 `update_clocks(session_id, samples)` 推送名称到秒数的字典，`null` 清除之前的样本。

把 `save_snapshot().snapshot` 与背包、条件变量、BGM 位置等游戏状态一起存储。读档时恢复游戏状态，再调用 `load_snapshot(snapshot)`。播放器用新令牌重交付保存点的对白或选项，重建显示计时。快照结果通过 `scriptChanged` 标出剧本指纹变化，错误由 `error` 字段返回。信号派发过程中需要存读档时，用延迟调用安排到批次外。[快照方法和队列语义](phase-2/godot-api.md#播放器存读档)

## 导出与实测矩阵

先在 **Manage Export Templates** 安装匹配编辑器的模板。包中包含以下同名预设，在 **Project → Export** 选目标并设置输出路径。桌面和移动端可按发布目标填写自己项目的标识符和签名配置。

| 平台 | 预设与输出 | 验证环境和限制 |
| --- | --- | --- |
| Windows | **Windows** 导出 `.exe`，保留配套 PCK 和 `ktory_gdext.dll` | x86_64 示例导出在 Wine Staging 11.23 启动并加载扩展。Windows 矩阵编译用 MSVC |
| macOS | **macOS** 选 Universal，导出 `.app` | arm64 原生和 Rosetta x86_64 跑过冒烟。分发给其他用户时使用自己的签名和公证 |
| Linux | **Linux** 导出 x86_64 ELF，随包放置 PCK 和 `libktory_gdext.so` | QEMU 用户态、Debian 12 glibc 2.36 验证过 x86_64 导出。CI 矩阵在 Ubuntu 22.04 编译 |
| Android | **Android** 配置 SDK 和 JDK，再导出 APK | 包含 arm64-v8a、armeabi-v7a、x86_64。调试签名副本在 ARM64 API 35 模拟器打开了示例菜单；另两种 ABI 核对过 APK 内的库。实机安装需要签名 |
| iOS | **iOS** 导出 Xcode 工程，使用 Xcode 构建。扩展以静态 XCFramework 交付 | 真机 arm64 完成无签名链接，arm64 iPhone 模拟器打开了示例菜单，x86_64 模拟器完成冒烟版链接。本机模板缺少 arm64 模拟器引擎切片时需补齐，设备部署使用自己的 Team ID 和描述文件 |
| Web | **Web** 启用 Extensions Support，关闭 Thread Support，导出 `index.html`，部署整个目录 | Chrome 通过普通 HTTP 加载 4.7.2 单线程 dlink 导出和独立 `ktory_gdext.wasm`。点击开始后，观察到由真实 BGM 播放头释放的中文字幕 |

命令行导出、选定工具链和 iOS 模拟器模板的 `lipo` 检查见[全平台构建指南](phase-2/godot-smoke.md)。Web 在编辑器中运行时也应选与扩展匹配的 dlink 模板。为保留浏览器端的音频权限，从示例的开始按钮启动。

## 从仓库构建和验证

在仓库根目录构建当前桌面平台，然后暂存示例资源。下面以 macOS 为例，`GODOT` 指向 Godot 标准版可执行文件。

```sh
python3 scripts/build-godot.py macos
python3 scripts/stage-godot-samples.py
python3 scripts/check-godot.py "$GODOT"
"$GODOT" --headless --path godot --script "$PWD/godot/sandbox/demos.gd"
"$GODOT" --path godot res://addons/ktory/examples/demo_menu.tscn
```

[本地检查](../scripts/check-godot.py)先启动有帧数上限的无头编辑器，再用独立进程运行 `api.gd`。它会加载灯室的 `KtoryScript` 并与磁盘上的剧本比对。API 和 `demos.gd` 的成功标记分别是 `KTORY_GODOT_API_OK` 和 `KTORY_GODOT_DEMOS_OK`。

macOS 官方版 4.2.2 即使导入空项目也可能在自动退出时返回 1，见 [Godot #83449](https://github.com/godotengine/godot/issues/83449) 和[上游修复](https://github.com/godotengine/godot/pull/89229)。只有 `4.2.2.stable.official.15073afe3` 的编辑器返回 1、日志无错误、扫描导入和清理均有完成记录时，检查脚本才会继续验证资源和 API。验证进程必须返回 0 且输出成功标记。其他版本仍要求编辑器返回 0。

`.github/workflows/verify.yml` 负责六个目标的原生库和 macOS 沙盒，`.github/workflows/build-godot.yml` 组装并验收两个版本化 ZIP。已在本地暂存各平台库时，运行 `python3 scripts/package-godot.py` 生成完整项目包，运行 `python3 scripts/package-godot.py --asset-library` 生成插件包。两种归档默认输出到 `artifacts/godot/packages/`。

Asset Library 版使用 `ktory-godot-<version>-assetlib.zip`。它的 `addons/ktory/` 内含源码、六平台库、许可证、可编辑模板和灯室示例。《磷光》的剧本、立绘和音轨限作演示，收在独立的项目 ZIP 中。将 Asset Library 版解压到项目后，启用插件并打开 `addons/ktory/examples/interaction/lantern_room.tscn`。[Godot Asset Library 提交要求](https://docs.godotengine.org/en/stable/community/asset_library/submitting_to_assetlib.html)
