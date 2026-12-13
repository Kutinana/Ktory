<p align="center">
  <img src=".github/assets/ktory_logo.webp" alt="Ktory logo" width="140" />
</p>

<h1 align="center">Ktory</h1>

<p align="center">
  <i>Write visual novels as you would a screenplay.</i>
</p>

<p align="center">
  <a href="https://reader.ktory.ink/">Live Demo</a> ·
  <a href="https://ktory.ink/en/">Website</a> ·
  <a href="https://ktory.ink/en/01-overview/02-quickstart/">Quickstart</a> ·
  <a href="docs/STATUS.md">Project status and versions</a> ·
  <a href="https://github.com/Kutinana/Ktory/discussions">Discussions</a>
</p>

<p align="center">
  <a href="LICENSE"><img src=".github/assets/badges/license.svg" alt="MIT license" /></a>
  <a href="https://marketplace.visualstudio.com/items?itemName=ktory.ktory"><img src=".github/assets/badges/vscode.svg" alt="VS Code Marketplace" /></a>
  <a href="https://open-vsx.org/extension/ktory/ktory"><img src=".github/assets/badges/openvsx.svg" alt="Open VSX" /></a>
  <a href="https://www.npmjs.com/package/ktory-wasm"><img src=".github/assets/badges/npm.svg" alt="npm ktory-wasm" /></a>
  <img src=".github/assets/badges/unity.svg" alt="Unity 2022.3+" />
  <img src=".github/assets/badges/godot.svg" alt="Godot 4.2+" />
</p>

<p align="center">
  <img src=".github/assets/demo.webp" alt="A Ktory script typed on the left plays line by line on the right: dialogue with a translation, a portrait expression change, a player choice, and narration" width="100%" />
</p>

## A script, on the page

```ktory
She: One last request—please, forget me.
  @ja: 最後にひとつだけお願いがあるの――どうか、私のことを忘れて。
  .expression(light_smile)

#choice
  * ["...You know I can't."]
  * [Stay silent]

She answered only with a faint, fleeting smile—and never once looked back.
```

- `Speaker: line` is a single *beat* of dialogue; omit the speaker for narration.
- Lines beginning with `.` stage that beat—expressions, voice cues, pauses, and more.
- An `@ja:` line (or any language tag) tucks its translation directly beneath the original.
- `#choice` opens a branch of `* [options]`.

## Why Ktory?

- **Reads like a script, edits like prose:** minimal syntax that stays out of the way, shaped around how writers actually draft.
- **Everything under one roof:** speakers, dialogue, stage directions, and translations live together in a single plain-text file.
- **One runtime, everywhere:** a dependency-free Rust core ensures identical, beat-for-beat execution across your editor, the web, and every game engine.
- **Zero build step, instant loads:** engines read plain-text `.ktr` directly. A 130,000-character script parses and loads in 5 ms.
- **Yours to extend:** define your own staging tags, and let the editor validate spelling and arguments as you type.

## Get started

| | |
| --- | --- |
| **Browser** | [Online Reader](https://reader.ktory.ink/). Nothing to install, open a script and play with it. |
| **VS Code** | Search for **Ktory** on the [Marketplace](https://marketplace.visualstudio.com/items?itemName=ktory.ktory) or [Open VSX](https://open-vsx.org/extension/ktory/ktory). Free, with syntax highlighting, live diagnostics, and an offline preview. |
| **Web / JavaScript** | `npm install ktory-wasm` (TypeScript types included; under 200 KB Brotli) runs `.ktr` scripts directly in the browser or Node.js. |
| **Unity** | Package Manager → *Add package from Git URL* → `https://github.com/Kutinana/Ktory.git#upm` (preview, Unity 2022.3+ and Unity 6). See the [Unity guide](https://ktory.ink/en/03-integration/01-unity-upm/). |
| **Godot** | GDExtension preview for Godot 4.2+ (no C# required), with native exports across six platforms. See the [Godot guide](https://ktory.ink/en/03-integration/05-godot/). |

Source builds include **First Light**, an editable example of the 25 [Stage Standard v1 tags](docs/stage-standard-v1.md). Import **Stage Standard UI** in [Unity](docs/ktory-unity-package.md) or open [the Godot scene](godot/addons/ktory/examples/stage_standard/stage_standard.tscn). Build the native library and sample from the same revision.

## Compared with other scripting languages

[Ink](https://github.com/inkle/ink) and [Yarn Spinner](https://github.com/YarnSpinnerTool/YarnSpinner) are the gold standards of narrative scripting, battle-tested across countless shipped games. If your project relies heavily on complex state logic inside the script itself—or you already have a well-worn pipeline around either—they remain an excellent choice.

Ktory is built specifically for visual novels and dialogue-driven staging. Out of the box, it gives you:

- Named speakers with default portraits, voices, and expression sets that you can override on any individual line.
- Project-defined staging tags, validated in real time as you write.
- Inline localization in a single file. No parallel scripts or brittle spreadsheets to keep in sync.
- Seamless runtime language switching, with native support for dual-language subtitles.
- Declarative clocks and parallel tracks, letting lyrics or cues lock onto a music playhead with precision.
- A single, dependency-free Rust core running natively in Unity, standard Godot (no C#), Node.js, and the browser.
- Direct plain-text loading with zero build step. On a ~130,000-character script, Ktory parses and loads raw `.ktr` in ~5 ms, which is 2.5x faster than Ink `.json` and 5x faster than Yarn `.yarnc`.

## Contact

Questions, ideas, or something you've built with Ktory? Share them in [Discussions](https://github.com/Kutinana/Ktory/discussions).

Found a bug? Please open an [issue](https://github.com/Kutinana/Ktory/issues).

## License

Ktory is open source under the [MIT License](LICENSE), covering the core, the JavaScript package, the Unity package, and the Godot add-on. It's free to use in both personal and commercial projects, yet two parts are excluded:

- The VS Code extension (`src/Ktory.VSCode`) is open source under [AGPL-3.0](src/Ktory.VSCode/LICENSE.txt). Scripts you author with it remain entirely yours.
- The sample story's text, character portraits, and music is © its author and included for demonstration only.

To contribute, see [CONTRIBUTING.md](CONTRIBUTING.md).
