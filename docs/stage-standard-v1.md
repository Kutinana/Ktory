# Ktory Stage Standard v1（官方标准舞台规格）

状态：v1.0 草案（2026-12-09）  
适用范围：Ktorium 舞台模式、Unity Stage 可选组件、Godot Stage 可选插件、Web 导出播放器  
前置基线：[设计宪章](ktory-design-charter.md) · [现行实现规格](phase-1/implementation.md)

## 1. 定位与核心契约

### 1.1 与 `ktory-core` 的边界

**Ktory Stage Standard** 是架在 `ktory-core` 之上的官方可选演出协议层，**不进入 `ktory-core` 源码**。

- `ktory-core` 保持零外部依赖与游戏无关，只负责解析标签、合并 `@speaker` 默认修饰符，并按剧情顺序向宿主派发有效标签。
- 接入本标准的宿主（Ktorium、Unity Stage、Godot Stage、Web 导出播放器）对本文定义的 **25 个标准标签** 提供语义一致的默认实现，确保作者在 Ktorium 中编排好的标准视觉小说演出，导入引擎或导出网页后 **1:1 开箱即用、不发生能力倒退**。
- 不使用官方舞台的重度定制项目仍可直接接入裸 `KtoryPlayer`（Core 层），二者互不干扰。

### 1.2 持续（Persistent）与一次性（One-shot）

本标准将所有标签严格划分为两类，以保证读档恢复、编辑器光标跳转和快进重放的确定性：

- **持续标签（20 个）**：描述舞台的当前状态（背景、立绘、CG、滤镜、镜头缩放、遮罩、配乐、环境音、对话框显隐）。宿主必须支持仅凭“到达当前位置为止执行过的持续标签序列”推导出完整目标状态，不依赖历史动画过程。
- **一次性标签（5 个）**：描述当前拍触发的瞬时演出（音效、语音、震屏、闪光、立绘微动作）。只在活动播放新进入该拍时触发一次；读档、光标静态定位或历史回放时不补放过往拍的一次性标签。

### 1.3 参数与校验约定

- **名称匹配**：标签名与命名参数名一律大小写不敏感；位置参数按各标签定义顺序匹配。
- **非法参数降级**：缺少必填参数、参数类型不符或枚举值未知时，该标签**不生效**，宿主应记录可定位的诊断信息（标签名、行号、原因），不得中断剧情推进。
- **自定义标签共存**：不在本标准内的项目自定义标签由宿主自行处理；未实现该标签的预览宿主（如 Ktorium 舞台或 Web 导出）应安全忽略其渲染效果，并可在预览界面以“导演场记条（Cue Overlay）”提示该拍触发了对应自定义指令。

### 1.4 缺失资源与分级合规

- **缺失资源**：找不到图片或音频时不得抛未捕获异常或卡死剧情。预览宿主应绘制明确占位（背景／CG 居中标注资源名、立绘绘制半透明剪影并标注资源名）并在状态栏／调试日志中列出查找路径；发行宿主可按项目策略静默降级或回退默认素材。
- **分级合规**：
  - **基础合规（Core Tier，10 个）**：`bg`、`bgClear`、`portrait`、`portraitClear`、`expression`、`fadeOut`、`fadeIn`、`playBgm`、`stopBgm`、`playSe`。
  - **完整合规（Full v1，25 个）**：实现本文全部 25 个标签。仅实现部分子集的宿主应对未支持的标准标签静默忽略并在调试日志提示。

## 2. 图层、坐标与素材查找约定

### 2.1 图层顺序（从底到顶）

1. **背景层**：底色 `#0E0D0C`、`bg` 图片（含 `bgPan`）
2. **立绘层**：左／中／右三槽立绘（含 `portrait`、`expression`、`portraitMotion`）
3. **CG 层**：`cg` 全屏插画（显示 CG 时隐藏立绘层，但保留背景层状态以便 `cgClear` 还原）
4. **氛围滤镜层**：`tint` 色调叠加
5. **非盖 UI 遮罩层**：`fadeOut(coverUi=false)` 的纯色遮罩
6. **界面层**：对话框、说话人名称、副语言、选项按钮（受 `hideUi` / `showUi` 控制）
7. **顶层特效与全屏遮罩层**：`flash`、`fadeOut(coverUi=true)`、结尾黑场

> 镜头效果（`cameraZoom`、`shake`）只作用于 **1–4 层**，绝不缩放或晃动界面层。

### 2.2 比例与相对坐标

- 舞台默认画面比例为 **16:9**（宿主可选提供 16:10、4:3）。所有尺寸均以当前实际画面高度 `H`、宽度 `W` 等比换算，确保不同分辨率下构图一致。
- **背景与 CG**：等比裁切铺满画面（cover）。
- **立绘默认构图**：默认显示高度 `1.6 H`，顶边位于画面顶边往下 `0.04 H`，水平中心分别位于 `22% W`（`left`）、`50% W`（`center`）、`78% W`（`right`）。超出底边部分裁切。

### 2.3 默认素材查找路径与扩展名

以剧本所在目录为基准（多文件项目以项目根目录为基准），按顺序查找。资源名若已含扩展名则直接匹配，允许包含相对子目录（如 `chars/phos_smile`）。

| 资源类别 | 默认搜索文件夹（按优先级） | 自动尝试扩展名 |
| --- | --- | --- |
| 背景（`bg`） | `backgrounds` | `.webp`, `.png`, `.jpg`, `.jpeg` |
| 立绘与表情（`portrait` / `expression`） | `portraits` | `.webp`, `.png`, `.jpg`, `.jpeg` |
| 事件插画（`cg`） | `cg`, `backgrounds` | `.webp`, `.png`, `.jpg`, `.jpeg` |
| 配乐（`playBgm`） | `audio`, `bgm` | `.ogg`, `.mp3`, `.wav` |
| 环境音（`playAmbience`） | `audio`, `ambience`, `bgm` | `.ogg`, `.mp3`, `.wav` |
| 音效（`playSe`） | `audio`, `se` | `.ogg`, `.mp3`, `.wav` |
| 语音（`voice`） | `audio`, `voice` | `.ogg`, `.mp3`, `.wav` |

## 3. 标准标签全集（25 个）

### 3.1 背景与画面（6 个）

| 标签与默认参数 | 性质 | 说明 |
| --- | --- | --- |
| `bg(id, seconds, transition=fade, from=left)` | 持续 | 切换背景；`id=none` 等价清空背景。`transition` 支持 `fade`（默认 0.5s）、`black`（默认 1.0s）、`white`（默认 1.0s）、`wipe`（默认 1.0s，方向由 `from` 指定：`left`/`right`/`up`/`down`）。`seconds=0` 立即切换。切换背景时自动停止当前 `bgPan`。 |
| `bgClear(seconds=0.5)` | 持续 | 将背景淡出至底色 `#0E0D0C`，等价 `bg(none, seconds, transition=fade)`，同时停止 `bgPan`，不影响立绘。 |
| `bgPan(direction, seconds=40)` | 持续 | 背景匀速线性移动；`direction` 为图片移动方向：`down`/`up`/`left`/`right`/`none`。`none` 停在当前位置。图片在指定方向无溢出时保持居中静止。仅在换背景或参数变化时重置进度。 |
| `cg(id, seconds=0.6, transition=fade)` | 持续 | 展示事件 CG 插画。`transition` 支持 `fade`/`black`/`white`。进入 CG 时自动隐藏立绘层，不销毁底层背景状态。`id=none` 等价 `cgClear`。 |
| `cgClear(seconds=0.5)` | 持续 | 淡出当前 CG，恢复其下的背景层（若当前拍带有效立绘则随之显示）。 |
| `tint(color, opacity=0.3, seconds=0.5)` | 持续 | 在背景与立绘层之上叠加氛围色调。`color` 支持 `none`（清除滤镜）、预设名（`night` `#162347`、`sunset` `#C85A28`、`sepia` `#704214`、`dim` `#000000`）或 `#RRGGBB`。`opacity` 取值 `0`–`1`。 |

### 3.2 立绘与角色表演（4 个）

| 标签与默认参数 | 性质 | 说明 |
| --- | --- | --- |
| `portrait(id, side=left, x=0, y=0, scale=100, flip=false)` | 持续 | 在指定槽位显示立绘。`id=none` 清掉该槽位；`side` 为 `left`/`center`/`right`；`x`/`y` 为相对画面宽／高的百分比偏移（正值向右／下）；`scale` 为相对 `1.6 H` 的缩放百分比；`flip=true` 水平镜像翻转。出场淡入并上移 `0.02 H`（0.3s），退场淡出（0.25s），同槽换图交叠淡换（0.15s），同图改位置／缩放平滑插值（0.3s）。正在说话的一侧正常亮度，其余槽位压暗至 80%。 |
| `portraitClear(side=all, seconds=0.25)` | 持续 | 显式清除立绘；`side` 支持 `all`/`left`/`center`/`right`。适合在独立指令拍 `#` 中主动清场。 |
| `expression(id, side=current)` | 持续 | 为指定槽位（默认当前说话人所在槽位）应用表情差分。遵循 Ktory 核心规则“本句定义 → `@speaker` 全局默认 → 不展示”，不继承上句局部表情。若槽位立绘为 `P`、表情为 `E`，依次查找 `{P}_{E}`（如 `phos_light_smile`）、`{P}/{E}` 和独立素材 ID `{E}`。都找不到时显示基础立绘 `P` 并报告缺失。Web 导出使用后备结果时也报告回退及其来源。 |
| `portraitMotion(motion, side=current, seconds=0.3)` | 一次性 | 触发立绘瞬时微动作，不改变立绘最终停驻位置。`motion` 支持 4 种枚举：`hop`（轻跳上弹约 `0.04 H` 后回落）、`nod`（轻点头下沉约 `0.03 H` 后回位）、`shiver`（高频左右微颤）、`flinch`（瞬时后缩约 `0.02 H` 并伴轻退）。 |

**立绘与表情的有效性重算规则（沿用 Ktory 核心契约）**：
- 每条对白或旁白拍，按该拍最终有效标签（含 `@speaker` 默认修饰符）重算全部槽位：该拍未提及的槽位自动退场；独立指令拍 `#` 含 `portrait` 或 `portraitClear` 时重算，否则保持现有立绘；选择拍不改变立绘。

### 3.3 镜头与切幕（5 个）

| 标签与默认参数 | 性质 | 说明 |
| --- | --- | --- |
| `cameraZoom(scale=100, seconds=0.5, x=50, y=50)` | 持续 | 对背景与立绘层执行镜头推拉缩放。`scale` 为缩放百分比（`100` 表示复位，建议范围 `50`–`300`）；`x`/`y` 为缩放中心点占画面宽／高的百分比（默认画面中心 `50, 50`）。 |
| `shake(strength=0.5, seconds=0.4)` | 一次性 | 背景与立绘层随机方向衰减震动。`strength` 取值 `0`–`1`（`1` 对应最大位移 `0.04 H`），结束时平稳归零。 |
| `flash(seconds=0.3, color=white)` | 一次性 | 全屏瞬时闪光（快速亮起后衰减至透明）。`color` 支持 `white`（`#FFFFFF`）、`red`（`#D93838`）、`black`（`#000000`）或 `#RRGGBB`。 |
| `fadeOut(color=black, seconds=0.8, coverUi=false)` | 持续 | 渐入纯色遮罩并保持。`color` 支持 `black`、`white` 或 `#RRGGBB`。`coverUi=false` 时遮罩位于界面层下方，支持在黑屏上继续输出旁白（黑屏独白）；`coverUi=true` 时盖住整个画面（含对话框）用于切幕。 |
| `fadeIn(seconds=0.8)` | 持续 | 将当前 `fadeOut` 遮罩淡出至完全透明，恢复画面。 |

### 3.4 音频与语音（8 个）

| 标签与默认参数 | 性质 | 说明 |
| --- | --- | --- |
| `playBgm(track, volume=0.8, loop=true)` | 持续 | 播放配乐。**注：自本 v1 标准起，`loop` 默认值确定为 `true`**（旧 `spec-stage.md` 为 `false`，同步更新）。重复播放同一曲目时仅平滑应用新音量与循环设置、不重头播放；暂停中的同曲目从原处续放；切换新曲目时旧曲淡出 0.3s，新曲从头播放。 |
| `setBgmVolume(volume, seconds=0)` | 持续 | 将当前配乐音量调整至 `volume`（`0`–`1`），在 `seconds` 秒内平滑过渡。 |
| `pauseBgm()` | 持续 | 暂停当前配乐并保留播放头位置。 |
| `stopBgm(seconds=0)` | 持续 | 停止当前配乐；`seconds > 0` 时线性淡出后停止。 |
| `playAmbience(track, volume=0.6, seconds=0.5)` | 持续 | 在独立于 BGM 的环境音通道循环播放（如雨声、海浪、室内底噪），`seconds` 为淡入／交叉淡化时长。切 BGM 不影响环境音。 |
| `stopAmbience(seconds=0.5)` | 持续 | 淡出并停止当前环境音通道。 |
| `playSe(id, volume=1)` | 一次性 | 在音效通道播放一次性声音，允许多个音效叠加，推进到下一句时不中断。 |
| `voice(id, volume=1)` | 一次性 | 在独立语音通道播放角色配音。推进到下一句对白时自动截断上一句尚未播完的语音（宿主可提供玩家设置项控制是否截断）。 |

### 3.5 界面呈现（2 个）

| 标签与默认参数 | 性质 | 说明 |
| --- | --- | --- |
| `hideUi(seconds=0.25)` | 持续 | 淡出隐藏对话框与名称栏，适合配合空指令拍 `#` + `.wait(...)` 展示空镜、转场或 CG。 |
| `showUi(seconds=0.25)` | 持续 | 淡入恢复对话框。隐藏状态跨对白和旁白保留。进入选择拍时先以默认 0.25 秒恢复界面，再应用该拍的标签。 |

## 4. 交互、时序与无障碍规则

1. **转场与推进时序**：
   - `bg` 和 `cg` 的 `black`／`white` 在场景上方、界面下方盖幕，前半段盖住旧画面，在完全覆盖的中点切换图像，再于后半段露出新画面。与背景同拍的立绘变化也在中点生效。
   - 写在独立指令拍（`#`）上的 `bg`、`cg`、`fadeOut`、`fadeIn` 在活动播放时，等待时长取**转场时长**与该拍 `.wait`／`.next` 的较大值。
   - 写在对白行内的转场与打字机正文**并行**进行。
   - 玩家点击快显／推进时，任何进行中的转场、遮罩、微动作应立即跳至终态，不卡死输入（受 `.skippable(false)` 锁定时除外）。
2. **减少动态效果（Reduced Motion）**：
   - 系统或玩家启用减少动态效果时，`bgPan` 停在起点，`shake`、`flash`、`portraitMotion` 跳过动画，转场与缩放直接切至终态。
3. **跨轨与外部时钟**：
   - `playBgm` 的实际播放头位置继续暴露给外部时钟来源 `music.position`（秒），供歌词轨或节奏门控 `.at(..., clock=...)` 使用。

## 5. 明确不纳入 v1 的范围

以下能力不纳入 Stage Standard v1，交由具体项目的自定义标签、原生引擎脚本或未来 Live Link 处理：
- 粒子与天气系统（雨、雪、樱花、光斑等）
- 骨骼动画与模型控制（Live2D、Spine、3D 角色控制器）
- 对话框换皮与非标准排版模式（气泡框、全屏 NVL、多角色分屏漫画格）
- 复杂多关键帧路径动画与 Timeline 编排

## 6. 跨端实现对齐矩阵（当前基线）

| 能力分组 | Ktorium 舞台 | Unity UPM | Godot 插件 | Web 导出播放器 |
| --- | --- | --- | --- | --- |
| 原有 11 标签（`bg`/`portrait`/`playBgm`/`playSe`/`shake`/`flash` 等） | 已实现（含 `playBgm.loop=true`、`portrait.flip`、`flash.color`） | 部分示例接线（待补全为标准 Stage 组件） | 仅 `portrait` + `playBgm` 最小示例 | 规划中（随 H5 导出播放器一并实现） |
| v1 新增 14 标签（`cg`/`tint`/`expression`/`portraitMotion`/`cameraZoom`/`fadeOut`/`playAmbience`/`voice`/`hideUi` 等） | 已实现 | 规划中 | 规划中 | 规划中 |
| 自定义标签场记条（Cue Overlay） | 已实现 | 宿主自定义处理 | 宿主自定义处理 | 规划中 |

## 7. Unity 与 Godot 引擎集成及导入规划

为了让作者在 Ktorium 中编排好的 25 标签标准演出可以低门槛落入游戏引擎，Unity 与 Godot 均以**官方可选舞台模板（可自由复制改写，不锁死项目架构）**的形式承载 Stage Standard v1，与底层裸 `KtoryPlayer` 解耦。

### 7.1 Unity（`com.ktory.unity`）

- **用户导入流程**：
  1. 在 Unity **Package Manager** 中安装 `com.ktory.unity`（Git URL / OpenUPM / 本地包）。
  2. 选中包后切到 **Samples** 标签页，点击 **Stage Standard UI**（由现有 `Samples~/MinimalUI` 升级或独立提供）旁的 **Import**，将可编辑的 Prefab、示例场景与控制器脚本复制到 `Assets/Samples/Ktory for Unity/...`。
  3. 将 `.ktr` 剧本（由 `ScriptedImporter` 自动识别为资产）与 `backgrounds/`、`portraits/`、`cg/`、`audio/` 等标准目录放进工程，在舞台 Prefab 的 Inspector 中绑定 Story 资产与素材加载入口（默认支持 `Resources` / `Addressables` 适配接口），进入 Play 模式即可 1:1 复现标准演出。
- **实现规划**：
  1. **状态归约层（C# `StageStateReducer`）**：按本文第 1–3 节语义将 `ktory-core` 派发的有效标签归约为不可变/可快照的目标状态（20 个持续标签归约出的状态 + 5 个一次性标签的动作队列）。参数名、类型与位置参数取自 `ktory.stage.v1.tags.json`；默认值、取值范围与归约语义以第 8 节的一致性用例为准。
  2. **表现层（uGUI + TMP Prefab）**：按第 2.1 节 7 层结构搭建 Canvas 层级（确保 `cameraZoom`/`shake` 仅作用于 1–4 层，`fadeOut(coverUi=true)` 与 `flash` 位于顶层），补齐独立 BGM / Ambience / SE / Voice 四路 `AudioSource` 混音器与语音打断逻辑。
  3. **分期交付**：Phase 1 先补齐 Core Tier 10 标签并替换老 `MinimalUI` 脱节参数（`playBgm.loop=true`、`portrait.flip`、`flash.color`）；Phase 2 补齐全部 25 标签与 Reduce Motion / 缺失资源占位。`playBgm` 默认改为循环会改变已发布 Unity 包用户剧本的行为（未写 `loop` 的配乐播完后会从头再放），发布这一版时在更新说明中写明，并提示需要只放一遍的曲目补写 `loop=false`。

### 7.2 Godot（`addons/ktory`）

- **用户导入流程**：
  1. 通过 Godot **AssetLib** 安装，或解压官方发布包将 `addons/ktory/`（含 GDExtension `ktory.gdextension` 与插件脚本）复制到项目的 `addons/` 目录。
  2. 打开 **Project Settings → Plugins**，勾选启用 **Ktory**。
  3. 在 FileSystem 中找到 `res://addons/ktory/examples/stage_standard/`（由现有 `examples/minimal_ui/` 升级或并存），将其中的 `.tscn` 场景与 GDScript 控制器复制到自己项目目录修改（或直接作为子节点实例化），在 `KtoryPlayer` 节点的 Inspector 中绑定导入的 `.ktr` 资源与素材根目录即可运行。
- **实现规划**：
  1. **状态归约与节点树**：在 GDScript 中提供轻量 `KtoryStageController` + 对应 `.tscn` 节点树（`SubViewport`/独立 `Node2D` 承载 1–4 层镜头缩放与震动，`CanvasLayer` 分层承载 UI 与全屏遮罩），使用独立 `AudioStreamPlayer` 节点管理 BGM、环境音、音效与语音通道。
  2. **资源查找与导出兼容**：遵循第 2.3 节默认目录与扩展名优先级（基于 `res://` 路径），同时确保脚本与场景在 Godot Web / 桌面导出模板下无平台假设。
  3. **分期交付**：同 Unity，Phase 1 先补齐 Core Tier 10 标签与参数对齐，Phase 2 补齐全部 25 标签及标准示例场景。

## 8. 跨端一致性用例

- 共享用例位于 [`crates/ktory-conformance/stage/stage-v1.json`](../crates/ktory-conformance/stage/stage-v1.json)。每个用例记录 Core 派发的逐拍有效标签、期望状态字段、一次性动作、警告行号和舞台停留时长。剧本解析与执行由 Core 的脚本一致性用例另行覆盖。
- Go 与 JS 都逐拍比对这份用例。当前覆盖 25 个舞台标签，包括立绘重算和指定退场时长、黑白转场参数、`hideUi` 跨对白和旁白持续、选择拍自动恢复，以及同曲 BGM 续放。Web 层序和转场时序由浏览器用例验证。
- Ktorium 的同步脚本把 JSON 复制到 Go 的 `internal/stage/testdata/` 并记录校验和。Unity 和 Godot 接入标准舞台时使用同一组用例。修改标准语义时先更新共享用例，再改各端实现。
