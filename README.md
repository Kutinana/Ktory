<p align="center">
  <img src=".github/assets/ktory_logo.webp" alt="Ktory Logo" width="180" style="border-radius: 50%; box-shadow: 0 8px 32px rgba(0, 0, 0, 0.35);" />
</p>

<h1 align="center">Ktory</h1>

<p align="center">
  Text-first narrative authoring, orchestration and integration for dialogue-driven games.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/.NET-netstandard2.1%20%7C%20net9.0-512BD4?logo=dotnet" alt=".NET" />
  <img src="https://img.shields.io/badge/Unity-UPM%20Compatible-000000?logo=unity" alt="Unity UPM" />
  <a href="https://marketplace.visualstudio.com/items?itemName=ktory.ktory"><img src="https://img.shields.io/badge/VS_Code-Ktory_Extension-blue" alt="VS Code Ktory Extension" /></a>
  <a href="https://open-vsx.org/extension/ktory/ktory"><img src="https://img.shields.io/badge/Open_VSX-Ktory_Extension-purple" alt="Open VSX Ktory Extension" /></a>
</p>

---

Ktory aims to keep text and story flow together in `.ktr`, reducing repeated presentation settings and scene-specific integration code. The recommended workflow keeps dialogue order, choices and branches in the script while the host provides rendering, world state and actual event detection.

Text supports inline and multiline literal fragments fenced with three or more ASCII single quotes. Each locale can mix literal and formatted text. Renderers consume `Segments` when present to keep `.wait`, `//`, Markdown and native markup literal; see the [syntax and output contract](https://github.com/Kutinana/Ktory/blob/main/docs/phase-1/implementation.md).

- [Try Ktory Web Reader](https://reader.ktory.ink/)

The static Web Reader and offline VS Code preview (`src/Ktory.VSCode`) use the Rust core (`crates/ktory-core`) through `crates/ktory-wasm`. The homepage demo uses the same Rust session and linter to run edits in the browser. All three consume the ES module and TypeScript declarations in `packages/ktory-wasm`. The Reader and VS Code preview share the frontend of the local ASP.NET Reader (`src/Ktory.WebReader`), whose HTTP host uses the C# core (`src/Ktory.Core`). The repository also contains the Unity package sources (`src/Ktory.Unity`) and the portal (`website`). The single TextMate grammar is shared by the VS Code extension, portal, landing page and Reader source editor.

Core session operations return ordered content, presentation cues, diagnostics and host requests as data. See the [runtime contract](https://github.com/Kutinana/Ktory/blob/main/docs/phase-1/implementation.md#523-%E6%9D%A1%E4%BB%B6%E6%B1%82%E5%80%BC%E7%AD%96%E7%95%A5) for condition answers, clock samples and snapshots.

The three Core presentation controllers also return a `PresentationResult` synchronously. Hosts handle the `TurnResult`s from advancing, skipping ahead, hiding, presentation changes and automatic actions in `Deliveries` order. To integrate a custom player, see the [presentation result contract](https://github.com/Kutinana/Ktory/blob/main/docs/phase-1/implementation.md#522-%E8%BE%93%E5%85%A5%E7%94%9F%E5%91%BD%E5%91%A8%E6%9C%9F%E4%B8%8E%E7%9B%B8%E9%82%BB%E5%A5%91%E7%BA%A62026-09-27).

## Installation

Use `KtoryPlayer` to play imported `.ktr` resources with native signals, or call `KtorySession` from your own GDScript framework. The Godot package includes an editable Control template and two playable examples. [Godot package, examples and export steps](https://github.com/Kutinana/Ktory/blob/main/docs/ktory-godot-package.md)

### JavaScript and TypeScript

Install the package from npm in a browser or Node.js project.

```sh
npm install ktory-wasm
```

The package includes the Rust WASM, TypeScript types and runnable examples. [JavaScript package guide](packages/ktory-wasm/README.md)

### VS Code

If you use Visual Studio Code or other derived versions (including Cursor, Antigravity IDE) as IDE, you can search for Ktory in the marketplace directly for installation.

### Unity

Package Manager -> Add package from Git URL...

```bash
https://github.com/Kutinana/Ktory.git#upm
```

For reproducible integration, pin a generated package commit or immutable release tag and record its source commit; the main branch's Core directory is not itself a UPM package.

The Unity package guide covers the standard player, the editable Minimal UI sample, optional BGM and portrait tags shared with Web Reader, and Sandbox tests. The bundled story, *Phosphorescence*, is available in Chinese, Japanese, and English. Web Reader and Unity Sandbox play its BGM and show both character portraits. Open the script in VS Code to preview its dialogue. [Unity package integration guide](USAGE.md)

## License

Ktory is released under the [MIT License](LICENSE), including the Core and the Unity package. Two parts are excluded:

- The VS Code extension (`src/Ktory.VSCode`) is free for personal and commercial use under its own [license](https://github.com/Kutinana/Ktory/blob/main/src/Ktory.VSCode/LICENSE.txt).
- The sample story *Phosphorescence* — its script text, character portraits and music — is © its author and included for demonstration only.
