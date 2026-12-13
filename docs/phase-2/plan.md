# Phase 2 规划：Rust 核心迁移与全平台多引擎收口

更新日期：2026-12-08

前置基线：[现行实现规格](../phase-1/implementation.md) | 架构边界：[architecture.md](architecture.md) | 执行清单：[tasks.md](tasks.md)

## 1. 阶段目标与纪律

Phase 2 的 Rust 迁移已收官。各宿主（含外部 **Ktorium** 桌面编辑器）均执行 Rust 核心，Godot 外部接入仍按任务清单跟踪。以下保留原计划与验收标准。迁移后的能力和版本见 [STATUS](../STATUS.md)。

### 两条硬纪律

1. **语法与语义冻结（迁移期）**：Phase 2 迁移期间不新增语言特性，不启动跨文件共享呈现、显式演出信号交接或翻译表导出／导入（D24）；迁移期 C# 核心仅修错，两端曾通过 `tests/conformance` 与 `crates/ktory-conformance` 差分测试保持逐项一致。单核收口后，已于 `2026-12-08` 落地 v1.0 前的 `0.2.0` 语法收口（句中修饰符 `<.tag>` 与 `#if` 块级条件），当时的契约样例为 241 份。
2. **核心纯净边界**：`crates/ktory-core` 始终保持零外部依赖、`#![forbid(unsafe_code)]` 与 flat arena 编号引用；所有跨语言 `unsafe` 严格隔离在薄边界层中。

## 2. 五步执行路线与验收标准

### Step 1：用 Rust 重写核心（已完成）

- **实施顺序**：语法检查与静态诊断 → 推进、选项与主／副多语言 → 时钟、多轨与呈现控制器 → 会话快照与剧本指纹。
- **验收标准**：
  - `tests/conformance` 全部行为样例 100% 通过。
  - C# 与 Rust 差分测试（`differential`）逐项一致，零差异。
  - `crates/ktory-core` 零依赖、零 `unsafe`、无共享引用包装器。
  - `ktory_wasm.wasm` 压缩后（Brotli）初期控制在 300 KB 以内；现已进一步拆分精简 Reader 运行时并锁定在 **128 KiB** 以内（见 [`docs/reader-wasm-size.md`](../reader-wasm-size.md)）。

### Step 2：网页端全部切换至 Rust 核心（已完成）

- **范围**：静态在线试读器、VS Code 扩展、官网首页真核心实时演示、**Ktorium**（原 MyGo 编辑器）；统一收口共享 JS 客户端封装（`packages/ktory-wasm`），彻底删除旧 `.NET` WASM 宿主（`src/Ktory.Wasm`）。
- **验收标准**：
  - 试读器、VS Code 扩展、官网构建与 Ktorium 原有测试全部通过。
  - VS Code 扩展体积从约 12 MB（解压后）明显下降，旧 `src/Ktory.Wasm` 从仓库移除。
  - 官网首页支持实时编辑 `.ktr` 并由真核心运行预览。
  - 静态试读器发布流程接入 Rust 工作区与 Node Reader 发布门禁（C# 核心已于 Step 5 退役）。

### Step 3：接入 Godot 标准版（进行中）

- **为什么排在这里**：Godot 标准版不带 C# 运行时，是迁 Rust 最直接的产品收益与第一个新引擎。
- **技术路线**：采用 `godot-rust`（`gdext`）原生直连 `crates/ktory-core`，默认按全平台导出设计。
- 已从独立 ZIP 导出六个平台。与 Unity 共用的《磷光》素材在 Godot 模板中通过视听回归，灯室示例覆盖选择、条件与快照。[Godot 包接入](../ktory-godot-package.md) · [原生 API](godot-api.md)
- **验收标准**：
  - 跑通与 Unity 同一个示例游戏（含对白、选择、立绘、BGM 与多语言切换）。
  - 明确列出并验证支持的导出平台清单（桌面、移动端、Web）。
  - 至少 5 位外部 Godot 开发者完成独立接入并反馈通过。

### Step 4：发布网页与 JavaScript 包（已完成）

- **定位**：直接复用 Step 1–2 已验证的 `crates/ktory-wasm` 与 `packages/ktory-wasm`，以极低边际成本服务网页游戏与 Web 工具开发者。
- **验收标准**：
  - 产出可独立安装的 JS／TS 包（含 `.wasm`、ESM 入口、`.d.ts` 类型声明与最小使用文档）。
  - 浏览器与 Node.js 环境的基础回归通过，版本号与发布流程自动化或可复现。

### Step 5：Unity 切换至 Rust 核心并退役 C# 核心（已完成）

- **策略**：先试再切。先完成全平台（尤其 **iOS 静态库** 与 **WebGL**）试出包与实机验证，确认工程成本和运行表现划算后再正式切换；若某平台存在不可接受的阻断则先重新评估。
- **验收标准**：
  - Unity 既有 EditMode／PlayMode 测试与 `unity/Sandbox` 全部通过。
  - 另一台设备上的真实 Unity 游戏工程无缝切换并照常运行。
  - 删除 `src/Ktory.Core` 及相关 C# 差分壳，仓库从此只维护单一 Rust 核心。

## 3. 明确不在 Phase 2 范围内的事项

以下事项全部保留在 [`docs/phase-1/backlog.md`](../phase-1/backlog.md)，待 Step 5 完成单核收口后再开启下一阶段规划：

- 跨文件共享呈现配置与编辑器资源绑定（D09, D16）
- 显式演出完成信号与中途节点交接（D13–D15）
- 稳定句子 ID 与翻译表导出／导入（D24）
- 按当前情况选择剧情／交还玩家操作后继续（D18）、配音系统、逐拍回溯与外部文件 URL 加载
