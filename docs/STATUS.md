# Ktory 工程状态

更新于 2026-12-13。这里记录交付边界与待验收项。各产品独立发版，源码版本查清单，实际交付查标签或产物提交，接入版本查使用方的锁文件。历史测试数据随原提交保留。

## 当前能力

- Rust Core 负责解析、诊断、剧情执行、Main 输入、多轨、双语和快照。完整构建支持[多文件项目](multi-file-spec.md)、跨文件调用和 `_project.ktr` 共享声明。静态 Reader 保持单文件入口与 [WASM 体积门槛](../scripts/rust-wasm-size.mjs)。
- [Stage Standard v1](stage-standard-v1.md) 是可选的宿主演出协议。Web 舞台与导出播放器共用实现。Unity 和 Godot 源码附带 First Light 模板，2026-12-12 在 macOS 上完成示例验收。该验收范围限于当时的源码与环境。
- Reader 统一标准标签检查，Web 根据 Core 本次派发顺序处理事件，输入控制器只服务 Main。项目检查复用编译结果，原生导入可省略导航。Reader 的测试与发布共用一次构建。2026-12-13 的 [Reader 部署](https://github.com/Kutinana/Ktory/commit/f3ee7a8cdd6abee2a4512b168dbf7a3d98c4db33)来自 `e734404`，WASM 经 Brotli 11 压缩后为 130,811 字节。
- 2026-12-13 在 macOS arm64 用本轮源码和本机原生库运行 Unity 6000.6.9f1 隔离 Sandbox。EditMode 15/15、PlayMode 29/29 和原生插件冒烟通过，覆盖[三文件项目导入与章节修改后的自动重导入](../src/Ktory.Unity/Tests/Editor/TagDeclarationImportTests.cs)、跨文件调用与返回、Main 输入、ReaderSample 和舞台。
- 同日，macOS arm64 上的 Godot 4.2.2 和 4.8 通过首次导入、缓存复用、章节修改后重导入、跨文件播放与返回、API 及示例测试。两版均拦截了故意构造的无效跳转。4.2.2 自动退出仍可能返回 1，[本地检查](ktory-godot-package.md#从仓库构建和验证)会核对扫描与清理记录，再独立读取导入资源。

## 从哪里查版本

| 产品 | 源码或锁定位置 | 交付和验收依据 |
| --- | --- | --- |
| Core | [Cargo.toml](../crates/ktory-core/Cargo.toml) | [行为样例](../tests/conformance/README.md)与使用方锁定的提交，版本号相同的源码仍可能不同 |
| 独立 Reader | [构建与发布](../.github/workflows/test-core-reader.yml) | [deploy-reader](https://github.com/Kutinana/Ktory/commits/deploy-reader/) 提交消息记录来源，官网演示另由[固定提交与 SHA-256](../website/scripts/prepare-runtime.mjs)决定 |
| JavaScript | [package.json](../packages/ktory-wasm/package.json) · [接口](../packages/ktory-wasm/README.md) | [js-v0.4.0](https://github.com/Kutinana/Ktory/releases/tag/js-v0.4.0) 与 [npm](https://www.npmjs.com/package/ktory-wasm) |
| VS Code | [package.json](../src/Ktory.VSCode/package.json) · [更新记录](../src/Ktory.VSCode/CHANGELOG.md) | [vscode-v0.5.1](https://github.com/Kutinana/Ktory/releases/tag/vscode-v0.5.1)，含多文件导航和预览事件顺序修复 |
| Unity | [package.json](../src/Ktory.Unity/package.json) · [接入](ktory-unity-package.md) | [upm-v0.4.0-preview.1](https://github.com/Kutinana/Ktory/tree/upm-v0.4.0-preview.1) 指向生成的包，含多文件项目和 First Light。[历史验收](phase-2/unity-native-smoke.md) |
| Godot | [plugin.cfg](../godot/addons/ktory/plugin.cfg) · [原生 API](phase-2/godot-api.md) | [接入与导出矩阵](ktory-godot-package.md)，此前六平台导出记录不覆盖新舞台 |
| Ktorium | [Core 锁定](https://github.com/Kutinana/Ktorium/blob/main/core/Cargo.toml) · [同步流程](https://github.com/Kutinana/Ktorium/blob/main/docs/core-upgrade.md) | 以使用方的完整 `rev` 为准。升级时成套同步预览、H5 播放器和 WASM |

## 下一步

1. 为 [Reader 发布流程](ktory-workflow.md#发布产物与托管入口)的 WASM 体积预算留出余量，验证与完整构建共有的运行行为。
2. 继续验证公开下载包、外部开发者接入和新舞台的目标平台。
3. 可配置资源绑定、演出完成信号、跨引擎翻译表等见[待解决的工程问题](phase-1/backlog.md)。

## 按问题查文档

[产品边界](ktory-design-charter.md) · [历史决策](phase-1/scope.md) · [语法与运行协议](phase-1/implementation.md) · [桥接与内存所有权](phase-2/architecture.md) · [验证和发布](ktory-workflow.md) · [迁移计划](phase-2/plan.md) · [迁移记录](phase-2/tasks.md)
