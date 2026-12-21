---
title: VS Code highlighting and preview
description: Install the VSIX and read the current Ktory document offline inside the editor
sidebar:
  order: 3
---

This page follows the [Ktory design principles](/en/01-overview/03-design-principles/). The extension shares the Rust Wasm module and frontend with the standalone Reader.

## Install and open

Use VS Code 1.97 or newer. Run **Extensions: Install from VSIX…**, then select the built `ktory-vscode-<version>.vsix`. Open a `.ktr` or `.ktory` file and click the preview icon in the editor title, or run **Ktory: Open Preview to the Side**.

The VSIX bundles the Rust WebAssembly core. Reading needs no .NET installation, Unity, local server or online Reader. A local VSIX build does not imply a Marketplace release.

## Write and read

- Click the reading area or press Space/Enter to reveal and advance; use choice buttons or number keys to select a branch.
- Select an entry section or change the script language. **Auto** follows each section’s settings. Reloading or restarting playback keeps your choice. Closing and reopening the preview restores **Auto**.
- After editing, use **Reload** or **Ktory: Reload Preview from Editor**. A wording change or an edit to an existing translation on a single beat updates the current branch with its clocks intact. Changes to choices, tags or structure start a new session from the entry. Both paths include unsaved edits.
- Typing does not automatically restart reading. The panel indicates when its snapshot is outdated. RESTART replays the loaded snapshot.
- Errors with source positions appear in the panel and Problems list; editing clears stale diagnostics.

The preview uses the shared Reader’s typewriter to apply inline pauses, basic styles, and ruby. It treats unknown external conditions as true and takes the first matching branch in a chain. It skips unknown presentation handlers. Editor previews strip executable HTML, resource-loading elements, and arbitrary HTML attributes.

## Development and distribution

From `src/Ktory.VSCode`, run `pnpm install --frozen-lockfile`, `pnpm build`, `pnpm test`, `pnpm test:integration` and `pnpm package`. Building requires Node.js 20+, pnpm 10 and the Rust toolchain. Run `rustup toolchain install` at the repository root before building.

The extension maintains the single TextMate grammar, imported directly by the portal. Generated `reader/` assets and VSIX files are not separate source trees. See the [extension README](https://github.com/Kutinana/Ktory/blob/main/src/Ktory.VSCode/README.md) for details.
