---
title: VS Code 扩展安装
description: 安装 VSIX，在编辑器中离线试读当前 Ktory 剧本
sidebar:
  order: 3
---

本节将介绍如何安装 Ktory for VS Code 插件，让您能够在 VS Code 中快速编辑 Ktory 剧本，并进行便捷的离线试读。

## 安装插件

若您使用的是 VS Code，您可以直接在 <a href="https://marketplace.visualstudio.com/items?itemName=Ktory.ktory" target="_blank">Extension Marketplace</a> 中搜索 "Ktory" 来安装插件。或直接 <a href="vscode:extension/ktory.ktory" target="_blank">点此链接以安装</a>。

若您使用的是衍生自 VS Code 的编辑器，如 Cursor, Antigravity IDE 等，您可以在其扩展市场中搜索 "Ktory" 来安装扩展。

若您的编辑器不支持 Marketplace 安装，您可以从 <a href="https://open-vsx.org/extension/ktory/ktory" target="_blank">Open VSX</a> 中下载 VSIX 文件，然后手动安装。

## 写作与试读

VSIX 内置 Rust WebAssembly 核心。试读无需安装 .NET、启动 Unity、运行本地服务或连接在线试读器。

- 点击阅读区或按空格／Enter 快显和推进；用按钮或数字键提交选择。
- 选择入口小节或切换剧本语言。「自动」跟随各段落的设置。重新加载或重启播放会保留所选语言，关闭预览后再打开则恢复自动。
- 编辑后点击 **重新载入编辑器内容** 或运行 **Ktory: Reload Preview from Editor**。修改单个对白拍的措辞或已有译文时，预览读取未保存的缓冲区并保留当前分支和时钟。选项、标签或结构变化会从入口开始新会话。
- 普通输入不会自动重启试读；面板会提示仍在阅读旧版本。RESTART 重放已载入的快照。
- 核心提供行列位置的错误同时出现在面板和 Problems 列表；修改源码后清除旧诊断。

预览使用共用 Reader 的打字机，按句中修饰符显示停顿、基础样式和注音。未知外部条件按成立处理，条件链采用首个成立的分支。未知演出会跳过。编辑器预览会过滤可执行 HTML、资源加载元素及任意 HTML 属性。

## 开发与分发

从仓库的 `src/Ktory.VSCode` 执行 `pnpm install --frozen-lockfile`、`pnpm build`、`pnpm test`、`pnpm test:integration`、`pnpm package`。开发构建需要 Node.js 20+、pnpm 10 和 Rust 工具链（在仓库根目录执行 `rustup toolchain install`）；安装包的使用者不需要这些工具。

TextMate grammar 在扩展目录唯一维护，门户直接引用它。生成的 `reader/` 和 VSIX 不能作为另一套源码修改。完整流程见 [扩展 README](https://github.com/Kutinana/Ktory/blob/main/src/Ktory.VSCode/README.md)。
