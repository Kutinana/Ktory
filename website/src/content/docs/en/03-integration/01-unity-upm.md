---
title: Unity UPM Integration
description: Generated Unity package, real core API and existing host integration boundaries
sidebar:
  order: 1
---

> This page follows the [Ktory design principles](/en/01-overview/03-design-principles/), which distinguish current contracts from longer-term goals.

# Unity UPM Integration

The UPM package includes the C# APIs, importers and native Rust plugins. The iOS plugin contains the arm64 device slice.

## Install the generated package

Merge this dependency into `Packages/manifest.json`, retaining existing dependencies:

```json
{
  "dependencies": {
    "com.ktory.unity": "https://github.com/Kutinana/Ktory.git#upm"
  }
}
```

The UPM package includes the C# APIs, importers and native Rust plugins. The iOS plugin contains the arm64 device slice.

## Welcome window

On first install, review the UI template requirements in **Ktory for Unity** and import TMP Essentials if prompted. Place your `.ktr` file under `Assets`. Import **Stage Standard UI** or **Minimal UI** and click **Locate** to find the prefab. Drag it into your scene, assign the file to **Script** on KtoryPlayer and press Play.

Reopen the window from **Window → Ktory → Welcome**. **Check for updates** queries the `upm` branch on GitHub on demand. Git installs compare commits, while local packages compare version numbers only. Checking leaves your dependencies and imported templates untouched.

## Stage Standard v1

Place `StageStandard.prefab` in your scene, assign your script and set **Asset Root** relative to `Resources/`. Configure TMP fonts for the languages you use. Call `SaveStage()` and `RestoreStage(save)` to keep the story, stage and audio positions together.

The released template supports 25 standard tags. The unreleased local build adds [portrait entry, exit and animation presets](/en/02-syntax/05-speaker-defaults/). Music loops by default. Use `.playBgm(theme, loop=false)` to play a track once.

## Core call order

This minimal logging probe demonstrates the real API and submission order inside a host project. It does not implement a dialogue box or portraits and does not replace an existing Unity integration. Assign the `TextAsset` imported from a `.ktr` file in the Inspector.

```csharp
using Ktory.Core.Parser;
using Ktory.Core.Runtime;
using UnityEngine;

public sealed class KtoryCoreProbe : MonoBehaviour
{
    [SerializeField] private TextAsset script;
    private KtorySequencer player;
    public PresentationToken DisplayedToken { get; private set; }

    private void OnEnable()
    {
        player = new KtorySequencer(KtoryParser.Parse(script.text));
        LogTags(player.Start(requestedLocale: "zh"));
        LogCurrent();
    }

    public void AdvanceDisplayedBeat(PresentationToken token)
    {
        LogTags(player.Step(token));
        LogCurrent();
    }

    public void SubmitOption(string optionId, PresentationToken token)
    {
        LogTags(player.SubmitChoice(optionId, token));
        LogCurrent();
    }

    private void OnDisable() => player?.InvalidateSession();

    private static void LogTags(TurnResult turn)
    {
        foreach (var tags in turn.TagDispatches)
            foreach (var tag in tags) Debug.Log($"[Ktory tag] {tag.Name}");
    }

    private void LogCurrent()
    {
        DisplayedToken = player.CurrentPresentationToken;
        if (player.Status == ExecutionStatus.AwaitingChoice)
        {
            foreach (var option in player.CurrentChoice.Options)
                Debug.Log($"{option.Id}: {option.Label} / {option.CanSelect}");
        }
        else if (player.CurrentPayload != null)
            Debug.Log(player.CurrentPayload.Content);
    }
}
```

Retain the full `DisplayedToken` when showing content; option buttons keep that menu token and the option `Id`. Capture the token in a local variable before creating a button callback, rather than rereading a changed property when it runs. `SubmitChoice()` already produces the selected branch's first beat; do not add `Step()` for that same selection. Existing host input code must handle fast-forwarding and external advancement conditions before a normal advance is sent.

Read game state without changing it when the story requests a condition evaluation. [C# evaluation protocol](/en/03-integration/02-standalone-csharp/#conditions-and-game-state)

## Shared presentation timing

A host may use `PresentationController` as follows, or implement the same contracts itself. In this table, `token` is the `presentation.CurrentPresentationToken` captured when creating the display job or queueing input; it includes both session and presentation identity:

| Host action | Controller API |
| --- | --- |
| Bind an existing player | `new PresentationController(player)` |
| Establish state after `Start()` or a valid choice | `SetupForCurrentBeat()`, then read the current output |
| Tick the host clock | `Update(Time.unscaledDeltaTime)` |
| Handle a normal raw click | `HandleUserClick(token)` |
| Report natural typewriter completion | `NotifyPrintingFinished(token)` |
| Redraw after an automatic or click advance | Handle `BeatChanged` and consume the `Turn` from each `TurnCompleted` in order |
| Reveal the current text immediately | Reveal the text identified by the `FastForwardRequested` token. The controller handles printing completion |
| Change the active language | `player.SetLanguage(...)`, then `RefreshLanguage()` and redraw |

Minimum holds and automatic advancement are separate: `.wait` only unlocks input at its end and never queues clicks. `.wait.next` advances automatically afterwards; an AUTO region or host autoplay can also provide that policy. `.wait(seconds=s).next(seconds=t)` starts both timers when printing finishes, regardless of order. Route raw input through `HandleUserClick(token)` rather than bypassing presentation policy with `Step()`. `QueuedAdvance` remains for compatibility and is always `false`.

Each operation returns a `PresentationResult`. Handle its `Deliveries` in order. With the default `AutoStepSequencer == true`, the controller advances the player and the host consumes the returned `TurnResult`. For host-managed advancement, set it to `false`. Accept an `AdvanceRequested` delivery, pass its token to `Step(token)`, and set up the next beat after a successful step. Keep the current timers when a request is stale. Resource and portrait bindings, world state and external gates remain host responsibilities.

Each `Start()` creates a new session identity. Call `InvalidateSession()` before closing, replacing or restarting a player, and cancel old input, subscriptions and asynchronous work. Stale or repeat input produces only background `InputIgnored` diagnostics; an invalid option for the active menu remains an error. Legacy calls without a token or with only a presentation number remain synchronous compatibility APIs without cross-session guarantees. Actual Unity lifecycle behavior still needs validation in Unity.

## Play Mode debugging window

Open **Window → Ktory → Debugging**. Implement `IKtoryDebugTarget` on the existing host, register it with `KtoryDebugRegistry` before starting the real session, and dispose the registration on disable, destruction or session replacement. Reference `Ktory.Unity` from the host asmdef and guard adapter code with `#if UNITY_EDITOR`. Package Manager includes a **Debugging host probe** wiring sample.

The window shows multiple players, nodes and source lines, content and speaker, real controller input gates and AUTO timers, language selection including the script default, normal reveal/advance, legal choices and restart, call stacks, loops and consumed options. Language changes use the host's `SetLanguage`, `RefreshLanguage(false)` and UI refresh path without stepping or replaying tags. Standard timing is available only when the host exposes its real `PresentationController`.

Execution history starts at registration and retains at most 2000 entries across all players, with filters, clear and copy. Opening or closing the window does not change playback. Projects expose animation state, extra input gates and custom AUTO via `InputBlockReason` and optional `IKtoryDebugInfoProvider`; the package does not interpret custom modifiers. There is no forced skip, and the UI, registry and log are excluded from Player builds. See the generated package's `DEBUGGING.md` for wiring and Unity acceptance checks. Core tests do not establish Unity UI or presentation validation.

## Main and auxiliary integration

The single-track examples above demonstrate Main. For multiple playheads, consume `TurnResult.Outputs` in order instead of relying only on CurrentPayload or a final active snapshot: an auxiliary may end immediately after its last output. Retained displays use GetRetainedPresentations/ReleaseOutput, while input targets Main only. wait/next apply to Main; duration never blocks advancement. Standalone # defaults to automatic and empty : to manual. See [execution and clocks](/en/04-architecture/01-discrete-steps/). New-interface validation is in progress; verify installed package versions separately.

## Saving and loading

Call `KtoryPlayer.SaveSnapshot()` and store the returned string in the same save file as your game and presentation state, including inventory, portraits, and music. To load, configure the script on the player, restore your host state, then call `KtoryPlayer.LoadSnapshot(snapshot)`. The player redraws the current line or choices without replaying tags or beat effects. Custom line presenters can check `KtoryLine.IsRestored`.

A return value of `true` means the script changed and the saved positions still resolved. An incompatible format, version, or position raises `KtorySnapshotException`.

Starting with `0.5.0-preview.1`, each successful non-development build archives the story structure in `ProjectSettings/KtoryReleases/`. Keep this directory and the script’s `.meta` file in version control. Later builds generate direct maps from each archived release. The same load call finds the original line after insertions or deletions around it. If the baseline is missing or the line was deleted or cannot be identified uniquely, the player keeps the current session and raises `KtorySnapshotException`. Keep the original save and make changes to host state reversible.
