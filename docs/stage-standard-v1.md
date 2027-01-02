# Ktory Stage Standard v1（官方标准舞台规格）

状态：v1 草案，D26 扩展从 Ktory 0.7.0 起提供。

适用范围：Web Reader、Ktorium 舞台模式、Unity Stage 可选组件、Godot Stage 可选插件、Web 导出播放器

前置基线：[设计宪章](ktory-design-charter.md) · [现行实现规格](phase-1/implementation.md)

## 1. 定位与核心契约

### 1.1 与 `ktory-core` 的边界

**Ktory Stage Standard** 是架在 `ktory-core` 之上的官方可选演出协议层，**不进入 `ktory-core` 源码**。

- `ktory-core` 保持零外部依赖与游戏无关，只负责解析标签、合并 `@speaker` 默认修饰符，并按剧情顺序向宿主派发有效标签。
- 接入本标准的宿主（Web Reader、Ktorium、Unity Stage、Godot Stage、Web 导出播放器）对本文定义的 **27 个标准标签** 提供语义一致的默认实现，确保作者在 Ktorium 中编排好的标准视觉小说演出，导入引擎或导出网页后 **1:1 开箱即用、不发生能力倒退**。
- 不使用官方舞台的重度定制项目仍可直接接入裸 `KtoryPlayer`（Core 层），二者互不干扰。

### 1.2 持续（Persistent）与一次性（One-shot）

本标准将所有标签严格划分为两类，以保证读档恢复、编辑器光标跳转和快进重放的确定性：

- **持续标签（22 个）**：描述舞台的当前状态（背景、立绘、CG、滤镜、镜头缩放、遮罩、配乐、环境音、对话框显隐）。宿主必须支持仅凭“到达当前位置为止执行过的持续标签序列”推导出完整目标状态，不依赖历史动画过程。
- **一次性标签（5 个）**：描述当前拍触发的瞬时演出（音效、语音、震屏、闪光、立绘微动作）。只在活动播放新进入该拍时触发一次；读档、光标静态定位或历史回放时不补放过往拍的一次性标签。

### 1.3 参数与校验约定

- **名称匹配**：标签名与命名参数名一律大小写不敏感；位置参数按各标签定义顺序匹配。
- **非法参数降级**：缺少必填参数、参数类型不符或枚举值未知时，该标签**不生效**，宿主应记录可定位的诊断信息（标签名、行号、原因），不得中断剧情推进。
- **自定义标签共存**：不在本标准内的项目自定义标签由宿主自行处理；未实现该标签的预览宿主（如 Ktorium 舞台或 Web 导出）应安全忽略其渲染效果，并可在预览界面以“导演场记条（Cue Overlay）”提示该拍触发了对应自定义指令。

### 1.4 缺失资源与分级合规

- **缺失资源**：找不到图片或音频时不得抛未捕获异常或卡死剧情。预览宿主应绘制明确占位（背景／CG 居中标注资源名、立绘绘制半透明剪影并标注资源名）并在状态栏／调试日志中列出查找路径；发行宿主可按项目策略静默降级或回退默认素材。
- **分级合规**：
  - **基础合规（Core Tier，10 个）**：`bg`、`bgClear`、`portrait`、`portraitClear`、`expression`、`fadeOut`、`fadeIn`、`playBgm`、`stopBgm`、`playSe`。
  - **完整合规（Full v1，27 个）**：实现本文全部 27 个标签。仅实现部分子集的宿主应对未支持的标准标签静默忽略并在调试日志提示。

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

## 3. 标准标签全集（27 个）

### 3.1 背景与画面（6 个）

| 标签与默认参数 | 性质 | 说明 |
| --- | --- | --- |
| `bg(id, seconds, transition=fade, from=left)` | 持续 | 切换背景；`id=none` 等价清空背景。`transition` 支持 `fade`（默认 0.5s）、`black`（默认 1.0s）、`white`（默认 1.0s）、`wipe`（默认 1.0s，方向由 `from` 指定：`left`/`right`/`up`/`down`）。`seconds=0` 立即切换。切换背景时自动停止当前 `bgPan`。 |
| `bgClear(seconds=0.5)` | 持续 | 将背景淡出至底色 `#0E0D0C`，等价 `bg(none, seconds, transition=fade)`，同时停止 `bgPan`，不影响立绘。 |
| `bgPan(direction, seconds=40)` | 持续 | 背景匀速线性移动；`direction` 为图片移动方向：`down`/`up`/`left`/`right`/`none`。`none` 停在当前位置。图片在指定方向无溢出时保持居中静止。仅在换背景或参数变化时重置进度。 |
| `cg(id, seconds=0.6, transition=fade)` | 持续 | 展示事件 CG 插画。`transition` 支持 `fade`/`black`/`white`。进入 CG 时自动隐藏立绘层，不销毁底层背景状态。`id=none` 等价 `cgClear`。 |
| `cgClear(seconds=0.5)` | 持续 | 淡出当前 CG，恢复其下的背景层（若当前拍带有效立绘则随之显示）。 |
| `tint(color, opacity=0.3, seconds=0.5)` | 持续 | 在背景与立绘层之上叠加氛围色调。`color` 支持 `none`（清除滤镜）、预设名（`night` `#162347`、`sunset` `#C85A28`、`sepia` `#704214`、`dim` `#000000`）或 `#RRGGBB`。`opacity` 取值 `0`–`1`。 |

### 3.2 立绘与角色表演（6 个）

| 标签与默认参数 | 性质 | 说明 |
| --- | --- | --- |
| `portrait(id, side=left, x=0, y=0, scale=100, flip=false)` | 持续 | 在指定槽位显示立绘。`id=none` 清掉该槽位；`side` 为 `left`/`center`/`right`；`x`/`y` 为相对画面宽／高的百分比偏移（正值向右／下）；`scale` 为相对 `1.6 H` 的缩放百分比；`flip=true` 水平镜像翻转。出场淡入并上移 `0.02 H`（0.3s），退场淡出（0.25s），同槽换图交叠淡换（0.15s），同图改位置／缩放平滑插值（0.3s）。 |
| `portraitEnter(speaker, id?, side?, animation?)` | 持续 | 在 Main 独立指令拍登记常驻角色。仅 speaker 可按位置传入。 |
| `portraitExit(speaker?, animation?)` | 持续 | 在 Main 独立指令拍移除指定常驻角色，省略 speaker 时全部退场。仅 speaker 可按位置传入。 |
| `portraitClear(side=all, seconds=0.25)` | 持续 | 显式清除立绘；`side` 支持 `all`/`left`/`center`/`right`。适合在独立指令拍 `#` 中主动清场。 |
| `expression(id, speaker?)` | 持续 | 按规范 Speaker ID 改变表情，省略目标取本句发言人。若槽位立绘为 `P`、表情为 `E`，依次查找 `{P}_{E}`（如 `phos_light_smile`）、`{P}/{E}` 和独立素材 ID `{E}`。都找不到时显示基础立绘 `P` 并报告缺失。Web 导出使用后备结果时也报告回退及其来源。 |
| `portraitMotion(motion, speaker?, seconds=0.3)` | 一次性 | 触发立绘瞬时微动作，不改变立绘最终停驻位置。`motion` 支持 4 种枚举：`hop`（轻跳上弹约 `0.04 H` 后回落）、`nod`（轻点头下沉约 `0.03 H` 后回位）、`shiver`（高频左右微颤）、`flinch`（瞬时后缩约 `0.02 H` 并伴轻退）。 |

#### 单句立绘和在场角色

```ktory
@speaker a: zh=甲
  .portrait(ActorA, left)
@speaker b: zh=乙
  .portrait(ActorB, right)

#.portraitEnter(a, animation=fade(from=0.5, to=1))
  .portraitEnter(b, animation=slide(from=bottom))
a: 你听见了吗？
: 两人同时抬头。
b: 是雨声。 .expression(Quiet)
#.portraitExit(a, animation=slide(to=left))
#.portraitExit(animation=instant)
```

1. 以规范 speaker ID 标识角色。按指令所在文件的可见声明查找第一个默认 `.portrait`，取立绘、布局和该角色自己的默认表情作为初始值，不触发声音或其他动作。显式 `id`、`side` 优先。无默认立绘时可直接给出素材 ID，站位默认左侧。缺少可用素材 ID 的指令报诊断，不修改舞台。
2. 同一角色重复登场只留新位置，新角色占用已有位置时替换原角色。按源码顺序处理。退场只影响指定角色，重复退场无副作用。`portraitClear` 按槽位清除，包含常驻角色。
3. 旧的 `.portrait` 和 `@speaker` 默认修饰符仍按句重算。对白和旁白清除上一句临时立绘，保留常驻角色。独立指令拍含 `.portrait` 时重算临时槽位，选择拍保持立绘。临时立绘不能占用常驻槽位。换装或换位后同一发言者的默认立绘不能再次显示在原位。退场后再发言仍可按原有单句规则显示。
4. `activeSpeaker` 为当前对白的规范 Speaker ID，即使该角色在画外。旁白没有发言人。舞台不规定是否高亮、压暗、亮度比例或其他视觉反馈，宿主自行处理。
5. 活动播放时交付进退场动画。紧随独立指令的对白或旁白不得重启动画或使其提前结束。持久舞台状态保存各槽立绘、speaker、目标缩放与透明度和当前发言人。旧快照中没有 speaker 的槽位按单句处理。新会话清空在场状态，语言刷新、读档、静态定位都不重播出入场。

#### 角色目标和表情寿命（D27）

```ktory
@speaker saki: zh=祥子
  .portrait(Saki, left).expression(smile)
@speaker yuki: zh=雪穗
  .portrait(Shadow, right)
#.portraitEnter(saki).portraitEnter(yuki)
saki: 什么？ .expression(startled)
: 她怔住了。
yuki: 请看。 .portraitMotion(nod, yuki)
: 两人一惊。 .expression(startled, saki).expression(startled, speaker=yuki)
saki: 嗯。 .expression(quiet, yuki)
```

- 目标可写为第二个位置参数或 `speaker=`，区分 ID 大小写。省略目标只作用于该句发言人。旁白或独立指令无隐含目标。可同时指定多人，表情按源码顺序对各自角色应用，微动作各触发一次。只有一个临时立绘且无常驻角色时，仍可将其作为该句发言人的立绘。
- 每次发言先将**本人**回到声明的默认表情（无则为基础立绘），再应用本句显式指定。例中末句祥子恢复 smile，雪穗变为 quiet。旁白、选择或其他角色发言不会隐式重置旁听者。角色换位保持表情，离场清除。读档及静态定位还原各人当前表情，不重播微动作。
- 直接写 `.expression(smile, saki)` 可手动改回 smile。`default` 与其他素材名相同，无保留含义。
- 迁移旧稿时将两种标签的 `side=` 改为 `speaker=`。位置参数 left、right、center、current 都是合法角色 ID，不再解释成方位。无法确定目标或找不到对应在场立绘时给出带行号的警告，跳过该效果，不猜测站位或自动登场。其他布局标签仍可使用 side。
- 帧使用 `activeSpeaker` 取代 `speakerSide`。微动作含目标 `speaker`，渲染适配可使用已解析的槽位。旧舞台存档若只有发言槽可从在场记录恢复身份，无法确定时留空。

#### 共享动画预设

`animation` 接受预设名或 [带参数的值](phase-1/implementation.md#211-带参数的值d26)。`animation=fade` 与 `animation=fade()` 对本标准含义相同。内部参数只能具名。下表的方向取 `left`、`right`、`top`、`bottom`，相对终点平移对应视口轴长的 12%。具体范围与参数归属见[预设声明](ktory.stage.v1.animations.json)。

| 预设 | 进入 | 退出 |
|---|---|---|
| `instant` | 立即显示，无参数 | 立即隐藏，无参数 |
| `fade` | 透明度 `from=0, to=1`，范围 0–1 | 默认从 1 到 0 |
| `scale` | 正倍率 `from=0.9, to=1` | 默认从 1 到 0.9 |
| `slide` | `from=bottom` | `to=bottom` |
| `jump` | 同 slide，附加上抛位移，`height=0.04` | 同左，方向参数用 to |

除 instant 外，`seconds` 为有限非负秒数。立绘进入默认 0.3 秒，退出和 UI 默认 0.25 秒。默认 `easing=easeInOut`，还可用 `linear`、`easeIn`、`easeOut`。三种非线性曲线按二次函数计算，jump 另加向上 `4 × t × (1 − t) × height` 屏高，t 为缓动后进度。省略预设时新立绘指令使用 fade。进入的 fade 终值成为目标透明度，scale 终值乘以原始布局缩放，退出结束后对象消失。动画不改变角色是否在场的判断。快速推进、减少动态和读档直接显示终态。

内置预设参数错误（例如 `fade(from=left)`、`slide(to=top)` 用于进入）使本条标签失效并报告源码行。项目可扩展预设名并读取原参数，未注册的预设在支持标准舞台的宿主回退到 fade 并给出提示。原生帧的 `animations` 按目标槽或 `ui` 指定进入方向、预设和参数，`custom` 保留项目值。动画进度不进入舞台快照。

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
| `hideUi(seconds=0.25, animation?)` | 持续 | 淡出隐藏对话框与名称栏，适合配合空指令拍 `#` + `.wait(...)` 展示空镜、转场或 CG。 |
| `showUi(seconds=0.25, animation?)` | 持续 | 淡入恢复对话框。隐藏状态跨对白和旁白保留。进入选择拍时先以默认 0.25 秒恢复界面，再应用该拍的标签。 |

UI 沿用原有秒数写法，也可写 `#.showUi(animation=slide(from=bottom, seconds=0.3))`。两种形式互斥，指定预设后时长只写在预设中。背景和 CG 的旧 transition 语法保留。

## 4. 交互、时序与无障碍规则

1. **转场与推进时序**：
   - `bg` 和 `cg` 的 `black`／`white` 在场景上方、界面下方盖幕，前半段盖住旧画面，在完全覆盖的中点切换图像，再于后半段露出新画面。与背景同拍的立绘变化也在中点生效。
   - 立绘和界面的预设不增加自动等待。需要停留时，作者在独立指令拍显式给出 `.wait`。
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

## 6. 跨端实现对齐矩阵（源码）

| 宿主 | v1 标签 | 呈现入口 |
| --- | --- | --- |
| Ktorium | 25 | 舞台预览，含自定义指令场记条 |
| Web 导出播放器 | 25 | `packages/ktory-web-player` |
| Unity UPM | 25 | 可选样例 **Stage Standard UI** |
| Godot 插件 | 25 | 可选场景 **Stage Standard** |

引擎模板与原生库须取自同一版源码。上表说明源码覆盖范围，旧版安装包和既有 Minimal UI 项目不会自动获得这些能力。各平台的实际导出、字体和编解码支持须分别验收。

## 7. Unity 与 Godot 接入

两端都附带可编辑的 **First Light**。选择拍前的白幕会切到彗星 CG，选择拍照可验证闪光、震屏和音效，随后回到暂停过的同一首 BGM。标准模板的 `playBgm` 默认循环，单次播放请写 `loop=false`。保留旧 Minimal UI 的参数和行为。

### 7.1 Unity（`com.ktory.unity`）

在 Package Manager 的 Samples 中导入 **Stage Standard UI**，打开 `FirstLight.unity`，或将 `StageStandard.prefab` 拖进场景。给 Player 指定剧本，给舞台配置素材根目录。模板用 uGUI、TMP 和独立音源构建界面与音画层。详见 [Unity 包接入](ktory-unity-package.md)。

### 7.2 Godot（`addons/ktory`）

启用插件，打开 `res://addons/ktory/examples/stage_standard/stage_standard.tscn`。在根节点设置 Story 和可选的 Asset Root。镜头只变换绘制场景的 Control，对话、遮罩和闪光由独立节点显示。详见 [Godot 包接入](ktory-godot-package.md)。

### 7.3 播放、时序与保存

- 两个模板显式启用 `ktory-bridge` 的 `stage` 功能。原生桥接按交付顺序处理已执行的标签，参数表与 [Web 播放器](../packages/ktory-web-player/standard_tags.json) 共用。自定义标签仍交给宿主。Core 的通用呈现策略允许宿主为 Main 指令提供额外自动等待与最低等待时间，Core 无需识别舞台标签。
- 每次新拍提供持续目标状态和本次动作。语言刷新和读档不重发动作。样例存档把剧情快照、舞台目标、音乐和环境音位置、背景移动进度一起保存。转场按目标画面还原，不保存补间过程或瞬间效果。
- 两端都可在开播前勾选 **Reduce Motion**。此时舞台转场不延长独立指令拍，仍遵守剧本的显式等待和输入锁定。
- 包内附带 [声明清单](ktory.stage.v1.tags.json)。要启用编辑期参数检查，将其中用到的定义合并到项目的 `ktory.tags.json`。示例剧本使用 `@tagCheck: off` 以便在已有其他声明的项目中独立试用。

## 8. 跨端一致性用例

[运行时参数表](../packages/ktory-web-player/standard_tags.json)维护默认值、范围、资源类型和多语言说明。[声明清单](ktory.stage.v1.tags.json)以项目清单格式提供静态检查所需的名称、类型、必填与位置参数。Reader 直接打包这份清单。[构建产物测试](../tests/Ktory.Reader.Tests/wasm.test.cjs)比对两表的公共字段。`samples/ktory.tags.json` 仍服务于样例目录的项目检查。

- 共享用例位于 [`crates/ktory-conformance/stage/stage-v1.json`](../crates/ktory-conformance/stage/stage-v1.json)。每个用例记录 Core 派发的逐拍有效标签、期望状态字段、一次性动作、警告行号和舞台停留时长。剧本解析与执行由 Core 的脚本一致性用例另行覆盖。
- Go、JS 与两端共用的 Rust 舞台逻辑都逐拍比对这份用例。当前覆盖 27 个舞台标签，包括立绘重算和指定退场时长、黑白转场参数、`hideUi` 跨对白和旁白持续、选择拍自动恢复，以及同曲 BGM 续放。Web 层序和转场时序由浏览器用例验证。
- Ktorium 的同步脚本把 JSON 复制到 Go 的 `internal/stage/testdata/` 并记录校验和。原生桥接可运行 `cargo test --locked -p ktory-bridge --features stage`。引擎侧另有 Unity Play Mode 的 `StageStandardTests` 和 Godot 的 `sandbox/demos.gd`。修改标准语义时先更新共享用例，再改各端实现。
