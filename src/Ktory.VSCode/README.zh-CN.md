# Ktory for VS Code

[English](https://github.com/Kutinana/Ktory/blob/main/src/Ktory.VSCode/README.md) | [简体中文](https://github.com/Kutinana/Ktory/blob/main/src/Ktory.VSCode/README.zh-CN.md) | [日本語](https://github.com/Kutinana/Ktory/blob/main/src/Ktory.VSCode/README.ja.md)

`.ktr` 语法高亮与离线预览阅读面板，由 Ktory Rust 核心驱动。

## 什么是 Ktory

Ktory 是一套专为对白驱动型游戏设计的创作与集成系统。

访问 [Ktory 官方网站](https://ktory.ink) 了解更多信息。

## 安装与阅读预览

1. 从 VS Code 插件市场安装本扩展。
2. 打开任意 `.ktr` 剧本文件，点击编辑器右上角的 **在侧边打开预览 (Open Preview to the Side)** 图标，或执行命令 **Ktory: Open Preview to the Side**。资源管理器右键菜单同样支持该命令。
3. 点击阅读区域或按下 Space / Enter 推进文本显示。使用选项按钮或数字键选择分支。阅读器同时支持自动播放（AUTO）、快进及重播控制。
4. 在预览工具栏中使用**剧本语言下拉框**即时切换对话显示语言。该列表包含 zh/en/ja 以及剧本中提取的语言标签；缺失的翻译遵循核心的回退（fallback）规则。
5. 修改后点击 **Reload** 或执行 **Ktory: Reload Preview from Editor**，预览会读取当前缓冲区，包括未保存的内容。仅改一个对白拍的措辞或已有译文时，预览保留当前分支、已选记录和时钟。修改选项、标签或剧情结构会开始新会话。**Restart** 从头播放已载入的剧本。

扩展的界面语言（工具栏、状态与提示信息）由 VS Code 配置项 `ktory.preview.uiLanguage` 严格控制（支持跟随 VS Code 的 `auto`，以及 `zh-cn`、`en`、`ja`），与工具栏中的剧本对话语言相互独立。

每个预览面板跟随显式打开它的文档。切换编辑器标签页不会静默替换故事内容。关闭面板将释放其运行时；重新打开会启动全新会话。解析错误将显示在面板中，若核心提供了源码位置，还会同步显示在 VS Code 的“问题 (Problems)”列表中。诊断信息对应实际加载的版本，并在文档更改时自动清除。

VSIX 安装包内置 Rust WebAssembly 核心与 Reader 资源。最终用户无需预装 .NET、Unity、本地 Web 服务器或在线连接，剧本不会被上传到任何外部网络。本扩展主要面向桌面版 VS Code（包含标准的远程扩展宿主 Remote Extension Host）；`vscode.dev` 目前不是已验证的目标平台。

预览对未知选项条件使用 Core 的 `TreatUnknownAsTrue` 模式，并跳过未知的表现层指令。它支持基础富文本与注音（Ruby）；编辑器预览中会过滤可执行 HTML、加载外部资源的元素及任意 HTML 属性。预览不保证 Unity 渲染、资源绑定或游戏状态行为的一致性。语法高亮基于 TextMate 语法，并非语义分析器或语言服务器（Language Server）。

## 许可证

本扩展是开源软件，采用 [GNU Affero 通用公共许可证 3.0](https://github.com/Kutinana/Ktory/blob/main/src/Ktory.VSCode/LICENSE.txt)（AGPL-3.0-only）。您可以将其用于任何用途，包括为商业游戏编写剧本。分发修改后的版本时，须以同一许可公开源代码，并改用其他名称（[名称与标志](https://github.com/Kutinana/Ktory/blob/main/TRADEMARKS.md)）。您编写的剧本及其它原创内容不受 AGPL 约束。内置的第三方组件保留其原有许可证；详情请见安装扩展目录中的 `reader/highlighting/`。Ktory Core、Unity 包、Godot 插件与 JavaScript 包另以 [MIT 许可证](https://github.com/Kutinana/Ktory/blob/main/LICENSE)开放，在游戏中发行运行时请使用它们。

## 故障排查

若离线运行时加载失败，请检查 **输出 (Output) → Ktory Preview**，然后关闭并重新打开面板。若安装包缺失运行时文件，请重新构建并安装完整的 VSIX 包。语法高亮功能独立于阅读面板运行。
