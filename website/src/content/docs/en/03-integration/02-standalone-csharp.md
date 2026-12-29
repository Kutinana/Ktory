---
title: C# APIs in Unity
description: Shared core API, evaluation extensions and host timing
sidebar:
  order: 2
---

The Unity UPM package ships the `Ktory.Core` managed assembly and the Rust native plugins. The standalone .NET core has been retired. Use `using var` or call `Dispose()` when you finish with a sequencer you create yourself. [Install the Unity package](/en/03-integration/01-unity-upm/)

| Operation | API and result |
| --- | --- |
| Parse | `KtoryParser.Parse(source)` returns `KtoryFile` |
| Create | `new KtorySequencer(file)` |
| Start | `Start(requestedLocale: "en")` executes to the first output |
| Advance a normal beat | `Step(token)` |
| Submit the active menu | `SubmitChoice(option.Id, token)` already executes to the branch's first output |
| Switch language | `SetLanguage("en", token)`, then reread the current payload or menu |
| Read output | `Status`, `CurrentPayload`, `CurrentChoice` |
| Receive presentation cues | `TurnResult.TagDispatches` |

## Conditions and game state

Use `SetVariable(name, value)` for known boolean variables. The default `AskHost` mode places the session in `WaitingForEvaluation` and returns one batch in `EvaluationRequests` for a condition chain or a menu, including its nested option conditions. Submit all answers together with `ProvideEvaluations(sessionId, answers)`. Standalone preview uses `TreatUnknownAsTrue`. Select `TreatUnknownAsFalse` for a warning and a false result.

**Condition evaluation must not mutate game state.** A batch can include conditions the story never uses. Read the same game state for all answers. Keep actions such as consuming items, advancing quests, or rolling dice outside evaluation.

## Timing and input

A raw click, a timer completion and a core advance are distinct operations. `.next`, `.wait` and `.skippable` require presentation timing support. See the [presentation timing table](/en/03-integration/01-unity-upm/#shared-presentation-timing) for the supplied `PresentationController`; its API has no Unity dependency.

Dialogue, speaker names and options carry optional `Segments` for each output language. Text segments carry a literal flag, tag segments carry names and arguments, and closing segments identify the tag by name. Unity Minimal UI displays ruby readings in parentheses as superscript.

Capture `var token = player.CurrentPresentationToken` when displaying content or scheduling work, and retain that full token in asynchronous callbacks. Every Start creates a new session. Before closing or replacing a player, call `InvalidateSession()` and clean up host callbacks. Stale or repeat submissions produce only background `InputIgnored` diagnostics; an invalid option for the current menu remains an error. Legacy calls without a token or with only `PresentationId` are for synchronous compatibility and do not guarantee cross-session isolation. Tokens are not permanent content IDs or save data.

The homepage and [online Reader](https://reader.ktory.ink) run the Rust core through the shared JavaScript API. Edit the homepage script to inspect diagnostics, advance beats and try branches.


`SetLanguage(locale, token)` changes a session preference: it accepts an earlier beat or natural completion within the same valid session, while rejecting requests from an old session.

## Main and auxiliary integration

The single-track examples above demonstrate Main. For multiple playheads, consume `TurnResult.Outputs` in order instead of relying only on CurrentPayload or a final active snapshot: an auxiliary may end immediately after its last output. Retained displays use GetRetainedPresentations/ReleaseOutput, while input targets Main only. wait/next apply to Main; duration never blocks advancement. Standalone # defaults to automatic and empty : to manual. See [execution and clocks](/en/04-architecture/01-discrete-steps/). New-interface validation is in progress; verify installed package versions separately.

## Saving and loading

After a beat has been delivered, while a choice is pending, or while a condition batch is awaiting answers, call `sequencer.ExportSnapshot()`. Store the returned string in the same save file as your game and presentation state. When loading, set up the script, host state, boolean variables, and language preferences. Call `sequencer.RestoreSnapshot(snapshot)` and redraw dialogue or choices from the `SnapshotRestored` outputs in the returned `Turn.Outputs`. Tags are never replayed, and subsequent inputs use tokens from the restored session. If the restored session is awaiting condition answers, answer the pending requests using the new session ID.

The result’s `ScriptChanged` flag means the script changed and the saved positions still resolved. An incompatible format, version, or position raises `KtorySnapshotException`.

The low-level `RestoreSnapshot` method uses v1 structural paths. Inserting a line of the same type can make an old path point to a different line. Starting with `0.5.0-preview.1`, custom hosts can archive `ExportReleaseBaseline()` at release time, call `BuildSnapshotMigration(oldBaseline)` on the new version, and load with `RestoreReleaseSnapshot(snapshot, migration)`. A changed script requires a matching map. The Unity package handles these steps for games using `KtoryPlayer`.
