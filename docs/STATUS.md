# Ktory 工程总进度

更新日期：2026-12-10

本文件是仓库的顶层进度入口，用来一眼看清项目当前所处阶段、已完成内容和下一步重点。长期不变的原则见[设计宪章](ktory-design-charter.md)，仓库协作与发布规则见[工作流](ktory-workflow.md)。

## 阶段总览

| 阶段 | 主题 | 状态 | 目录入口 |
| --- | --- | --- | --- |
| **Phase 1** | 文本优先叙事语言 v1、同文件多语言、独立试读与 Unity 通用接入 | **已交付结项**（真实 Unity 项目已接入使用；现行实现规格已同步 0.2.0 语法收口） | [`docs/phase-1/`](phase-1/) |
| **Phase 2** | Rust 核心与多引擎接入 | **Rust 迁移与 0.2.0 语法收口已交付**，Ktorium 桌面编辑器已切换至 Rust 核心（待发公开 Alpha）。Godot 外部开发者接入继续跟踪。 | [执行清单](phase-2/tasks.md) |
| **后续阶段** | 跨文件共享呈现与资源绑定、显式演出信号交接、翻译表导出／导入（D24）、D18、L1/L2 条件组合等 | **已规划，待排期** | [`docs/phase-1/backlog.md`](phase-1/backlog.md) |

## 当前主线快照（Phase 2）

`crates/ktory-core`（现为 `0.3.0`）是唯一剧情执行核心。CI 用 Rust 重放 `tests/conformance/cases` 的 241 份固定行为样例，并验证 FFI、WASM 和实际构建的 Reader。

| 步骤 | 目标 | 当前状态 | 关键证据／阻塞项 |
| --- | --- | --- | --- |
| **Step 1** | Rust 重写核心（零依赖、零 `unsafe`、flat arena、WASM 体积受控） | **已完成** | `crates/ktory-core`、`crates/ktory-wasm`、`crates/ktory-conformance` 已交付；独立 Reader WASM 已进一步压至 `< 128 KiB` Brotli（[体积基线](reader-wasm-size.md)） |
| **Step 2** | 网页端全面切至 Rust WASM，删除旧 `.NET` WASM | **已完成** | 在线试读器、VS Code 扩展（现 `0.4.1`）、官网首页实时演示（已切至 `0.2.0` 核心）与共享 `packages/ktory-wasm` 已完成，旧 `src/Ktory.Wasm` 已删除。**Ktorium**（原 MyGo 编辑器）在进程内运行同一 Rust 核心的 WASM／原生宿主，并已接入 `0.2.0` 项目静态分析，待发首次公开 Alpha |
| **Step 3** | 接入 Godot 标准版（`gdext`，全平台导出） | **进行中** | 完成原生 API、无头回归、可编辑模板、两个示例（已同步 `0.2.0` 句中片段渲染）与六平台本地导出。Actions 矩阵已定义，公开下载包与外部开发者接入待验收。[接入与实测矩阵](ktory-godot-package.md) |
| **Step 4** | 发布网页／JavaScript 包 | **已完成** | [ktory-wasm](https://www.npmjs.com/package/ktory-wasm) 已公开，版本 `0.2.1` 修复区域语言标签与译文回退，并优化 WASM。[GitHub Release](https://github.com/Kutinana/Ktory/releases/tag/js-v0.2.1)。[安装与双端示例](../packages/ktory-wasm/README.md) |
| **Step 5** | Unity 切至 Rust，退役 C# 核心与 ASP.NET Reader | **已完成** | 双版本 Sandbox 及 macOS 成品验收通过（基线 `upm-v0.1.0-preview.5`，P `0c1080f`，与验收 tgz 逐文件一致）。已发布 `upm-v0.2.0-preview.1`（`f3a3235`）接入 `0.2.0` 句中片段与块级条件。`0.2.0-preview.2` 随 Core `0.3.0` 更新区域语言回退。[版本与验收记录](phase-2/unity-native-smoke.md) |

详细计划、架构边界与可勾选任务见：
- [`docs/phase-2/plan.md`](phase-2/plan.md)
- [`docs/phase-2/architecture.md`](phase-2/architecture.md)
- [`docs/phase-2/tasks.md`](phase-2/tasks.md)

## 文档目录结构

```text
docs/
├── STATUS.md                 # 当前工程总进度（本文件）
├── ktory-design-charter.md   # 通用设计宪章（身份、原则、C01–C08、所有权边界）
├── ktory-workflow.md         # 仓库边界、验证矩阵、CI／发布与跨设备交付
├── ktory-unity-package.md    # Unity 包接入指南
├── ktory-unity-debugging.md  # Unity 调试窗口接入指南
├── ktory-godot-package.md    # Godot 包接入、示例与全平台导出实测矩阵
├── reader-wasm-size.md       # Reader 精简 WASM 构建与 128 KiB Brotli 体积基线
├── stage-standard-v1.md      # 官方标准舞台规格 v1（25 个跨端演出标签与图层契约）
├── ktory.stage.v1.tags.json  # Stage Standard v1 配套标签声明清单
├── phase-1/                  # [已结项] Phase 1 规格与决策基线
│   ├── scope.md              # 历史设计决策（D01–D24）与阶段演进记录
│   ├── implementation.md     # 现行语法与运行时技术基准（已同步 0.2.0 语法收口）
│   └── backlog.md            # 单核收口后的待排期工程事项
└── phase-2/                  # [当前主线] Rust 迁移、多平台收口与 0.2.0 语法统一
    ├── plan.md               # 五步路线、冻结规则与验收标准
    ├── architecture.md       # 单核契约、WASM 共享封装与跨引擎 FFI 边界
    ├── tasks.md              # 可直接勾选推进的详细任务清单
    ├── godot-api.md          # Godot 原生 API（KtorySession／KtoryPlayer／导入器）
    ├── godot-smoke.md        # Godot 六平台交叉编译、导出与冒烟验证记录
    ├── unity-native-smoke.md # Unity 原生插件、双版本 Sandbox 与成品验收记录
    ├── inline-modifiers-proposal.md    # 句中修饰符 `<.tag>` 与 `<.wait>` 议案（已随 0.2.0 落地）
    ├── syntax-unification-amendment.md # 语法统一修正案：`<.tag>` 与 `#if`（已随 0.2.0 落地）
    └── website-redesign.md   # 官网重构设计案（全屏视觉小说开场 + 创作者／开发者双轨）
```
