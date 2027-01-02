# Ktory 仓库边界、验证与跨设备工作流

更新日期：2026-12-29

共同原则：[设计宪章](ktory-design-charter.md)。本文定义工作约定；标为“待落实”的检查并非当前 CI 已有能力。

## 1. 当前采用单仓库

核心、试读桥接、通用 Unity 接入与门户继续放在同一仓库，保留现有目录。当前这些模块由同一项目维护，API、语言规则、样例与说明仍频繁一起变化；同一变更中完成同步，比增加跨仓库版本协调更有价值。

独立仓库可以提供单独权限、生命周期和发布自治，但目前会增加：

- 核心、试读器、文档分别提变更，难以原子更新一个契约；
- 包版本、兼容范围、预发布依赖与回滚组合的维护；
- 跨仓库测试、构建触发、凭据、变更说明和反馈定位；
- 为了本地联调引入路径覆盖、子模块或手工拷贝，扩大两设备的版本不一致问题。

从 0.6.0 起，Core、引擎包、JS、扩展和 Reader 共享一次正式发版。日常构建按依赖范围选择。门户、Reader 和 Unity 的滚动部署继续跟踪主线。Ktorium、游戏项目及存档等协议各自管理版本。

发布影响范围应分别计算：Core 变化触发核心与相关桥接验证；Reader 由 Core、Runner/Web 和样例影响；UPM 由 Core、Unity 与打包脚本影响；门户由 `website` 及其引用的规范内容影响。公共构建配置和测试自身变化也须触发相关检查。路径过滤只是避免无关构建，不能漏掉契约依赖；当前 workflow 的过滤与门禁仍需按此完善。

未来仅在出现独立维护团队或权限、明显独立的发布周期、稳定的版本化 API，或仓库体积对开发造成实测负担时重新评估拆分。届时门户通常比核心与试读器更适合先独立。具体游戏工程与私有美术资源可以继续在外部仓库，不要求迁入 Ktory。

## 2. 逻辑分割与依赖方向

| 位置 | 职责 | 不应承担 |
| --- | --- | --- |
| `src/Ktory.Managed` | Unity SDK 的公开 C# 类型、兼容解析入口与运行时观察接口 | 第二套剧情执行器 |
| `src/Ktory.Managed/Runtime/PresentationController.cs` | 不依赖引擎的标准呈现策略辅助类；由接入层驱动 | 把文本门禁变成 Sequencer 的内部前置条件 |
| `crates/ktory-core` | Rust Core 的解析、静态诊断、运行时和呈现控制器（零外部依赖、`#![forbid(unsafe_code)]`） | 宿主接口、真实演出的执行与事件判定 |
| `crates/ktory-bridge` | 为 WASM、Godot 和 Unity FFI 提供共享的 Core 载荷 JSON 投影。可选 `stage` 功能为原生模板计算舞台目标状态 | 会话执行、引擎类型与传输接口 |
| `crates/ktory-wasm` | 独立 Reader、VS Code 扩展与官网首页共用的 Rust WASM 桥接，提供会话和静态诊断 | 重复实现运行时、解析或诊断 |
| `crates/ktory-gdext`、`godot/addons/ktory` | Godot 会话、播放器、Variant 信号与编辑器资源导入。可编辑的舞台与音频示例在 `examples/` | 将项目 UI、资源管理与世界状态固化到原生播放器 |
| `packages/ktory-wasm` | 官网首页、静态 Reader、VS Code 及外部网页宿主共用的 JS 客户端封装与类型声明 | 重复实现运行时、解析或诊断 |
| `crates/ktory-conformance` | Rust 行为样例重放和跨端舞台用例 | 产品运行时依赖、修改既有行为基准 |
| `packages/ktory-web-player` | Reader 与 H5 导出共用的舞台归约、渲染、混音及标签校验，附导出壳 | 第二套剧情执行器 |
| `src/Ktory.Reader/wwwroot` | 静态 Reader 与 VS Code Webview 共用的呈现、资源和 WASM 加载入口 | 第二套剧情执行器 |
| `src/Ktory.Unity` | 通用 Unity 导入、编辑器及接入代码的源码位置 | 特定游戏角色、剧情状态或私有资源；手工维护 Core 副本 |
| `unity/Sandbox` | 干净的 Unity 2022.3 测试工程：用暂存包和模板跑通试读器示例剧本，`scripts/unity-sandbox.ps1` 生成场景并跑 Unity 测试 | 游戏业务代码、私有资源；手工修改生成的 Samples 或 Generated 目录 |
| `src/Ktory.VSCode` | VS Code 语言贡献、唯一 TextMate grammar、编辑器文档与 Webview 适配；内置离线 Reader | 第二套解释器、手工修改生成的扩展目录、把高亮当作语义验证 |
| `website` | 门户、教程、三语说明、语法高亮与展示 | 核心语义的第二权威或可冒充真实执行的模拟器 |
| `docs` | 产品契约、规范、工作流与待决工程问题 | 以实现偶然行为改写已经确认的原则 |
| `samples` 与 `tests` | 使用样例、行为断言及回归证据 | 用测试通过自动批准新的语义 |
| `scripts`、`.github/workflows` | 生成、验证和分发产物 | 直接修改生成物作为源码修复 |
| `artifacts`、`website/dist`、`upm`、`deploy-reader` | 构建或分发结果 | 独立维护、反向覆盖主线源码 |

依赖从宿主与工具指向 Core；Core 不反向依赖门户或宿主。Reader 前端可以实现呈现策略，但必须按同一契约验收。目录内现有命名不意味着该层可以越界。

新增目标中，`.ktr` 尽可能统一组织剧情、各 lane 的声明性时间／同步关系及显式交接，演出工具制作具体过程，编辑器配置绑定资源、对象与真实节点，接入组件复用通知、推进及清理流程。项目级 speaker 声明放在 `_project.ktr`。通用资源映射和逻辑依赖记录的承载模块仍待工程决定；本表不预先限定其必须在 Sequencer 内或外。世界状态、真实资源播放与事件判定仍归宿主；Core 按 delta 推进显式声明的内置时钟，或使用宿主推送给声明来源的最近数值，不自行读取物理时钟。具名时钟在会话内全局共享，匿名时钟只属于创建它的播放头当前默认引用；宿主来源名与脚本时钟实例分开。主／副语言分别解析属于语义输出，布局和副语言可见性由 renderer 决定。

门户首页、静态 Reader 和 VS Code 共用 `packages/ktory-wasm/ktory-wasm.js`。npm 和 VS Code 包随附类型声明。首页在编辑后通过 Rust Linter 检查源码并启动新会话，步进和选项都使用当前呈现令牌。高亮沿用共享 TextMate grammar。

### 发布产物与托管入口

| 产品 | 构建入口／Actions 名称 | 生成物与发布位置 | 使用方 |
| --- | --- | --- | --- |
| Rust Core | [verify.yml](../.github/workflows/verify.yml) 的 core 任务 | 含 MIT 许可证和测试的独立源码 ZIP | Rust 宿主 |
| 独立试读器 Reader | web 任务和 [ci.yml](../.github/workflows/ci.yml) | 站点 ZIP 与 `deploy-reader` 分支 | Vercel `ktory` |
| Unity UPM | [build-unity.yml](../.github/workflows/build-unity.yml) | TGZ、`upm` 分支及正式安装标签 | Unity Package Manager |
| Godot | [build-godot.yml](../.github/workflows/build-godot.yml) | 项目 ZIP、Asset Library ZIP | [安装和导出](ktory-godot-package.md) |
| VS Code | web 任务 | 离线 VSIX、Marketplace、Open VSX | VS Code 及兼容编辑器 |
| JavaScript | web 任务 | `ktory-wasm` TGZ 和 npm | 浏览器、Node.js |
| 门户与文档 | `deploy-website.yml` / `Website - Deploy to Vercel` | `verify` 构建并验证 `website/dist/` 后封存为 `website-<提交>-<尝试>` 归档，`deploy` 以 `vercel deploy --prebuilt --prod` 直接发布该静态产物 | Vercel `ktory-home`（独立于 Reader 的 `ktory` 项目） |

门户部署采用先验证后预构建发布（prebuilt）流程，不再使用仅绑定分支的 Deploy Hook：

- **验证与封存（`verify`）**：在 `pull_request`、`push` 到 `main`（覆盖 `website/**`、`src/Ktory.Highlighting/**`、`src/Ktory.VSCode/syntaxes/ktory.tmLanguage.json`、`src/Ktory.Reader/wwwroot/inline-text.mjs`、`packages/ktory-wasm/**`、`scripts/reader-assets.mjs` 与 `.github/workflows/deploy-website.yml`）或 `workflow_dispatch` 时运行，且不依赖任何生产凭据。`verify` 执行依赖安装、部署脚本单元测试（`node --test website/scripts/deploy-website.test.mjs`）以及 `pnpm --dir website build`（含 `astro build`、语法高亮和首页 Demo 检查）。仅当在 `refs/heads/main` 上触发 `push` 或 `workflow_dispatch` 时，才将 `website/dist/` 封存为 `website.tar`，记录 SHA-256 并上传为 `website-$GITHUB_SHA-$GITHUB_RUN_ATTEMPT`；PR 与非 `main` 分支的手动运行只执行验证。
- **受控发布（`deploy`）**：依赖 `verify` 成功，仅在 `refs/heads/main` 上运行，并绑定 GitHub `production` 环境。三个 Vercel 凭据仅注入最终发布步骤；`website/scripts/deploy-website.mjs` 核对归档名与 SHA-256 摘要，并查询 `refs/heads/main` 当前提交——若已有更新提交覆盖则干净跳过发布。校验通过后，脚本从已验证静态文件组装 Vercel Build Output API v3 的 `.vercel/output`，通过子进程环境变量传递 `VERCEL_TOKEN`（不出现在命令行参数或日志中）并运行 `vercel deploy --prebuilt --prod`（附带 `githubCommitSha` 元数据）。`website/vercel.json` 继续关闭 Vercel 对 `main` 推送的原生自动部署。
- **首次上线前配置与切换（维护者操作）**：在 GitHub 仓库创建 `production` 环境，将其部署分支策略限制为仅允许 `main` 分支，并在该环境内配置仅面向 `ktory-home` 项目的 `VERCEL_TOKEN`（使用项目级 Token）、`VERCEL_ORG_ID` 与 `VERCEL_PROJECT_ID`。独立的 Reader 项目 `ktory` 保持不变，不共用此凭据或流程。切换过渡期内保留原有 Vercel Deploy Hook 作为兜底；待首次预构建发布在 `main` 上验证成功后再清理旧 Hook。
- **回滚**：需要立即止损时，在 Vercel `ktory-home` 控制台直接将上一个已验证的线上部署重新提升为 Production（Instant Rollback）；随后在 `main` 上还原问题提交（若同步升级了固定 WASM 运行时，同时还原 `website/scripts/prepare-runtime.mjs`），让 `deploy-website.yml` 重新验证并发布还原后的静态产物。

门户的 `pnpm dev` 和 `pnpm build` 在 `website/` 下运行。本机安装下文的 Reader 构建工具后，`scripts/prepare-runtime.mjs` 可以从当前源码构建，也可用 `KTORY_DEMO_WASM` 指定已构建的 WASM。未安装本地 Rust 工具链的环境（含 CI）从固定的 `deploy-reader` 提交下载 WASM 并校验 SHA-256，只需 Node。升级线上核心时，将该脚本的 `release` 更新为验证通过的 Reader 产物提交，将 `sha256` 更新为其中 `ktory_wasm.wasm` 的摘要，再运行门户构建。Astro 为 JS 和 WASM 生成带内容哈希的同源 URL。CI 对最终发布的 `ktory_wasm.wasm` 执行 Brotli 体积检查，要求小于 128 KiB（131,072 字节）。[Reader WASM 体积基线](reader-wasm-size.md)

[构建与验证](../.github/workflows/verify.yml)按依赖选择任务。Web 任务在同一个工作区编译一份完整 WASM，通过 `KTORY_FULL_WASM` 传给 JS 和扩展，封存前逐字节核对两个包里的模块。静态 Reader 使用单独的精简构建。普通本地打包默认重建全量模块。仅在同一源码的单次构建中设置此变量。

PR 只读。主线推送在所选检查通过后，将经过摘要验证的 Reader 与 Unity 包部署到相应滚动分支。任务按分支串行执行，来源更旧或无关的任务跳过。回滚通过主线还原提交触发新的部署。门户演示若已升级，还需还原[固定提交与摘要](../website/scripts/prepare-runtime.mjs)。

Vercel `ktory-home` 应仅接收门户源码分支的部署，排除 `deploy-reader` 和 `upm`；Reader 项目只接收自己的产物分支。

### 跨引擎边界

进度、各产品版本入口与已验证范围见 [STATUS](STATUS.md)。迁移历史见[任务清单](phase-2/tasks.md)，接口与内存约定见[架构边界](phase-2/architecture.md)。

- **引擎原生优先**。Godot 使用 `gdext`，Unity 通过 `ktory-ffi` 的 C ABI 调用 Rust，复用 `ktory-bridge` 的交付与舞台处理。
- **JSON 载荷优先**：跨边界默认沿用 JSON 载荷（复用 `ktory-core::json`），高频时钟轮询在无输出／无变化时走轻量快速路径；仅在真机性能分析确认瓶颈后再另行优化。
- **安全与内存边界**：`ktory-core` 始终禁止 `unsafe`；所有 `unsafe` 严格限定在薄层 WASM／FFI／引擎绑定 crate 中。内存遵循“谁分配谁释放”（Rust 分配的缓冲区由导出的释放函数回收）；严禁 Rust `panic` 跨过 FFI 边界，统一转为错误码或错误 JSON。
- **全平台打包**：默认按全平台（桌面、移动端含 iOS `staticlib` 与统一 `ktory_` 符号前缀、Web／WASM）设计与验证打包产物。

## 3. “唯一置信源”按问题定义

| 要回答的问题 | 唯一维护位置／权威 |
| --- | --- |
| 为什么做、什么属于产品边界 | `docs/ktory-design-charter.md` 与 scope 的已确认决定 |
| 某个已确认语法或执行行为应当怎样 | `docs/phase-1/implementation.md` |
| 核心实际怎样执行 | `crates/ktory-core` 与 `tests/conformance` 的固定契约。各宿主经 Rust 桥接执行 |
| 文本、译文及推荐工作流的剧情顺序／分支是什么 | 作者的 `.ktr` 文件；新增目标中的显式交接也在此声明，允许宿主调用分立段落 |
| 脚本声明对应哪个资源、对象或实际演出节点 | 作者的绑定配置及宿主演出实现；新增通用配置结构尚待设计，不另存重复剧情流程 |
| 当前背包、场景、动画状态是什么 | 实际游戏宿主；Core 不持有第二份权威副本 |
| 每个产品的源码版本与实际发布版本 | [STATUS 索引](STATUS.md#从哪里查版本)链接到各产品清单与发布标签。其他文档保留带日期的历史结果 |
| 某个版本验证过什么 | 绑定源提交与环境的测试／反馈记录 |
| Unity 实际装了哪个版本 | 包提交或不可变发布标签，以及游戏的 `Packages/manifest.json`、`Packages/packages-lock.json` |

规范描述“应当”，代码描述“实际”，测试提供证据，三者不能相互冒充。若有冲突，先定位对应的现行条款；已有明确规范时按规范修复，未决或要改变已确认契约时显式记录设计变更。禁止只修改断言使测试变绿。

## 4. 每次变更的工作顺序

1. 读取 AGENT.md、宪章及相关 implementation 条款，确定变更属于 Core、呈现、桥接、文档还是发布。
2. 获取当前 Git 状态，保留其他正在进行的修改。一个工作项围绕一个问题；无关门户样式和核心修复分别提交。独立任务需要隔离时使用独立工作树。
3. 对行为问题先给出最小 `.ktr`、操作序列和预期轨迹，再写有区分能力的回归断言。正常场景与关键相邻边界配对；例如正文撇号的修复也要覆盖参数中的单引号与 `//`。
4. 修改唯一源码位置；同一行为影响 Core、桥接、公开 API 或文档时，在同一次变更中同步这些部分。
5. 运行与改动相关的检查，记录命令、源提交和结果。声明“未验证”的部分，不拿已有测试数量推导完备性。
6. 发布候选应来自同一个已验证的源提交；远端 Unity 在固定包版本上反馈。必要的反馈先变成本机回归，再修复并重验。

纯文案或样式改动只需相应构建、链接与展示检查；不为低影响变化编写镜像实现的测试。语义、输入时序和序列化修复必须有可重现用例。

## 5. 本机质量与远端反馈矩阵

“完备性”指 v1 已确认契约的覆盖，不指实现任意叙事或整个游戏。下面是验收清单，不表示各层已全部具备自动检查。

| 层 | 当前设备与 CI 的目标 | 另一设备 Unity 补充 |
| --- | --- | --- |
| 解析 | 合法 AST；缩进、注释、引号、标签参数及语言头组合；拒绝有歧义结构并定位；不丢文本 | 导入器展示相同结果与诊断 |
| 执行 | 文本／指令停止点；选择首拍；调用返回、根节、loop/break、耗尽越过；标签与消费轨迹 | 同一输入操作得到相同剧情序列 |
| 语言 | 正文、名字、选项切换及回退；身份与消耗记录保持；副作用不重发 | 字体、换行、富文本与注音实际呈现 |
| 呈现策略 | 用可控时钟验证 `.next/.wait/.skippable`；自然完成与快显；固定／预估停留与切语言组合 | 每帧更新与 UI 事件接线、实际输入设备 |
| 输入生命周期 | 重复点击、旧选项、旧计时、重启、关闭；呈现 ID 与会话边界 | 生命周期回调、场景切换及真实帧序 |
| 桥接 | Core 与 WASM、原生桥接的操作轨迹一致；序列化形状与错误；浏览器真实启动另列检查 | 具体 Unity API/编译器兼容性 |
| 鲁棒性 | 无输出循环预算、零时长自动批次、大量步骤和错误输入；有界生成用例及确定性随机种子 | 主线程响应、平台异常与资源边界 |
| 分发 | 包结构、源码来源、Core 一致性、程序集与元信息；发布引用同一验证提交 | 固定版本能够导入、编译和运行 |

旧宿主的验证覆盖保存在可移植样例和 Reader 测试中。下表给出主题与对应的现行测试。

| 原测试文件 | 跨端契约及 Rust Reader 验证位置 |
| --- | --- |
| BundledSampleTests、SectionBoundaryTests | `conformance/cases/bundled` 和 `flow` 覆盖样例执行、章节与汇流。Reader 的 `wasm.test.cjs` 另校验打包后的样例原文和标签声明。 |
| PreviewBridgeTests、EdgeCasesTests | `session` 和 `presentation` 覆盖会话隔离与 AUTO 行为。`wasm.test.cjs` 验证失败重载后重新开始以及 AUTO 的 JSON 字段。 |
| MultiTrackBridgeTests、ReaderClockBridgeTests | `tracks`、`clock`、`snapshot` 和 `conditions` 覆盖输出顺序、时钟、恢复和求值。Reader 测试验证随输入提交的时钟样本与过期令牌。 |
| ReaderBridgeContractTests、SecondaryLanguageBridgeTests、RawTextTests | `flow`、`session`、`languages` 和 `text` 覆盖选择首拍、双语回退及纯文本。`wasm.test.cjs` 和 `localization.test.cjs` 校验桥接输出和前端刷新。 |

基础命令：

```sh
(cd scripts/reader-tools && rustup toolchain install && npm ci)
pnpm --dir src/Ktory.VSCode install --frozen-lockfile
node scripts/build-reader.mjs
node --test tests/Ktory.Reader.Tests/*.test.cjs
node --test packages/ktory-web-player/*.test.mjs
python3 -m http.server 8000 --bind 127.0.0.1 --directory artifacts/reader/wwwroot
```

Rust Core 与 WASM 的验证命令：

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p ktory-conformance --release --bin conformance
node scripts/rust-wasm-size.mjs
```

原生发布使用 Cargo `release`（`opt-level = 3`），Unity 的 `unity-native` 继承该优化级别并保留 `panic = "unwind"`。静态 Reader、VS Code、npm 包以及 Unity WebGL 和 Godot Web 使用 `wasm-release`（`opt-level = "z"`）。独立 Reader 和门户使用 `buildReaderWasm` 构建精简运行时，npm 包和 VS Code 使用 `buildFullWasm` 保留存档、项目 Lint、增量 Lint 和源稿热刷新。两种构建均由锁定的 nightly 重建标准库并启用 `immediate-abort`，随后以固定版本的 Binaryen 运行 `wasm-opt -Oz`。Reader 静态包同时压缩 HTML、JS 和 CSS。PR 和发布工作流直接测量静态产物中的 WASM。

构建和测试要求本地进程通信，沙箱权限失败不能记为产品测试失败。门户使用其 `pnpm-lock.yaml` 和 `package.json` 中的构建命令独立验证。

行为比较使用规范化轨迹：操作、状态、节点源码位置、内容、实际语言、标签派发、消费状态与错误。随机生成的 ID 用对应关系比较；不要求不同进程生成相同 GUID。测试中的条件答复只提供确定的测试结果，不被包装成试读器已经具备游戏模拟能力。

每项能力分开记录三列：**契约状态（已确认／未决／阶段外）**、**实现状态（完整／部分／缺口）**、**验证证据（提交、环境、命令、结果）**。Core 的 Ruby 字符串测试不能证明 TMP 能渲染；导入编译成功不能证明输入和时序正确。

当前总进度见 [STATUS](STATUS.md)，Phase 2 规划与任务见 [`phase-2/`](phase-2/)，跨语言行为验证索引见[行为样例说明](../tests/conformance/README.md)，后续待决工程问题见 [backlog](phase-1/backlog.md)。

### 新增目标的代表性验证场景（待落实）

以下场景用于规划后续验收。文件内默认、项目级共享和逐句覆盖已有对应实现。资源绑定和信号场景仍待设计，验收只用已支持的语法。

| 场景 | 预期收益／行为 | 核心与接入可验证部分 | Unity 实机补充 |
| --- | --- | --- | --- |
| 相邻对白改变表情，下一句省略 | 回退适用全局默认；无全局时不展示，不残留上句局部表情 | 默认与覆盖解析、明确的不展示输出 | 界面确实清除旧表情 |
| 修改角色默认对话框或资源映射 | 不逐句修改正文，局部覆盖仍生效 | 共享配置引用与解析 | 对话框与资源实际显示 |
| 新增第二段同类投影仪演出 | 增加内容和绑定，不新增专用事件分支 | 复用同一处理流程；记录新增专用代码与配置量 | 资源／对象绑定能够正确播放 |
| 动画由五秒改成八秒 | 使用完成信号的剧情不重填等待时间 | 依据本次完成通知继续 | 信号确实来自实际结束时点 |
| 恢复点从门把手改成门打开 | 剧本交接意图体现变化，动作细节留在演出工具 | 依赖声明与绑定对应 | 节点在正确动画时点触发 |
| 旧演出迟到或重复报告，或另一段同名演出报告 | 不推进新的剧情位置 | 匹配本次播放、会话与位置，保持单一推进责任 | 场景切换、取消及订阅清理的真实生命周期 |
| 无对白演出段落；独立试读缺少真实信号 | 显式交接有可说明的试读行为，不伪造事件已发生 | 冻结后检查越过／人工确认策略和标示 | 试读通过不作为演出验证 |

新增一种能力可需要一次接入代码；衡量复用收益时区分能力接入、内容配置和逐场景专用代码，不把必要的资源制作或叙事节点标注算成可以消除的工作。取消、失败、点击、自动推进与跳过的组合须先作工程决定，再纳入断言；不让测试替未决协议定案。

本次文档修订的状态记录：

| 能力 | 契约状态 | 实现状态 | 验证证据 |
| --- | --- | --- | --- |
| 共享默认呈现与表情省略规则 | 文件内声明、同名整组覆盖、逐句重算已确认；跨文件与资源绑定待设计 | 文件内 speaker 默认修饰符已实现，沿用有效 `Tags` 载荷；实际资源清除由宿主落实 | 默认修饰符、桥接及已安装 VSIX 回归通过；Unity 实机另验 |
| 编辑器绑定与显式信号依赖 | 目标已确认；引用、匹配、等待承载及输入组合未决 | 通用产品能力待落实；项目自定义处理器不等于标准交付 | 本轮无新能力运行证据；未来须分别绑定源提交 S、包提交 P 与环境 |
| 独立试读交接策略 | 不伪造真实事件已确认；具体交互未决 | 待设计 | 试读器编辑器按样例清单报告未声明的标签。外部事件仍需要独立的交接策略。 |
| 按情况选择剧情／交还玩家操作后继续 | 已确认需求、延期 | 不在当前冻结 API；待设计 | 无本轮验收结果 |

当前 Phase 2 优先完成 Rust 迁移与全平台多引擎收口；上述新能力均在单核收敛后再按“默认呈现 → 绑定与完成信号 → 中途节点”推进，两项后续剧情能力继续延期。每次交付时更新实际实现状态并记录具体提交、命令和结果，不能把本表目标写成已交付能力。

### VS Code 扩展开发与验证

扩展构建需要 Rust 工具链、Node.js 20+ 和 pnpm 10。先在仓库根目录运行 `rustup toolchain install` 并按上文安装 Reader 构建工具，再在 `src/Ktory.VSCode` 执行：

```sh
pnpm install --frozen-lockfile
pnpm build
pnpm test
pnpm test:integration
pnpm package
pnpm test:vsix
```

路径由 `src/Ktory.VSCode/scripts/paths.cjs` 集中定义：

| 路径 | 用途与清理规则 |
| --- | --- |
| `artifacts/vscode/packages/` | 对外安装／上传的 VSIX，按 manifest 版本命名；同版本成功打包后替换，不同版本保留至主动清理 |
| `artifacts/vscode/extension/` | 可直接加载的完整扩展，包含生成的 `reader/`；构建成功后整体替换，F5 和源码集成测试使用这里 |
| `artifacts/vscode/.build/` | 临时扩展组装目录；构建结束或失败时清理 |
| `artifacts/vscode/tests/run-*/` | 隔离的测试配置、安装目录与日志；测试成功后删除，失败时保留并打印路径 |

`pnpm clean` 删除整个 `artifacts/vscode/`（包括各版本 VSIX 和失败测试日志），之后运行 `pnpm package` 可从源码重新生成。清理前关闭使用该生成目录的调试／测试实例；不要与构建或打包并发执行。源码、依赖目录 和独立 Web Reader 的 `artifacts/reader` 不在此清理范围。旧的 `artifacts/vscode-reader`、`artifacts/vscode/reader`、根层旧 VSIX 和 `src/Ktory.VSCode/reader` 不再使用。

`test:integration` 使用独立 VS Code 配置和扩展目录；`test:vsix` 将生成的 VSIX 安装到另一隔离配置，再对安装后的文件运行同一套测试。macOS 自动检测标准应用路径；其他环境可设置 `VSCODE_EXECUTABLE_PATH`，CLI 独立时另设 `VSCODE_CLI_PATH`。Linux CI 需要 `xvfb-run` 等显示环境。

扩展和独立 Reader 共用 Rust WASM 构建工具与高亮资源流程。扩展打包全量 WASM 与 TypeScript 声明。所有扩展生成物统一放在 `artifacts/vscode/`，源码目录不再生成 `reader/`。`extension.js` 管理文档与面板生命周期，`webview.js` 负责共享 Reader 的编辑器消息及本地资源适配；剧情执行仍归 Core，时序与输入归 Reader。`reader/build-info.json` 记录源提交、dirty 标记和构建时间；dirty 构建不能作为该提交的干净发布证据。

VS Code 为每份打开的剧本维护独立诊断会话。全量检查记录对白及其附属行的源码范围，连续修改同一行时尝试复查该组对白。会话核对标签、翻译诊断和结构条件，结构变化、无法局部验证的编辑或项目标签声明更新会重新做全量检查。关闭文档会释放会话。编辑器防抖和诊断发布时间应与后端耗时分开测试。

预览读取显式 Reload 时的缓冲区。一个对白拍的措辞或既有译文变更通过整份剧本的结构检查后，预览保留当前分支、时钟、语言和输入令牌。选择、标签、跳转等结构变化走新会话。验证发布包时，在已消耗一次性选项的分支中分别测试这两种重载。

`package` 自动先构建完整扩展，再生成 `artifacts/vscode/packages/ktory-vscode-<version>.vsix`，不发布到 Marketplace。当前发布者为 `ktory`，扩展标识为 `ktory.ktory`；自 `0.2.0` 起取消 `preRelease: true`，直接打包为正式版 VSIX。版本和 Actions 下载包的对应关系见前文“发布产物与托管入口”。

扩展以 [AGPL-3.0-only](../src/Ktory.VSCode/LICENSE.txt) 开源；用户原创剧本不受 AGPL 约束，修改版分发须开源并改名（[扩展说明](../src/Ktory.VSCode/README.zh-CN.md#许可证)）。Core、JS 包、Unity 包与 Godot 插件以仓库根目录的 [MIT 许可证](../LICENSE)开放，游戏发行运行时使用它们。贡献须同意 [CONTRIBUTING.md](../CONTRIBUTING.md) 中的贡献协议。第三方组件保留各自许可证，许可证随高亮引擎放在 `reader/highlighting/`。`package.json` 声明 `AGPL-3.0-only`，打包必须包含 `LICENSE.txt`。

### 统一发版

1. 从 `docs/releases/<版本>.md` 准备更新说明，顶行写 `# Ktory 0.6.0` 这样的标题。保留单独的 `## VS Code` 小节，工具会将它同步到扩展更新记录。
2. 在根目录执行版本准备与校验，一起提交生成的差异。三段数字以 `crates/ktory-core/Cargo.toml` 的显式版本为准。Unity 追加固定的 `-preview.1`。保留 Core 和 gdext 清单中的显式字段，供独立打包、Ktorium 与 Godot 读取。

   ```sh
   python3 scripts/release/version.py prepare 0.6.0
   python3 scripts/release/version.py check --tag v0.6.0
   python3 -m unittest discover -s scripts/release
   ```

3. 在版本尚未打标签时，变更版本说明、发版脚本或入口工作流会在主线触发全量演练。版本已有标签时，后续 CI 改动仍执行全部构建和滚动部署，跳过同版本的自动封存。也可在 Actions 的 **Ktory Release** 中选择目标提交所在分支并手动演练。手动入口始终校验版本占用，不申请上传令牌。演练下载包名为 `ktory-candidate-<源码 SHA>`，含七个分发包、`release.json`、`notes.md` 和 `SHA256SUMS`。检查摘要、发布说明、源码与 Unity 包提交的对应关系，核对外部平台占用状态。
4. 首次切换前，维护者在三个市场登记下表中的 GitHub Actions 身份。确认通过审核的提交已在 `main` 上，再由维护者本人推送单个匹配的源码标签 `vX.Y.Z`。标签是公开发布指令。旧版组件标签只供历史引用。不要使用批量标签推送。
5. [release.yml](../.github/workflows/release.yml) 在正式标签上验证所有包并封存同一次运行的产物。各分发任务下载这份封存包，先验摘要，再核对公开版本。三个市场全部通过后固定 Unity 安装标签，最后创建一条 GitHub Release。旧版标签及已固定的项目依赖不移动。

正式发版优先使用同一源码提交在本仓库 `main` 上成功完成的 CI 或手动演练中的 Apple 原生库。[查找脚本](../scripts/release/apple.py) 要求 Unity 与 Godot 产物来自同一次运行，未过期且都带有 SHA-256。按产物 ID 下载并校验摘要，随后在本次运行中重新组包和验收。无法查到匹配产物时，两个引擎共用一台 Mac 构建 macOS 双架构库和 iOS 库，并执行 Godot 原生沙盒。下载时发现摘要不符会中止，重跑 Apple 任务会从源码构建。

| 可信发布目标 | 配置入口 | GitHub 身份 |
| --- | --- | --- |
| npm 的 `ktory-wasm` | [包设置中的 Trusted Publisher](https://docs.npmjs.com/trusted-publishers/) | Owner `Kutinana`，Repository `Ktory`，Workflow filename `release.yml` |
| Marketplace 的 `ktory.ktory` | [发布者的 Trusted Publishing](https://code.visualstudio.com/api/working-with-extensions/publishing-extension) | 同上，发布者为 `ktory` |
| Open VSX 的 `ktory.ktory` | [扩展的 Trusted Publishing](https://github.com/eclipse-openvsx/openvsx/wiki/Trusted-Publishing) | 同上，每个扩展登记一个可信发布方 |

工作流没有设置 GitHub Environment，对应字段留空。旧登记使用 `publish-js.yml` 和 `publish-vscode.yml`。迁移后移除旧信任，保护主线、工作流及版本标签。无须配置长期令牌。若平台要求一次性激活，按其管理页面提示完成并在正式发版前核对状态。

### 失败恢复

若主线推送或正式发版首次运行时，只有 Apple 任务未获分配运行器且 GitHub 明确记录了调度失败，[恢复工作流](../.github/workflows/retry-apple.yml) 核实引用仍指向原提交后，自动重跑该任务和后续依赖一次，从 `macos-15-intel` 切换到 `macos-26`。手动取消、已开始执行的编译或测试失败、其他任务同时失败均不触发自动恢复。两个运行器池都不可用时保留失败状态，避免发布缺少平台库的包。

在同一个 Actions 运行中选择 **Re-run failed jobs**，沿用已封存的文件。各市场已存在且内容一致时跳过，内容不同或无法核对时停止。核验成功的渠道可能已对外可见。遇到同版本冲突应检查来源和远端文件，必要时准备新补丁版本。候选包过期后需要重新验证，不能假设重新构建的字节完全相同。GitHub 已有 Release 缺少附件或摘要不符时需人工检查，工作流不会覆盖它。

### 当前优先落实的工程项

- **保持契约与测试一致**：默认入口、命名节归属、悬空修饰符、未知容器警告、失败重载、缺译、条件与输入生命周期按现行规格持续回归，覆盖索引见[行为样例说明](../tests/conformance/README.md)。完整 Handler 扩展仍未实现，不把基础 choice 降级描述为已有通用插件系统。
- **补核心组合回归**：普通文本与参数词法、多语言与选项、调用与循环、语言刷新与计时、会话重启与过期输入；发现问题先缩减用例。
- **发布前测试**：Reader 验证 Rust 工作区、固定样例和静态产物。扩展构建验证 WASM 桥接与离线 VSIX。Unity 双版本验收见 [验收记录](phase-2/unity-native-smoke.md)。
- **补桥接、包与浏览器验收**：构建成功不足以证明 WASM 启动、页面操作或 Unity 包导入成功。没有相应环境时明确留待该环境验证。

WASM Reader 的请求与状态现携带 `sessionId` 和 `presentationId`；异步输入须使用来源会话的标识，不能仅按相同拍号匹配。桥接保留最近 50 条 `Warning`／`InputIgnored` 诊断；Reader 仅将 `Warning` 显示在剧本警告区，过期输入留在后台。独立 Reader 显式启用 `TreatUnknownAsTrue`，游戏默认通过 `AskHost` 向宿主请求未知条件的值。核心和接入 API 的详细规则见 implementation §5.2.2–5.2.3。

Rust 宿主可调用 `Sequencer::set_trace_enabled(false)` 跳过普通执行轨迹的构造。警告、错误、过期输入诊断、拍、标签派发和时钟请求仍按原顺序交付。Core 默认启用完整轨迹。WASM Reader 和 Godot 高层 Player 根据已有的对外诊断范围关闭普通执行轨迹。

## 6. 两设备之间交付版本，不手工同步散落源码

当前设备维护主线 Core 与可自动验证的接入；另一设备保留已有游戏工程与资源。另一设备的本地 Ktory 修改先保存为独立分支、补丁或可比较提交，判断是否需要回收进主线，再切换依赖。不能直接覆盖、删除现有本地接入。

推荐交付链：

```text
源提交 S → 本机／CI 验证 → 生成 UPM 包提交 P → Unity 固定使用 P → 反馈记录 S、P
```

CI 使用 `scripts/publish-upm.ps1 -StageTo` 暂存原生插件、托管接口和 Unity 工具。`scripts/release/branches.py` 从封存的 TGZ 生成包提交，并在提交信息中写入源码提交。`upm` 是产物分支，修复必须回到主线源码；脚本在本地工作区运行会复制工作区文件，因此有未提交改动时不能仅用 HEAD 声称包内容来源。发布须使用干净、固定提交的 checkout，或明确标记其为含补丁的本地试验包。

Unity 包名是 `com.ktory.unity`。当前便捷安装入口为：

```json
{
  "dependencies": {
    "com.ktory.unity": "https://github.com/Kutinana/Ktory.git#upm"
  }
}
```

上面是浮动分支入口，不是某个版本的验证凭据。跨设备复验应将 `#upm` 替换为**实际生成的包提交 P**或指向它的不可变发布标签，并将游戏的 manifest 和 lock 文件纳入版本管理。不要把源提交 S 填进去：当前主线根目录不是生成后的 UPM 包。双版本成品验收基线 `#upm-v0.1.0-preview.5` 固定到包提交 `0c1080f`；区域语言回退修复对应预览标签 `#upm-v0.2.0-preview.2`。CI 只给通过验证的包提交添加安装标签。安装标签不可移动，滚动分支可继续更新。

Unity 官方支持 Git 依赖使用分支、标签或提交，并以 lock 文件记录解析提交，见[Git dependencies](https://docs.unity3d.com/2022.1/Documentation/Manual/upm-git.html)。更新包时显式核对 lock 中的实际提交，不依赖“已拉最新分支”的口头描述。断网时可交付从同一 S 生成的完整包目录／归档，保留来源记录；它仍然是生成物，不能成为第二套 Core 源码。

UPM 工作流按六个平台构建八个 Rust 插件文件，收集对应的 PluginImporter 设置后组包。包中保留 Ktory.Core 和 Ktory.Unity 的程序集名称。托管类型来自 src/Ktory.Managed，剧情执行由 ktory-ffi 承担。新增通用组件须检查打包产物，不能仅把 `.cs` 放进目录就认为已分发。需要长期可复验版本时，应保留对应不可变引用或归档，不能仅依赖浮动分支。调试适配和验收见 [Unity Debugging](ktory-unity-debugging.md)。

### 远端反馈的最小内容

```text
源提交 S / 包提交 P（或本地补丁标识）：
Unity 版本、目标平台、Editor/Player、脚本后端（相关时）：
最小 .ktr 与依赖的少量宿主代码：
入口、请求语言、确定的外部条件：
操作与时间顺序：Start → 打印完成 → 0.5 秒 → 点击 → …
预期：逐拍内容、选择、副作用或错误
实际：逐拍输出、日志、错误栈（必要时画面）
是否可在 Core / Reader 复现：
```

能脱离 UI 复现的错误转为本机失败用例；只有渲染、资源、事件接线或平台相关的问题保留在 Unity 层。通用修复回到本仓库，游戏专用行为保留在游戏工程。反馈完成后记录同一 S/P 上通过的场景，不泛化为“所有 Unity 场景都已验证”。

## 7. 文档同步与发布说明

维护说明、接入细节和验收流程集中放在 `docs/`。根目录保留项目 README 与协作入口；产品目录仅保留分发所需的用户 README、CHANGELOG；`website/src/content/docs/` 保留网站实际使用的三语教程。产品 README 以安装和使用为主，开发与发布流程链接到本文，避免多处维护。Unity 调试指南从 `docs/ktory-unity-debugging.md` 生成到 UPM 包，不在源码产品目录另存一份。

定位与边界只在[宪章](ktory-design-charter.md)维护完整定义；具体语义只在 implementation 维护。AGENT.md、README 与门户通过摘要和链接引用它们，被替代的议案和历史决策直接删除，未决工程问题集中维护。

对外示例只能使用真实公开 API；完整例子应能编译运行，片段应明确上下文。选择提交后不额外 Step；呈现控制器的两种推进模式不能混接。门户的三个语言版本在同一次语义变更中更新。

发布说明至少记录源提交、包提交、涉及模块、行为或 API 变化、已运行检查及待验证环境。独立发布门户不等于升级核心；发布 Reader 不等于完成 Unity 验收；文档中的设计承诺不等于已实现能力。

### 本地 patch 打包与高亮来源

运行 `pnpm --dir src/Ktory.VSCode package:patch` 生成带本地补丁号的测试 VSIX，不回写清单。`pnpm package` 保留仓库统一版本。

语法高亮唯一规则源为 `src/Ktory.VSCode/syntaxes/ktory.tmLanguage.json`。文档站通过 Shiki 引用，网站首页和 Reader 通过同版本 TextMate/Oniguruma 加共享 HTML 渲染器引用。Reader 发布前安装扩展目录内的锁定依赖。`scripts/reader-assets.mjs` 为静态站点和离线 VSIX 复制高亮资源。独立 Reader 首次展开编辑器时加载高亮引擎，VS Code Webview 在初始化时加载本地副本，为工具栏提供源码语言选项。

网站和 Reader 的明暗配色统一由 `src/Ktory.Highlighting/theme.mjs` 定义：文件设置淡蓝、speaker 声明紫色、说话人青绿、语言标记琥珀、执行锚点蓝色、修饰符金色、字符串暖棕。VS Code 使用对应标准 scope，具体颜色尊重用户主题。匿名 `#` 与命名锚点同类；引号内文件名不识别为修饰符。
