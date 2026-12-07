<p align="center">
  <img src=".github/assets/ktory_logo.webp" alt="Ktory logo" width="140" />
</p>

<h1 align="center">Ktory</h1>

<p align="center">
  <i>Write visual novels the way you write a screenplay.</i>
</p>

<p align="center">
  <a href="https://reader.ktory.ink/">Live demo</a> ·
  <a href="https://ktory.ink/en/">Website</a> ·
  <a href="https://ktory.ink/en/01-overview/02-quickstart/">Quickstart</a> ·
  <a href="https://github.com/Kutinana/Ktory/discussions">Discussions</a>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license" /></a>
  <a href="https://marketplace.visualstudio.com/items?itemName=ktory.ktory"><img src="https://img.shields.io/badge/VS%20Code-Marketplace-007acc" alt="VS Code Marketplace" /></a>
  <a href="https://open-vsx.org/extension/ktory/ktory"><img src="https://img.shields.io/badge/Open%20VSX-ktory-a60ee5" alt="Open VSX" /></a>
  <a href="https://www.npmjs.com/package/ktory-wasm"><img src="https://img.shields.io/badge/npm-ktory--wasm-cb3837" alt="npm ktory-wasm" /></a>
  <img src="https://img.shields.io/badge/Unity-2022.3%2B-000000?logo=unity" alt="Unity 2022.3+" />
  <img src="https://img.shields.io/badge/Godot-4.2%2B-478cbf?logo=godotengine&logoColor=white" alt="Godot 4.2+" />
</p>

<p align="center">
  <img src=".github/assets/demo.webp" alt="A Ktory script typed on the left plays line by line on the right: dialogue with a translation, a change of expression on the speaker's portrait, a choice and narration" width="100%" />
</p>

## A script, literally

```ktory
She: One last request—please, forget me.
  @ja: 最後にひとつだけお願いがあるの――どうか、私のことを忘れて。
  .expression(light_smile)

#choice
  * ["...You know I can't."]
  * [Stay silent]

She gave no reply, only a soft, fleeting smile—and never once looked back.
```

- `Speaker: line` is one *beat* of dialogue.
- A line without a speaker is one *beat* of narration.
- A line starting with `.` directs the current line: expressions, voice, pauses…
- An `@ja:` line (or any language code) sits right under the original as its translation.
- `#choice` opens a menu of `* [options]`.

## Why Ktory?

- **Reads and writes like a screenplay:** the simplest form to edit, close to how playwrights already write.
- **Everything in one script:** speakers, lines, directions and translations live together in a single file.
- **One core everywhere:** a dependency-free Rust core behaves the same, beat for beat, in your editor and in any engine.
- **No precompilation, and fast:** games read plain-text `.ktr` directly. A 130,000-character script parses and loads in about 5 ms.
- **Extensible:** your game defines its own presentation tags, and `ktory.tags.json` checks their spelling and parameters as you type.

## Get started

| | |
| --- | --- |
| **Browser** | Open the [online Reader](https://reader.ktory.ink/). Nothing to install; what you write is what plays. |
| **VS Code** | Search for **Ktory** in the [Marketplace](https://marketplace.visualstudio.com/items?itemName=ktory.ktory) or on [Open VSX](https://open-vsx.org/extension/ktory/ktory). Free, with highlighting, error checking and a live preview. |
| **Web / JavaScript** | `npm install ktory-wasm` (TypeScript types included, under 200 KB with Brotli) runs scripts in the browser or Node.js on the same core as the Reader. |
| **Unity** | Package Manager → *Add package from Git URL* → `https://github.com/Kutinana/Ktory.git#upm` (preview, Unity 2022.3+ and Unity 6). See the [Unity guide](https://ktory.ink/en/03-integration/01-unity-upm/). |
| **Godot** | Preview, Godot 4.2+, no C# needed, native exports for six platforms. See the [Godot guide](https://ktory.ink/en/03-integration/05-godot/). |

## Compared with other scripting languages

[Ink](https://github.com/inkle/ink) and [Yarn Spinner](https://github.com/YarnSpinnerTool/YarnSpinner) are the two most mature narrative scripting languages, with many shipped games behind them. If your project leans heavily on state logic inside the script, or already has a mature wrapper around one of them, they remain a fine choice.

Ktory focuses on visual novels and dialogue-driven staging, and ships these out of the box:

- Speakers with default portraits, voices and expression sets, overridable line by line.
- Project-level custom presentation tags, checked live in the editor.
- All languages in one file, with no separate scripts or spreadsheets to keep in sync.
- Language switching at runtime, plus a primary and a secondary language at once for dual subtitles.
- Declarative clocks and multiple tracks, so lyrics can follow the music's playhead precisely.
- One dependency-free Rust core, native in Unity, standard Godot (no C#) and the browser or Node.js.

## Contact

Share questions, ideas and the things you make with Ktory in [Discussions](https://github.com/Kutinana/Ktory/discussions).

Found a bug? Please open an [issue](https://github.com/Kutinana/Ktory/issues).

## License

Ktory is open source under the [MIT License](LICENSE), including the core, the JavaScript package, the Unity package and the Godot add-on, so you can ship it in any game. Two parts are excluded:

- The VS Code extension (`src/Ktory.VSCode`) is open source under the [AGPL-3.0](src/Ktory.VSCode/LICENSE.txt). Scripts you write with it are not covered.
- The sample story *Phosphorescence* — its script text, character portraits and music — is © its author and included for demonstration only.

The names Ktory and Ktorium and the logo are not covered by these licenses; see [names and logos](TRADEMARKS.md). To contribute, see [CONTRIBUTING.md](CONTRIBUTING.md).
