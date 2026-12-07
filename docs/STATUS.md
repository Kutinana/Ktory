# Ktory 工程总进度

更新日期：2026-12-07

本文件是仓库的顶层进度入口，用来一眼看清项目当前所处阶段、已完成内容和下一步重点。长期不变的原则见[设计宪章](ktory-design-charter.md)，仓库协作与发布规则见[工作流](ktory-workflow.md)。

## 阶段总览

| 阶段 | 主题 | 状态 | 目录入口 |
| --- | --- | --- | --- |
| **Phase 1** | 文本优先叙事语言 v1、同文件多语言、独立试读与 Unity 通用接入 | **已交付结项**（真实 Unity 项目已接入使用；语法与运行契约现为 v1 冻结基线） | [`docs/phase-1/`](phase-1/) |
| **Phase 2** | **Rust 核心重写与全平台多引擎收口**（当前唯一主线） | **进行中**（第 1 步完成，第 2 步仓库内完成，第 3 步已实现 Godot 示例与全平台打包，第 4 步已发布 npm 首版） | [`docs/phase-2/`](phase-2/) |
| **后续阶段** | 跨文件共享呈现与资源绑定、显式演出信号交接、翻译表导出／导入（D24）、D18 等 | **已规划、待单核收口后启动** | [`docs/phase-1/backlog.md`](phase-1/backlog.md) |

## 当前主线快照（Phase 2）

Phase 2 期间实行**语法冻结**：C# 核心只修错、不加新语法，两端由 `tests/conformance`（216 个跨语言行为样例）与 `crates/ktory-conformance` 差分测试强制保持逐项一致。

| 步骤 | 目标 | 当前状态 | 关键证据／阻塞项 |
| --- | --- | --- | --- |
| **Step 1** | Rust 重写核心（零依赖、零 `unsafe`、flat arena、WASM < 300 KB Brotli） | **已完成** | `crates/ktory-core`、`crates/ktory-wasm`、`crates/ktory-conformance` 全部落盘并接入 CI 差分检查 |
| **Step 2** | 网页端全面切至 Rust WASM，删除旧 `.NET` WASM | **仓库内已完成（4/5）** | 在线试读器、VS Code 扩展、官网首页实时演示与共享 `packages/ktory-wasm` 已完成，旧 `src/Ktory.Wasm` 已删除；仅剩外部 **MyGo 编辑器** 待切 |
| **Step 3** | 接入 Godot 标准版（`gdext`，全平台导出） | **进行中** | 完成原生 API、无头回归、可编辑模板、两个示例与六平台本地导出。Actions 矩阵已定义，外部开发者接入待验收。[接入与实测矩阵](ktory-godot-package.md) |
| **Step 4** | 发布网页／JavaScript 包 | **已完成** | [ktory-wasm@0.1.0](https://www.npmjs.com/package/ktory-wasm/v/0.1.0) 已公开，npm 与 [GitHub Release](https://github.com/Kutinana/Ktory/releases/tag/js-v0.1.0) 附件的 SHA-512 一致。[安装与双端示例](../packages/ktory-wasm/README.md) |
| **Step 5** | Unity 全平台验证并切至 Rust 核心，退役 C# 核心 | **5.1–5.4 完成，5.5 功能验收通过** | 真实工程已接入 preview.4。修复开场计时后的 preview.5 通过 Unity 2022.3 与 Unity 6 的完整 Sandbox 测试和 macOS 成品存读档。固定包提交 P 与 C# 核心退役待完成。[验收记录](phase-2/unity-native-smoke.md) |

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
├── phase-1/                  # [已结项] Phase 1 规格与决策基线
│   ├── scope.md              # 历史设计决策（D01–D24）与阶段演进记录
│   ├── implementation.md     # 现行 v1 冻结语法与运行时技术基准
│   └── backlog.md            # 延后至 Rust 单核收口后的工程待决事项
└── phase-2/                  # [当前主线] Rust 迁移与多平台收口
    ├── plan.md               # 五步路线、冻结规则与验收标准
    ├── architecture.md       # 双核一致性、WASM 共享封装与跨引擎 FFI 边界
    ├── tasks.md              # 可直接勾选推进的详细任务清单
    ├── godot-api.md          # Godot 原生 API（KtorySession／KtoryPlayer／导入器）
    ├── godot-smoke.md        # Godot 六平台交叉编译、导出与冒烟验证记录
    └── website-redesign.md   # 官网重构设计案（全屏视觉小说开场 + 创作者／开发者双轨）
```
