# Ktory 跨文件项目与调用标准 · 设计规格

状态：v1.0（2026-12-12）；宿主验证见 §7

适用范围：`ktory-core`、`ktory-wasm`、Ktorium（预览与 H5 导出）、Unity UPM、Godot 插件

前置基线：[设计宪章](ktory-design-charter.md) · [现行实现规格](phase-1/implementation.md)

## 1. 目标与核心原则

在不引入复杂模块系统的前提下，为多章节视觉小说提供原生、跨端一致的多文件组织与运行期调用标准：

1. **自动成项目、零强制配置文件**：同一个项目根目录下的 `.ktr` 文件自动组成一个项目，无需额外清单文件即可互调。
2. **全局共享收口于 `_project.ktr`**：跨文件共享的声明统一放在项目根目录的 `_project.ktr`（可选），彻底避免“改一个共享角色不知道要去哪一章找”的维护混乱；各剧本文件仍可自由覆盖。
3. **节名各自文件独立**：每个 `.ktr` 维护自己的节名空间，不强制全局唯一；需要跨文件进入时显式写出相对路径与 `#节名`。
4. **核心原生能力**：跨文件解析、运行期调度、调用栈返回与快照序列化全部落在 `ktory-core`（及 `ktory-wasm`），Ktorium 预览、H5 导出、Unity 与 Godot 共享完全一致的语义。

## 2. 项目结构与 `_project.ktr`

```text
<project-root>/
  _project.ktr          # 可选：项目级全局声明（语言默认值、共享 @speaker、@tagCheck）
  main.ktr              # 入口剧本（或由宿主指定的任意入口 .ktr）
  chapters/
    ch1.ktr
    ch2.ktr
  shared/
    common.ktr
```

### 2.1 `_project.ktr` 规则
- **位置与可选性**：位于项目根目录；不存在时，项目仍可通过显式路径互调，各文件只使用自己的声明。单文件入口沿用既有行为。
- **严格语法白名单**：`_project.ktr` 是纯声明文件，**顶层只接受 `@` 开头的声明行**（连同空行与 `//` 注释），具体包括：
  - 语言设置：`@defaultLang`、`@primaryLang`、`@secondaryLang`
  - 标签检查：`@tagCheck`
  - 项目入口（可选）：`@entry: chapters/prologue.ktr`（或带节名 `@entry: main.ktr#opening`，路径规则同第 3 节；未声明时由宿主回退至根目录 `main.ktr` 或当前打开文件）
  - 作品多语言标题（可选）：`@title: zh-Hans="磷光" | ja="燐光" | en="Phosphorescence"`（与 `@speaker` 语法一致，供 Ktorium、H5 导出封面页与引擎标题画面使用）
  - 共享角色声明：`@speaker`（仅其下方允许缩进附属的 `.tag(...)` 默认修饰符行，如 `.portrait(...)`）
- **禁止其他内容**：除上述 `@` 声明（及 `@speaker` 的缩进修饰符）、空行和 `//` 注释外，任何内容（台词、旁白、命名节 `=== ... ===`、`#` 指令、选择、`->`/`=>`、顶层 `.` 标签等）均为语法错误，由 `ktory-core` 报错并在 Ktorium 编辑器与 VS Code 中实时标红；`_project.ktr` 本身也不能作为 `->`、`=>` 或 `track` 的跳转目标。
- **覆盖优先级（由高到低）**：
  1. 当前剧本文件内的 `@speaker`（按 `id` 或别名匹配）或节／文件级 `@defaultLang` / `@primaryLang` / `@secondaryLang`；
  2. `_project.ktr` 中的对应声明。
  - 本文件覆盖只在本文件内生效。语言声明逐项继承，依次查来源节、当前文件、`_project.ktr`。各处均无 `@defaultLang` 时，未标注正文和选项的语言为 `null`。共享说话人的名字和译文不提供基准语言。

## 3. 跨文件引用语法与路径解析

Ktory 的节名规则仅允许字母、数字、`_`、`-`（不含 `/`、`.`、`#`），且注释为 `//`。跨文件目标沿用 URL 片段风格，使用 **`#`** 分隔文件路径与非根节名：

| 写法 | 含义 |
| --- | --- |
| `-> ending` / `=> shop` | **本文件**的命名节（与现有语法完全一致） |
| `-> chapters/ch2.ktr` 或 `-> chapters/ch2` | 跳转到 `chapters/ch2.ktr` 的**根块** |
| `-> chapters/ch2.ktr#ending` 或 `-> chapters/ch2#ending` | 跳转到 `chapters/ch2.ktr` 的 `=== ending ===` 节 |
| `-> ./ch2` 或 `-> ch2.ktr` | 跳转到**同目录**的 `ch2.ktr` 根块（避免与本文件名为 `ch2` 的节冲突） |
| `=> ../shared/common.ktr#shop` | 跨文件调用；目标内执行 `-> return` 后回到**调用方文件**的下一拍 |
| `-> /chapters/ch2#ending` | 以 `/` 开头表示相对**项目根目录**解析 |
| `#.track(source="songs/op.ktr#lyrics", name="lyric")` | 跨文件启动辅助轨 |

### 3.1 本文件 vs 跨文件判定
- **不含 `/`、`.`、`#`** 的目标一律视为**本文件节名**，绝不隐式猜测外部文件。
- 只要包含 `/`、`.`（如 `./ch2`、`../a`、`ch2.ktr`）或 `#`（如 `ch2#ending`），即按**跨文件目标**解析。

### 3.2 路径规范化与安全边界
- 路径分隔符统一使用 `/`（禁止反斜杠 `\`）。
- 相对路径（不以 `/` 开头）以**当前所在 `.ktr` 文件的目录**为基准解析；以 `/` 开头以**项目根目录**为基准解析。
- 省略扩展名时自动补 `.ktr`；若显式带扩展名，仅允许 `.ktr`（不区分大小写）。
- 路径规范化后若逃逸出项目根目录（如 `../../outside.ktr`）或指向 `_project.ktr`，均在校验阶段报错。
- 大小写敏感性：规范化后的项目内相对路径在核心索引中按区分大小写精确匹配（校验器可在大小写不完全匹配时给出提示，避免 macOS/Windows 下正常、Linux/Web 托管下 404）。

## 4. 运行期作用域与生命周期

| 概念 | 作用域 | 跨文件行为说明 |
| --- | --- | --- |
| **节名（`=== label ===`）** | 文件级 | 仅在本文件内可见；外部通过 `path#label` 引用。 |
| **`@speaker`** | `_project.ktr`（项目默认）+ 文件级覆盖 | 进入某文件时按该文件的有效说话人表解析说话人名称与默认标签。 |
| **`@defaultLang` / `@primaryLang` / `@secondaryLang`** | `_project.ktr`（项目默认）+ 文件／节级覆盖 | 分别指定原文基准、固定主输出和固定副输出。玩家或宿主主动设置的语言偏好跨文件保留。自动模式按各自的来源节解析，入口文件的默认语言不传给其他文件。详见[语言规则](phase-1/implementation.md#25-多语言声明与回退规则)。 |
| **调用栈（`=>` / `-> return`）** | 会话级 | 调用栈帧记录 `(filePath, blockId, stepIndex)`，跨文件 `=>` 返回时精确回到原文件调用点，并恢复原文件的作用域。 |
| **具名 `track` / 具名 `clock`** | 会话级 | 跨文件跳转不断开正在运行的辅助轨与具名时钟，新文件仍可 `stopTrack` / `awaitTrack` 或读取同一时钟。 |
| **舞台持续状态（Stage Standard v1）** | 会话级 | 跨文件跳转默认延续当前背景、立绘、BGM、环境音与遮罩状态，是否清场由目标剧本标签决定。 |
| **快照（`Snapshot`）** | 会话级 | 所有播放头位置、调用栈帧、已访问选项 ID（`visitedItems`）均带上规范化 `filePath`，确保多文件读档与脚本变更检测（`scriptChanged`）准确无误。 |

## 5. `ktory-core` 与宿主集成契约

### 5.1 Core / WASM API
- 在保持现有单文件 `start(script, ...)` 向后兼容的基础上，新增多文件项目入口：
  - `ktory-core`：提供 `ProjectBundle`（`files: Map<NormalizedPath, Source>`，含可选 `_project.ktr`）与 `Sequencer::start_project(&bundle, entry_path, ...)`；编译时解析入口文件及所有静态可达文件（含 `_project.ktr`），在加载阶段一次性完成跨文件目标与节名存在性校验。
  - `ktory-wasm`：暴露对应的 `startProject(files, entryPath, requestedLocale?, entryBlock?, secondaryLocale?, conditionMode?)`。
- 静态分析 / Lint：编辑器侧（Ktorium、VS Code）继续使用同一套路径解析与 `_project.ktr` 继承规则，提供跨文件跳转导航、自动补全（`-> ` / `=> ` 后补全路径与 `#节名`）以及缺失文件／缺失节诊断。

### 5.2 各宿主落地方式
- **Ktorium 预览**：直接将当前项目目录的 `.ktr`（含 `_project.ktr`）传给 `start_project`，舞台与文字模式无缝跨文件试读，不再受限于单文件切换。
- **H5 导出**：从入口 `.ktr` 出发收集所有可达的 `.ktr` 文件与 `_project.ktr`，保留相对路径原样拷入 `story/`，`manifest.json` 记录 `files` 列表，`player-shell.js` 调用 `session.startProject(...)`；移除 `core/src/web_export.rs` 中原有的单文件跨文件拦截，并同步扩展静态素材扫描覆盖所有可达 `.ktr` 与 `_project.ktr` 的 `@speaker` 默认修饰符。
- **Unity / Godot**：资产导入器识别项目根下的 `_project.ktr` 与子目录 `.ktr`，按相同的规范化相对路径打包为 `ProjectBundle` 交给 `KtoryPlayer`。

## 6. 实现顺序与验收标准

1. **Core 语法与路径解析（`ktory-core`）**：实现跨文件目标解析器（`path#section`）、`_project.ktr` 加载与覆盖合并、跨文件静态校验（路径逃逸、缺失文件、缺失节、大小写提示、禁止跳转 `_project.ktr`）。
2. **Core 运行期与快照（`ktory-core`）**：升级执行位置、调用栈、`track`、`visitedItems` 与 `Snapshot` 为 `(filePath, block, step)`；补齐单元测试与 `ktory-conformance` 多文件用例（含跨文件 `=>` 返回、`_project.ktr` 覆盖、跨文件 `track` 与读档恢复）。
3. **WASM 暴露与同步（`ktory-wasm`）**：暴露 `startProject` 并更新 TypeScript 类型声明。
4. **Ktorium 预览与 H5 导出接入**：预览支持跨文件无缝执行；H5 导出支持打包可达多文件 + `_project.ktr` 与全项目素材静态扫描。


## 7. 接入与验证

- Rust 宿主用 `ProjectBundle::compile` 建立可跨文件执行的 `Script`，或直接使用 `Sequencer::from_project` / `Sequencer::start_project`。完整 WASM 暴露 `startProject` 与 `inspectProject`。精简 Reader 继续使用单文件入口，维持发布体积预算。
- Core 用文件路径、节及结构位置保存播放头、调用帧和选项位置。旧单文件接口和快照仍按原契约处理。规范化路径按大小写精确匹配，节名仍用同文件既有的匹配规则。
- 发行版存档迁移遵循 [implementation §5.5.1](phase-1/implementation.md#551-按发行版本迁移存档d25)。以入口链接后的整个剧本指纹选择版本，逐个转换各文件中的调用者、被调用者和播放头位置。相同台词不能跨文件替换，缺失的返回位置会使整次恢复失败。
- VS Code 的多文件诊断、转到定义、补全和 Webview 试读复用完整 WASM。项目根采用当前工作区文件夹；打开文档的缓冲区覆盖同路径的磁盘版本。
- Unity 导入器为项目脚本生成 `KtoryProjectAsset`。可在 `KtoryPlayer.project` 选择项目资产，并通过原有 `entryLabel` 指定入口节。Godot 的 `KtoryScript` 资源携带项目源表，交给现有 `KtoryPlayer.story`。
- 编辑器的 `ProjectBundle::inspect` 利用已链接文件的节和引用，为未链接或不完整的文件恢复可用节。Unity 和 Godot 源码导入器用 `inspect_import` 获取标题、诊断及标签检查开关，省去导航结果。保留项目根、路径边界、打包源表和重导入规则。
- Ktorium 正式构建已支持多文件预览与 H5 导出。[已锁版本](STATUS.md#从哪里查版本)和[同步流程](https://github.com/Kutinana/Ktorium/blob/main/docs/core-upgrade.md)分别记录。用 `sh scripts/build-local-project.sh ../Ktory` 可单独构建本机开发版。
- Core 回归入口为 `cargo test --locked -p ktory-conformance --test multi_file`。完整 WASM 用 `tests/Ktory.Reader.Tests/wasm.test.cjs` 验证。为 Ktorium 开发构建设置 `KTORIUM_PROJECT_TEST_EXPORT` 目录，可执行 `TestProjectCorePreviewAndExport` 并保留 H5 产物。

2026-12-12 的本机验收覆盖了 Ktorium 开发版实际导出的 Chrome 游玩及跨文件存读档、VS Code 的跨文件定义和补全及试读、Unity 6000.6 的项目资产导入和真实播放器调用，以及 Godot 4.2.2 的项目资源导入、重导入和跨文件调用返回。
