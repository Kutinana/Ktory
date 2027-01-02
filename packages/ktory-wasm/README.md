# ktory-wasm

Run Ktory `.ktr` dialogue, choices, localized text and clock gates in a browser, Node.js, Electron or a Web game engine. The package ships an ES module, TypeScript declarations and the compiled Rust core. Installation requires no Rust toolchain or runtime dependencies.

```sh
npm install ktory-wasm
```

```js
import { createKtoryWasm } from 'ktory-wasm';

const runtime = await createKtoryWasm();
const session = runtime.createSession();
try {
  const menu = await session.start('#choice\n  + [Open the door]\n    : Welcome!');
  const open = menu.choice.options.find(option => option.canSelect);
  const first = await session.choice(open.id, menu.presentationId, menu.sessionId);
  console.log(first.payload.content); // Welcome!
} finally {
  session.dispose();
}
```

## Run the examples

From the project where you installed the package, run `node node_modules/ktory-wasm/examples/node.mjs`. For the browser example run `python3 -m http.server 8000 --bind 127.0.0.1` from the same directory, then open [the local example](http://127.0.0.1:8000/node_modules/ktory-wasm/examples/browser.html). Click **Continue** to advance. Its import map points at the installed browser entry.

The browser entry fetches the sibling `ktory_wasm.wasm`. When serving static files, keep `index.js`, `ktory-wasm.js` and `ktory_wasm.wasm` together. Bundlers can also emit the exported `ktory-wasm/ktory_wasm.wasm` asset and pass its URL to `createKtoryWasm(url)`. The Node ESM entry reads the installed binary from disk. Both entries accept bytes (`Uint8Array`, including a Node `Buffer`, or `ArrayBuffer`), or an HTTP(S) URL. The Node entry also accepts a `file:` URL object. In Electron use the browser entry for a sandboxed renderer and the Node entry in the main process.

## Sessions

Create one runtime and call `createSession()` for each story instance. Session operations return promises. `start(script, primaryLocale?, entryBlock?, secondaryLocale?, conditionMode?)` starts or replaces the story. With the default `0` (`AskHost`), a condition chain or a menu with unknown expressions returns `WaitingForEvaluation` and one batch of `evaluationRequests`. Answer the whole batch with `provideEvaluations(sessionId, { [requestId]: true })`. **Condition evaluation must not mutate game state.** The batch can include expressions that the story never uses. Mode `1` accepts unknown conditions for previews and mode `2` treats them as false.

- `step(presentationId, sessionId)`, `choice(optionId, presentationId, sessionId)` and `break(presentationId, sessionId)` take the identity captured when the input was offered. Keep both values with a queued event. A stale input leaves the story in place and records diagnostic kind `512`. Submitting a choice already reaches the first beat in the branch.
- Read `payload` for the current Main beat, `choice.options` for a menu, and `outputEvents` for new outputs from all tracks in delivery order. Event kinds `0` through `4` mean content, language refresh, track end, session end and snapshot restore. `recentTags`, `recentLaneTags` and `diagnostics` are rolling histories. Use `payload.text.primary` and `.secondary` for content, actual language and optional inline `segments`. Call `setLanguage` or `setSecondaryLanguage` to refresh active presentations.
- Omit the primary locale at startup or call `setLanguage(null)` to follow each section’s settings. The session’s `requestedLanguage` reports the host preference or the entry file’s default and can be `null`. Read the language fields on each piece of text for the effective request and actual language. Without a baseline, untagged text has `actualLanguage: null` even when a speaker name has a known language.
- Hosts driving playback with `step` can call `advanceClocks(deltaSeconds, sessionId, sourcePositions?)` once per elapsed interval or `reportClockPosition(sourceName, position, sessionId)` for an external sample. Source positions are numeric values keyed by source name, with `null` for an unavailable sample. Read `pendingClockGates` for the threshold and `clockResetRequests` for external resets.
- `exportSnapshot()` returns an opaque `snapshot` string for active story states, including pending condition evaluation. On a session with the target script loaded, `restoreSnapshot(snapshot)` returns a fresh `sessionId`, `scriptChanged`, restored outputs and any pending evaluation requests. Store game state, media positions and presentation timing in the host save.
- Before a successful start, ordinary input returns `{}`. A script load failure clears the previous story. `dispose()` releases the session and can be called repeatedly. Use a new session after disposal.

The JavaScript client exposes a full observation after each command. Accessing `visitedItems` or `retainedPresentations` materializes that turn's list. A playback loop can read `status`, `presentationId` and its next input directly. The client and module negotiate incremental replies and a raw UTF-8 startup path.

By default, `createSession()` (or `createSession({ frozenViews: false })`) returns mutable, isolated snapshots: cached fields and rolling histories are deep-copied on access so callers can mutate returned objects and arrays (such as `state.recentTags.splice(0)` or `state.clocks.splice(0)`) without affecting other turns. Pass `createSession({ frozenViews: true })` to opt into zero-clone view reuse for high-frequency loops. In frozen mode, cached fields and their nested objects and arrays are deeply frozen (`Object.freeze`) and reused by reference across unchanged turns: `payload` (including `text`, `speakerName`, `segments`, `tags`, `autoPolicy`), `choice` (including `tags`, `options`, and each option's `text` and `tags`), `activePresentations` and `retainedPresentations` (including each lane wrapper, `token`, `autoPolicy`, `timing`, `payload`, and `choice`), `autoPolicy`, `clocks`, `pendingClockGates`, `evaluationRequests`, `recentTags`, `recentLaneTags` (including `tags` and `currentPayload`), `diagnostics`, and `visitedItems`. Per-turn event and timing fields (`outputEvents`, `deliveryEvents`, `clockResetRequests`, `presentationEvents`, and top-level `timing`) are still freshly created for each reply.

When the last renderer of a passage hides it, call `releaseOutput(presentationId, sessionId)` with that passage's token. A track can finish while its last line is still visible. A session with multiple renderers should acknowledge the passage after all of them finish displaying it. Use `observe()` to obtain a full observation on reconnection.

An editor can call `refreshDialogue(source)` on a running session. Editing the wording of one dialogue beat with the same structure refreshes its presentation and keeps the current position, clocks, languages and choices. A structurally incompatible edit returns `null`, and a parse failure rejects the promise. Editors can then call `start` to load the revised source. Hosts that supply older WASM binaries can check for these optional methods at runtime.

## Multi-file projects

Call `startProject(files, entryPath?, primaryLocale?, entryBlock?, secondaryLocale?, conditionMode?)` with a map from project-relative `.ktr` paths to script text. The runtime resolves transfers and auxiliary tracks across the supplied files. The optional `_project.ktr` provides shared declarations and a default entry. Project outputs carry `filePath` alongside their line number.

```js
const files = {
  'main.ktr': '=> chapters/shop.ktr#market\n: Back from the market.',
  'chapters/shop.ktr': '=== market ===\n  : Welcome!\n  -> return',
};
const first = await session.startProject(files, 'main.ktr');
console.log(first.payload.filePath, first.payload.content); // chapters/shop.ktr Welcome!
```

`runtime.inspectProject(files, currentPath)` returns source diagnostics, sections, and definition locations for editors. To restore a project snapshot, load its project and entry before calling `restoreSnapshot`.

### Ordered effects (0.4.0+)

Use the JS client and WASM from the same build. For each reply, consume `deliveryEvents` once in array order. An `outputIndex` references this reply’s `outputEvents` and carries the tags dispatched with that output. A `contextIndex` points to that same output for tags delivered before a clock reset or an intervening playhead. Apply its tags in place and wait for `outputIndex` to show the text. A standalone group has `lineNumber`, `isMain` and `tags`. A `clockResetIndex` references this reply’s `clockResetRequests`. Language refreshes and snapshot restoration can update the display without replaying effects. Use `recentTags` and `recentLaneTags` only for diagnostics. Older releases may lack this event stream.

## Presentation timing

Start rendering a new beat from `outputEvents` and capture its token. Call `printed(presentationId, sessionId)` when the full text is visible. An instant renderer can call it immediately. Report clicks or spacebar presses with `click(presentationId, sessionId)`, and call `tick(deltaSeconds, sessionId, sourcePositions?)` once per frame or timer interval. `tick` advances story clocks over the same interval.

Process each turn's `presentationEvents` in order. Reveal the full text on `fastForward` and hide the matching display on `hide`, then acknowledge the hidden output with `releaseOutput`. Continue ticking after story completion while `hasPendingDisplayLifetime` is true. Read `timing` on the session (Main) or a lane for phase, countdowns and `canClick`. For host autoplay, call `requestAdvance(presentationId, sessionId)` after printing. The story's minimum hold still applies.

When a language refresh changes the primary display, show the translated line in full. The core preserves fixed timing and the completed fraction of an estimated hold.

```js
import { createKtoryWasm } from 'ktory-wasm';

const session = (await createKtoryWasm()).createSession();
try {
  const first = await session.start(': Hello! .next(2)\n: Welcome aboard.');
  console.log(first.payload.content);
  await session.printed(first.presentationId, first.sessionId);
  const second = await session.tick(2, first.sessionId);
  console.log(second.payload.content);
  await session.printed(second.presentationId, second.sessionId);
} finally {
  session.dispose();
}
```

## Inline text

Host tags can carry a single level of structured data. In `.cue(animation=fade(from=0.5, to=1))`, `tag.namedArgs.animation` is `{ name: "fade", positionalArgs: [], namedArgs: { from: 0.5, to: 1 } }`. Only `cue` is dispatched. Check for an object before reading a parameterized value. Use `type: "parameterized"` in tag declarations to require that shape. Use quotes to keep `"fade()"` as text.

Dialogue, speaker display names, and option labels each carry their own localized values. If `segments` is present, render it in order. A `text` segment carries `content` and `isLiteral`, a `tag` carries `name`, `positionalArgs`, and `namedArgs`, and an `endTag` identifies the closing `name`. Use `isLiteral` to preserve literal text and whitespace, `wait` to pause a typewriter, and `b`, `i`, `s`, and `ruby` to apply styles. The `content` field joins the visible text pieces with their native markup and drops Ktory inline tags.

## Lint and errors

The runtime linter is synchronous. `lint(script)` returns diagnostics, `lintWithDeclarations(script, manifest)` returns `scriptDiagnostics` and `declarationErrors`, and `lintWithProjectDeclarations(script, files)` returns `scriptDiagnostics` and `declarationDiagnostics` with a path for each manifest issue. A manifest can be JSON text or a `{ tags: … }` object. For project lint, supply a map from manifest paths to their JSON text. Each diagnostic has `code`, `message`, numeric `severity` (1 error, 2 warning, 3 information, 4 hint) and source coordinates. Positive line and column numbers are one-based.

Recent WASM builds expose `createLintSession()` for editing a document. Call `reset(script, files?)` with the full text and optional project declaration files, then `editLine(zeroBasedLine, fullReplacementLine)` for a single-line replacement. Both return `{ diagnostics, incremental }`. A compatible dialogue edit rechecks its local group, while edits affecting structure or cross-document analysis trigger a full check. Call `reset` for inserted or deleted lines and declaration refreshes. Dispose the handle when closing the document. Project declaration diagnostics are available through `lintWithProjectDeclarations`.

Catch `KtoryError` and branch on `.code`. Use `.message` for display. Loader failures use `WASM_LOAD`, unexpected execution failures in the module use `WASM_RUNTIME`, and invalid JS argument serialization or project mapping uses `INVALID_ARGUMENT`. Script, session command and snapshot failures use `SESSION`. An operation on a released session uses `DISPOSED`. Ordinary script lint findings are returned as data.

See the [public type declarations](./index.d.ts) for all fields and optional arguments, and the [repository workflow](https://github.com/Kutinana/Ktory/blob/main/docs/ktory-workflow.md) for building and releasing. MIT licensed.
