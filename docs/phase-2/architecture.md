# Phase 2 架构与跨引擎 FFI 边界

更新日期：2026-12-13

[当前进度与版本](../STATUS.md) | 关联规划：[plan.md](plan.md) | 执行清单：[tasks.md](tasks.md)

## 1. 整体分层

Phase 2 的目标架构是以单一纯净的 Rust 核心为底座，向上为不同宿主提供**各自最原生、最薄的接入层**（`ktory-core` 通过 Cargo features 区分全量构建与 `compact-reader` 精简构建，并在 `77e451c` 起额外暴露面向编辑器的可恢复解析与项目上下文分析 `analyze_with_project`）：

```text
                    ┌─────────────────────────────────────────┐
                    │       crates/ktory-core (纯净核心)       │
                    │  零外部依赖 · #![forbid(unsafe_code)]   │
                    │  flat arena 编号引用 · 同步返回结果      │
                    └────────────────────┬────────────────────┘
                                         │
          ┌──────────────────────────────┼──────────────────────────────┬──────────────────────────┐
          ▼                              ▼                              ▼                          ▼
 ┌───────────────────┐         ┌───────────────────┐         ┌───────────────────┐      ┌─────────────────────┐
 │ crates/ktory-wasm │         │ crates/ktory-gdext│         │ crates/ktory-ffi  │      │ Ktorium core-host   │
 │   (Step 1–2, 4)   │         │     (Step 3)      │         │     (Step 5)      │      │ (外部桌面编辑器仓库) │
 │  WASM 句柄 + JSON │         │ godot-rust 原生类 │         │ C ABI 句柄 + JSON │      │ WASM / 原生子进程    │
 └─────────┬─────────┘         └─────────┬─────────┘         └─────────┬─────────┘      └──────────┬──────────┘
           ▼                             ▼                             ▼                           ▼
  packages/ktory-wasm           Godot 4 GDExtension           Unity C# P/Invoke           Ktorium (Go 原生桌面)
  ├─ 在线静态 Reader            (全平台导出插件)              ├─ 桌面 / 移动 (.a/.so/.dll) (已切换 Rust 核心)
  ├─ VS Code 扩展                                             └─ WebGL (静态链接 .a)
  ├─ 官网首页实时演示
  └─ 对外 JS/npm 包
```

Rust 和 Unity 托管兼容层各自只为 Main 保留一个 `PresentationController`，继续提供原来的按播放头查询接口。辅助播放头仍可同时显示、结束和保留输出。完整的会话与呈现令牌决定一次异步输入能否生效。

Core 的 `TurnResult.deliveries` 决定顺序。[共享桥接](../../crates/ktory-bridge/src/deliveries.rs)按播放头和实际派发的标签 ID 归组，保留独立标签、其他输出和时钟重置的相对位置。Web 使用本次回应的 [`deliveryEvents`](../../packages/ktory-wasm/index.d.ts)，原生舞台复用同一归组逻辑。刷新或恢复只更新显示，诊断历史仅供查看。

## 2. 单核行为验证

`crates/ktory-core` 负责剧情执行，`ktory-conformance` 在 CI 重放 `tests/conformance/cases/` 的固定预期。架构检查继续约束依赖、内存所有权和 `unsafe` 边界。FFI、WASM、Godot 和 Unity 测试分别覆盖各自的宿主接口。

迁移期间使用 C# 与 Rust 差分工具比对轨迹和跨核存档。源提交 `8c602f2` 保留最后的双核工具链，可用于复核历史数据。[固定版本与验收](unity-native-smoke.md)

## 3. 已确认的跨引擎 FFI 边界决策（2026-12-06）

以下四条原则适用于 Step 3（Godot）、Step 4（JS 包）与 Step 5（Unity）：

### 决策 1：引擎原生优先，不做厚重中间层
- **Godot（Step 3）**：采用 `godot-rust`（`gdext`）直接依赖 `ktory-core`，把核心能力包装为原生 Godot 节点／资源与信号，不在 Godot 侧硬套 C ABI。
- **Unity（Step 5）**：单独提供薄层 C ABI crate（`ktory-ffi`）供 C# P/Invoke 调用。
- **可复用协议层**：`crates/ktory-bridge` 提供对白、选择、时钟和交付的 JSON 值投影。Godot 将值直接转换为原生 Variant，WASM 保留原有 JSON 状态和命令接口。[Godot API](godot-api.md)

### 决策 2：跨边界默认采用 JSON 载荷
- 对白驱动叙事交互属于低频调用（玩家点击才推进，每帧最多一次时钟更新），跨边界统一采用 JSON（复用 `ktory-core::json`，不引入额外重型序列化依赖）。
- 高频轮询路径（如每帧 `update_clocks`）采用**无变化早退**策略：无输出、无门控解除、无诊断变化时直接返回轻量标记，避免每帧构造大对象。
- 仅在真机性能分析确认序列化构成瓶颈时，再针对热点接口单独优化。

### 决策 3：`unsafe`、内存与异常的硬隔离
- **`unsafe` 范围**：`ktory-core` 永久保留 `#![forbid(unsafe_code)]`；所有 `unsafe` 严格限制在薄层边界 crate（`ktory-wasm`、`ktory-ffi`、引擎绑定）内，并逐处写明安全前置条件。
- **内存所有权**：严格遵守“谁分配谁释放”。Rust 侧返回给宿主的任何缓冲区／字符串统一由 Rust 导出的释放函数（Unity 见 `ktory_buffer_free`）回收；宿主侧收到后立即拷贝进托管对象并在 `finally`／RAII 中释放。
- **异常隔离**：严禁 Rust `panic` 跨过 FFI 边界（跨界 panic 属于未定义行为）。所有边界入口必须无 panic 路径或显式捕获，将错误统一编码为错误码或错误 JSON 返回给宿主。

### 决策 4：默认全平台打包设计
各引擎接入默认面向全平台导出，不把移动端或 Web 留作事后补丁：

| 平台类别 | 产物形态与关键约束 |
| --- | --- |
| **Windows / macOS / Linux** | 动态库（`.dll` / `.dylib` / `.so`），macOS 兼顾 `arm64` 与 `x86_64`（或 Universal Binary） |
| **iOS** | **静态库（`staticlib` `.a`）**；所有导出的 C ABI 符号必须带统一前缀 `ktory_` 防止与引擎或其他插件符号冲突 |
| **Android** | 对应 ABI 的 `.so`（`arm64-v8a`、`armeabi-v7a` 等） |
| **Godot Web** | `wasm32-unknown-emscripten` 生成 GDExtension 动态模块，匹配单线程 dlink 模板。[实测构建](godot-smoke.md) |
| **网页端 / Unity WebGL** | 网页端使用 `wasm32-unknown-unknown` 的 `ktory_wasm.wasm`。Unity 的 Step 5.1 冒烟采用 `wasm32-unknown-emscripten` 的静态库和 `__Internal`，同一归档已在 2022.3.62f3 与 6000.6.9f1 的 WebGL Player 运行。[实测记录](unity-native-smoke.md) |

### Step 5 Unity C ABI

- **导出符号**统一使用 `ktory_` 前缀。签名与缓冲区释放约定以 [ktory.h](../../crates/ktory-ffi/include/ktory.h) 为准。
- **返回结构**：统一返回 `KtoryBuffer { ptr, len, code }`（`code == 0` 成功），C# 侧在 `try/finally` 中立即拷走 UTF-8 字符串并调用 `ktory_buffer_free`。
- **热路径早退**：`ktory_player_tick` 在无输出、无门控解除且状态未变时返回空 `KtoryBuffer { null, 0, 0 }`，保证 60fps 轮询零 JSON 分配。
- 会话句柄采用非零 `uint32_t`，创建后由宿主持有，在停止或替换会话时销毁。`invoke` 投递有序的输出、标签、诊断和外部时钟重置。每次自动推进后，Unity 先执行该拍的宿主回调，再请求下一拍。
- 普通帧一次调用 `tick`。有定时显示和游戏处理器时可拆成显示、会话两阶段，使处理器在同一帧观察到隐藏，采样到更新后的外部时钟。[参数与内存所有权](../../crates/ktory-ffi/include/ktory.h)
- `debug_state` 同步返回活动与保留呈现、时钟、门控、调用栈、循环和呈现计时。Unity 调试窗口在绘制时读取。WebGL 和 iOS 均使用 `__Internal`。
- 托管 `KtoryParser.Parse` 通过 `ktory_parse` 获取可编辑的 AST。宿主仍可编辑 AST，再交给 `KtorySequencer(KtoryFile)` 启动。条件使用 `ConditionalStep` 和 `ConditionalBranch`，内联修饰符通过 `TextSegment` 读取。旧的托管 `GuardCondition` 属性和 `TextDesugarer.Desugar` 已随对应语法退役。

## 4. 网页端共享客户端（已落盘）

WASM 句柄和 Unity 原生句柄可以按会话协商增量观察。首次观察、恢复或重新同步时发送完整基线，后续传递新事件、变化字段、呈现槽变更和新增的已选 ID。JS 与 C# 在宿主还原公开状态。JSON 快照统一使用版本 1，含条件块的快照另记录条件分支路径和求值状态。Web 客户端以独立 UTF-8 缓冲区传递剧本源码，选项仍由 JSON 编码。显示结束由 renderer 使用会话及呈现令牌确认。

网页状态的 `callStackDepth` 只统计 Main 尚未返回的调用。完整回包和增量观察都通过 `Sequencer::call_stack_depth()` 直接读取深度。需要逐帧信息的调试和行为对照仍使用 `get_call_stack_snapshot()`。

`packages/ktory-wasm/ktory-wasm.js`（配同名 `.d.ts`）是网页端与 Node 端的唯一 JS 客户端封装：
- 支持传入 URL 或已读取的 `ArrayBuffer`/`Uint8Array`（供 Node 侧零 HTTP 直接实例化）。
- 统一暴露 Linter（单文件、单清单、项目多清单合并）与会话句柄生命周期（`createSession` / `dispose`）。
- 在线静态 Reader、VS Code 扩展、官网首页实时演示已全部复用此层，npm 包以薄入口选择浏览器或 Node 的 WASM 加载方式，公共会话默认使用 AskHost，原试读入口保持宽容模式。[包与接口](../../packages/ktory-wasm/README.md)
