# Phase 2 任务清单

迁移记录截至 2026-12-08。后续交付和版本见 [STATUS](../STATUS.md)。

Phase 2 Rust 核心迁移已收官，**Ktorium**（原 MyGo 编辑器）也已切换至 Rust 核心，并随后完成 `0.2.0` 语法收口与 Reader 体积优化。Godot 开发者独立接入继续在 Step 3 下跟踪。

对应规划：[plan.md](plan.md) | 架构边界：[architecture.md](architecture.md)

## Step 1：Rust 核心重写（已完成）

- [x] 搭建 Rust 工作区（`crates/ktory-core`、`crates/ktory-wasm`、`crates/ktory-conformance`）与 `#![forbid(unsafe_code)]` / flat arena 架构守卫
- [x] 移植词法扫描、解析器、校验器、标签声明合并与静态 Linter，并通过 C#/Rust 差分校验
- [x] 移植运行时调度、选择、控制流、主／副多语言与条件求值，并通过差分校验
- [x] 移植声明性时钟、多轨播放头、呈现控制器与显示寿命控制器
- [x] 移植会话快照导出／恢复与剧本指纹
- [x] 接入 CI `rust-core` 检查（`fmt`、`clippy`、`cargo test`、`differential`、初期 300 KB Brotli 预算；独立 Reader 现已进一步收紧至 `< 128 KiB` Brotli，见 [`docs/reader-wasm-size.md`](../reader-wasm-size.md)）

## Step 2：网页端全面切换至 Rust 核心（已完成 · 5/5）

- [x] 在线静态 Web Reader 切换至 `crates/ktory-wasm`（`050633b`）
- [x] VS Code 扩展（Linter + Webview 预览 + 打包脚本 + CI）切换至 `crates/ktory-wasm` 并删除旧 `src/Ktory.Wasm`（`0a40f62`）
- [x] 迁移期建立 HTTP 契约测试与 C#、Rust、Node 三重发布检查（`6a87e01`）。HTTP Reader 已退役，现行流程见[工作流](../ktory-workflow.md#发布产物与托管入口)
- [x] 抽出共享客户端 `packages/ktory-wasm`，官网首页接入真核心实时编辑与预览（`9b05b61`）
- [x] 将 **Ktorium**（原 MyGo 编辑器）切换至 Rust 核心并跑通其原有测试（编辑器是 Go 程序，在进程内运行同一 `ktory-core` 编译的 WASM／原生宿主，而非 JS 包）

## Step 3：接入 Godot 标准版（进行中）

- [x] 锁定 Godot 4.7.2、godot-rust 0.5.5、4.2 API 与六个平台的冒烟工具链，在 Godot 4.2-stable 验证原生加载
- [x] 导出最小 `Ktory.version()` / `Ktory.lint(source)` 工程，验证桌面、移动端和 Web 的扩展加载，记录各架构的验证环境。[构建与运行矩阵](godot-smoke.md)
- [x] 实现 `KtorySession` 与 `KtoryPlayer`，接通主／副语言、内置及外部时钟和求值请求。[Godot 原生 API](godot-api.md)
- [x] 会话与播放器均可保存及恢复快照。验证旧令牌失效、恢复的展示信号与批次上限诊断
- [x] 接入 `.ktr` 资源导入、Inspector 资源槽和带行列的编辑器 Lint
- [x] 用 `godot/sandbox/` 回归选择首拍、主／副语言、外部时钟门控、过期令牌、求值、快照和无效输入
- [x] 提供可编辑 Minimal UI、《磷光》视听示例和带条件、选择及快照的灯室示例
- [x] 构建六平台扩展与版本化项目／Asset Library ZIP，实测导出并记录各平台环境与限制。[Godot 包接入](../ktory-godot-package.md)
- [ ] 招募并支持至少 5 位外部 Godot 开发者完成独立接入并回收修复反馈

## Step 4：发布网页与 JavaScript 包（已完成）

- [x] 审查并稳定 `packages/ktory-wasm` 的公开 JS／TS API 与错误处理契约
- [x] 补齐 `package.json` 导出字段、构建产物打包脚本（含 `.wasm` 与 `.d.ts`）及最小浏览器／Node 示例
- [x] 增加安装包双端回归、自动化发布流程与版本校验
- [x] 从 `js-v0.1.0` 构建并公开发布 GitHub Release 附件，验证匿名 npm 安装
- [x] 公开发布 [ktory-wasm@0.1.0](https://www.npmjs.com/package/ktory-wasm/v/0.1.0)，核对 registry 与 Release 的 SHA-512，并在 npm 登记 `publish-js.yml` 可信发布配置（后续已迭代发布 `0.1.1` 与 `0.2.0`）

## Step 5：Unity 切换至 Rust 核心并退役 C# 核心（已完成）

- [x] **5.1 空壳全平台冒烟（先试再切）**：搭建 `crates/ktory-ffi` 最小 C ABI（`ktory_version`、`ktory_lint`、`ktory_buffer_free`），在临时 Unity 6（6000.6）工程中优先实测 **iOS 静态库（`__Internal`）** 与 **WebGL**（评估 `.a` 静态链接 vs `.jslib` 调 `ktory_wasm.wasm`）及桌面／Android 导出
  - 已生成全部目标库。macOS Editor、iOS Xcode 链接及双版本 WebGL 浏览器均已通过。Windows Editor 空壳冒烟由另一台设备验证通过。[记录和复验命令](unity-native-smoke.md)
- [x] **5.2 补齐 `ktory-ffi` 运行时与调试投影**：实现 `ktory_player_create/destroy/invoke/tick/debug_state`，复用 `crates/ktory-bridge`，补齐空 tick 零分配快速路径与纯 Rust 单元测试
- [x] **5.3 重构 `src/Ktory.Unity` 内部接线（保持公开 API 兼容）**：`KtoryPlayer`、`KtoryImporter`、`KtoryDebugWindow` 改走 P/Invoke；更新 `scripts/publish-upm.ps1` 改为分发各平台原生插件
- [x] **5.4 `unity/Sandbox` 与全量测试回归**。Unity 2022.3.62f3 与 6000.6.9f1 的 `preview.5` 各通过 EditMode 10/10、PlayMode 24/24，并在两份 macOS 成品验证《磷光》开场和选择、条件、快照。[双版本验收记录](unity-native-smoke.md)
- [x] **5.5 真实工程验收与固定包交付**
  - [x] 另一台设备的真实游戏工程已接入 `preview.4`。按用户确认的验收方式，本机独立游戏完成跨进程存读档与导出运行。
  - [x] 源提交 `8c602f2e1a3f89c4c7362cfaef745be46f209588` 生成固定包提交 `0c1080feb62e7fb7061ca6d322c39ab1a8050c92`（`upm-v0.1.0-preview.5`）。文件清单、265 份文件内容及可执行位与验收包一致。
- [x] **5.6 单核收口**。C# 核心、双核差分工具和本地 ASP.NET 宿主已退役。静态 Reader 和离线 VS Code 预览共用 `src/Ktory.Reader/wwwroot`。

## 0.2.0 语法收口与后续优化（2026-12-08，已完成）

- [x] 落地句中修饰符（`<.wait>`、`<.b>`、`<.i>`、`<.s>`、`<.ruby>`）与块级条件（`#if` / `#elif` / `#else`），移除旧 Markdown/Ruby 糖衣与 `? {guard}`，并提供自动迁移命令（`fe2d0f9`、`09629cd`）
- [x] 同步 Unity（`5fa53f6`）、Godot（`bd6da28`）、Reader／官网（`41ad2eb`、`207d8b6`）、VS Code（`542f448`）与三语文档（`9883cde`），发布 `core 0.2.0`、`js-v0.2.0`、`vscode-v0.4.0` 与 `upm-v0.2.0-preview.1`（`aa67689`）
- [x] 暴露面向编辑器的可恢复解析与项目上下文分析（`77e451c`），供 Ktorium 接入诊断与跨文件上下文
- [x] 拆分精简 Reader 运行时并将独立 Reader WASM 压缩体积锁定在 `128 KiB` Brotli 以内（`4680deb`–`b9269a8`）
