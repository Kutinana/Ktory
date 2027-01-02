# Changelog

## 0.7.0

- Complete portrait entry and exit tags, animation presets and their parameters while editing a script.
- Catch invalid preset arguments and conflicting durations in both shorthand and parameterized animations.

## 0.6.0

- Explore sections and speakers with the outline, hover and completion. Find references and rename within the correct scope.
- Cross-file preview includes unsaved edits in open scripts. Preview and diagnostics respect scripts with no declared source language.

## 0.5.1

- Play preview effects once in script order when a line mixes stage tags and clock operations.
- Keep preview input handling on the main playhead when background tracks are running.

## 0.5.0

- Open a folder of `.ktr` scripts to preview a story across chapters. A target such as `=> chapters/shop.ktr#market` enters a section in another file and returns to the caller with `-> return`.
- Use Go to Definition and completion to find chapter files and sections. The preview uses unsaved changes in open chapter files when you load or reload it.
- Set shared speakers, default languages, localized titles, and the project's entry in an optional `_project.ktr` at the workspace root.
- The preview shares the web Reader's stage for dialogue, portraits, transitions, and Main and auxiliary tracks.

## 0.4.1

- Regional language tags now select the matching translation before falling back to the script's default language. For example, `zh_tw` is normalized to `zh-TW` and falls back to `zh-Hant` when available. This applies to dialogue, speaker names, and choices in the preview.
- The offline preview uses a smaller WebAssembly build and loads syntax highlighting on demand.

## 0.4.0

- New inline modifiers inside a line: `<.wait(0.3)>` pauses the typewriter at that spot, and `<.b>`, `<.i>`, `<.s>` and `<.ruby("…")>` style or annotate text. `<.strong>`, `<.em>`, `<.del>` and `<.delete>` work as other names for the same styles. They work in dialogue, every translation, choices and speaker names, and the preview shows them.
- Conditions are now written as `#if` / `#elif` / `#else` blocks, without a trailing colon. Wrap choice options in `#if` to show them only when a condition holds.
- The old shorthand (`**bold**`, `*italic*`, `~~strike~~`, `[base]{ruby}` and `? {condition}`) is no longer accepted. Each one is reported with a one-click fix, and "Rewrite all legacy Ktory syntax" updates a whole file at once.
- Highlighting covers the new syntax, and writing `#if x:` with a colon is marked as an error.
- The preview now takes its timing (`.wait`, `.next`, `.skippable`, `.duration` and `#AUTO`) from the same core as Unity and Godot, so pauses and automatic advances match them exactly.

## 0.3.1

- The extension is now open source under the AGPL-3.0. You can still use it for any purpose, including commercial games, and the scripts you write are not affected.

## 0.3.0

- The offline preview and editor diagnostics now run on the Rust WebAssembly core shared with the Web Reader.
- Use Unicode names for sections, jumps, calls and track sources. For example, `-> 塔顶` jumps to `=== 塔顶 ===`. Highlighting, diagnostics and the preview recognize these names. Case is ignored, and composed and decomposed spellings remain distinct.

## 0.2.3

- Preview plays multitrack scripts: auxiliary tracks and clocks run alongside the main dialogue, with an optional second language shown under each line.
- Sections can set their own base language; the preview keeps the primary and secondary languages you picked.
- Project tag checks: a `ktory.tags.json` in the workspace declares the tags your game handles, and undeclared tags or wrong parameters are reported as you type. Add `@tagCheck: off` to skip a file.
- Several built-in tags accept their main argument without a name, for example `.wait(2)`.
- The bundled sample is now the original short story "The Last Ferry"; it no longer ships music or portraits.
- When a story ends, the preview clears the stage and offers a restart.
- Fix: background music in the preview no longer loops unless the script asks for it.

## 0.2.2

- Add inline and multiline literal text with variable-length single-quote fences, including localized variants and literal markup in the offline preview.
- Keep raw text out of decorator highlighting and locale suggestions; report unclosed fences at their opening position.
- Fix prose dots such as `....wait` being highlighted as decorators and an undefined variable in preview action routing.

## 0.2.1

- Fix linter initialization failure on Windows where local paths caused `@vscode/proxy-agent` to throw `InvalidArgumentError` due to missing `file://` protocol.

## 0.2.0

- Graduate extension from pre-release to stable channel.
- Add integrated offline linter check powered directly by the Core parser and validator via headless WebAssembly, requiring zero external .NET SDK dependencies.
- Report syntax errors and fatal semantic errors (invalid control flow, unresolved targets, option jump conflicts, forbidden markdown, dangling decorators) as real-time in-editor **Errors**.
- Introduce narrative script static quality analysis reporting **Warnings**.
- Native VS Code Problems panel integration with inline squiggles, diagnostic codes, and immediate recovery on edit.

## 0.1.3

- Synchronize offline WASM reader runtime and asset bundles for the VS Code preview.
- Update sample script character declaration naming conventions.

## 0.1.2

- Support multi-language UI in the VS Code extension for English, Simplified Chinese, and Japanese (`en`, `zh-cn`, `ja`).
- Decouple extension UI language from script dialogue language: UI language is strictly controlled via `ktory.preview.uiLanguage`, while dialogue language is switched in the preview toolbar.
- Streamline preview toolbar: remove entry section selector to default to the story start, and remove redundant version/disclaimer text.
- Rebuild toolbar layout: filename badge with dirty status indicator on the far left, script language dropdown on the left, and reload button on the right.
- Redesign toolbar visual styling with modern translucent capsule containers, vector icons, hover transitions, and VS Code theme integration.
- Add multilingual README documentation (`README.zh-CN.md` and `README.ja.md`).

## 0.1.1

- Support file-scoped speaker default decorators and whole-group per-dialogue overrides through the shared core.
- Unify portal, landing page, Reader and VS Code highlighting; distinguish file settings, speaker declarations, speaker identities, locales, anchors and decorators.
- Highlight anonymous `#` anchors and keep dots inside quoted filenames as strings.
- Add offline syntax highlighting to the Reader source editor.
- Add `package:patch` for local patch version increments after successful VSIX generation.


## 0.1.0 (Pre-release)

- Package the existing TextMate grammar as a VS Code language contribution; fix indented locale headers being mistaken for speakers.
- Add an offline WebAssembly Reader panel using the shared Ktory C# core and frontend.
- Read unsaved editor buffers, select entry sections, switch languages, reload explicitly and report positioned parse errors.
- Preserve choice boundaries and session isolation; reject executable/resource-loading HTML in editor previews.
- Adapt the preview toolbar to narrow panels and switch languages with one dropdown.
- Highlight speaker declarations with explicit IDs, including `@speaker alice:`.
- Publish under the `ktory` publisher with extension ID `ktory.ktory`.
- Include a proprietary license permitting commercial use of the extension while restricting modification and redistribution of the extension itself.
