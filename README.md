<p align="center">
  <img src=".github/assets/ktory_logo.webp" alt="Ktory Logo" width="180" style="border-radius: 50%; box-shadow: 0 8px 32px rgba(0, 0, 0, 0.35);" />
</p>

<h1 align="center">Ktory</h1>

<p align="center">
  Text-first narrative authoring, orchestration and integration for dialogue-driven games.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/core-Rust-333333?logo=rust" alt="Rust core" />
  <img src="https://img.shields.io/badge/Unity-UPM%20Compatible-000000?logo=unity" alt="Unity UPM" />
  <a href="https://marketplace.visualstudio.com/items?itemName=ktory.ktory"><img src="https://img.shields.io/badge/VS_Code-Ktory_Extension-blue" alt="VS Code Ktory Extension" /></a>
  <a href="https://open-vsx.org/extension/ktory/ktory"><img src="https://img.shields.io/badge/Open_VSX-Ktory_Extension-purple" alt="Open VSX Ktory Extension" /></a>
</p>

---

Ktory aims to keep text and story flow together in `.ktr`, reducing repeated presentation settings and scene-specific integration code. The recommended workflow keeps dialogue order, choices and branches in the script while the host provides rendering, world state and actual event detection.

Text supports inline and multiline literal fragments fenced with three or more ASCII single quotes. Each locale can mix literal and formatted text. Renderers consume `Segments` when present to keep `.wait`, `//`, Markdown and native markup literal; see the [syntax and output contract](docs/phase-1/implementation.md).

- [Try Ktory Web Reader](https://reader.ktory.ink/)

Unity, Godot, the Web Reader and the offline VS Code preview run the same Rust story core. Unity uses the native plugins in its UPM package. The Web Reader and VS Code share `src/Ktory.Reader/wwwroot` and load Rust through WebAssembly. The homepage also uses the JavaScript client in `packages/ktory-wasm`.

Core session operations return ordered content, presentation cues, diagnostics and host requests as data. See the [runtime contract](docs/phase-1/implementation.md#523-%E6%9D%A1%E4%BB%B6%E6%B1%82%E5%80%BC%E7%AD%96%E7%95%A5) for condition answers, clock samples and snapshots.

The three Core presentation controllers also return a `PresentationResult` synchronously. Hosts handle the `TurnResult`s from advancing, skipping ahead, hiding, presentation changes and automatic actions in `Deliveries` order. To integrate a custom player, see the [presentation result contract](docs/phase-1/implementation.md#522-%E8%BE%93%E5%85%A5%E7%94%9F%E5%91%BD%E5%91%A8%E6%9C%9F%E4%B8%8E%E7%9B%B8%E9%82%BB%E5%A5%91%E7%BA%A62026-09-27).

## Installation

Use `KtoryPlayer` to play imported `.ktr` resources with native signals, or call `KtorySession` from your own GDScript framework. The Godot package includes an editable Control template and two playable examples. [Godot package, examples and export steps](docs/ktory-godot-package.md)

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

The verified preview.5 package can be pinned with `#upm-v0.1.0-preview.5`.

The Unity package guide covers the standard player, the editable Minimal UI sample, optional BGM and portrait tags shared with Web Reader, and Sandbox tests. The bundled story, *Phosphorescence*, is available in Chinese, Japanese, and English. Web Reader and Unity Sandbox play its BGM and show both character portraits. Open the script in VS Code to preview its dialogue. [Unity package integration guide](docs/ktory-unity-package.md)

## License

Ktory is released under the [MIT License](LICENSE), including the Core, the JavaScript package, the Unity package and the Godot add-on, so you can ship it in any game. Two parts are excluded:

- The VS Code extension (`src/Ktory.VSCode`) is open source under the [AGPL-3.0](src/Ktory.VSCode/LICENSE.txt). Scripts you write with it are not covered.
- The sample story *Phosphorescence* — its script text, character portraits and music — is © its author and included for demonstration only.

The names Ktory and Ktorium and the logo are not covered by these licenses; see [names and logos](TRADEMARKS.md). To contribute, see [CONTRIBUTING.md](CONTRIBUTING.md).
