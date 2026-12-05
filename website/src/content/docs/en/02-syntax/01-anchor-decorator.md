---
title: Anchor & Decorator System
description: Ktory's core syntax philosophy and execution beat model
sidebar:
  order: 1
---

Anchors declare executable beats or options; decorators carry parameters. This page follows the contract confirmed on 2026-10-22. Implementation and validation are in progress, so installed versions may differ.

## Nodes and advancement

| Syntax | Structure | Default behavior |
| --- | --- | --- |
| `Speaker: Line` / `: Narration` / `Narration` | TextStep | Main waits for valid input |
| Empty `:` / `: .effect()` | TextStep | Ends the previous statement on this playhead, dispatches tags, then waits; persistent BGM is unaffected |
| `#` / `#.effect()` / `#do` without children | DirectiveStep | Standalone directives advance automatically |
| `#choice` with indented `*` / `+` | ContainerStep | Main choice; auxiliaries skip the entire container |

Narration may omit the leading colon: a line with no `:` or `：` that does not start with syntax such as `#`, `*`, `+`, `->`, `=>`, `===`, `.`, `[@`, `@` or `//` is narration. Narration that contains a colon must keep the `: ` prefix; otherwise the text before the colon becomes the speaker, so `He said: hello` is dialogue spoken by "He said".

Indentation still distinguishes a container from a directive; not every # is automatic. Sections and [playhead roles](/en/04-architecture/01-discrete-steps/) are separate. Old `#parallel/#lane` requires explicit migration.

```ktory
Alice: That's unbelievable... .next(seconds=0.5)
#.sfx("door")
: .camera_shake(0.5)
#.wait(seconds=3)
```

All built-ins accept their full named form. The following tags also let you pass arguments in the order shown below.

| Shorthand | Parameter |
| --- | --- |
| `.wait(2)`, `.next(1)`, `.duration(3)` | `seconds` |
| `.skippable(false)`, `.skippable(false, 2)` | `enabled`, then optional `seconds` |
| `.loop(2)` | `count` |
| `.at(3, clock="song")` | `value` |
| `.track("Lyrics", name="lyric")` | `source` |
| `.stopTrack("lyric")`, `.awaitTrack("lyric")`, `.defaultClock("song")`, `.resetClock("song")` | `name` |

For example, `.at(3, clock="song")` is equivalent to `.at(value=3, clock="song")`. Supply each parameter once. `.wait(2, seconds=3)` is an error. `.clock(name="song")` uses named arguments. Host tags such as `.playBgm("main", volume=0.6)` follow the host's own argument rules.

The first positional argument to `.skippable` must be a boolean. With `.skippable(false)`, fast-forward stays locked until the line finishes printing. Both `.skippable(false, 2)` and `.skippable(false, seconds=2)` lock it for the first two seconds. `seconds` must be a finite, non-negative number and only takes effect when `enabled=false`. Writing `.skippable(2)` alone is an error.

`.tag` equals `.tag()`; explicit zero differs from omission. Optional arguments may remain omitted. Bare wait estimates reading time from primary text; bare next means zero seconds. A decorator without a preceding anchor in its block is still a located parse error and cannot attach across a section or branch boundary.

## Main presentation timing

wait and next start together when text finishes displaying; textless beats start on entry. wait is a minimum hold, not an automatic policy. next schedules automatic advancement, and the combined time is max. `.wait(seconds=2).next(seconds=5)` allows input after two seconds and advances automatically at five. `.wait(seconds=5).next(seconds=2)` advances at five. Manual clicks rejected by wait or skippable are discarded, not queued.

Standalone # already defaults to automatic, so `#.wait(seconds=3)` continues after three seconds; `: .wait(seconds=3)` then waits for a fresh click. An allowed click during typing only reveals text. Main AUTO still respects the minimum hold.

duration starts with wait but never blocks advance. An accepted advance may enter the next statement early; entering it withdraws the previous statement on that playhead even if its display destination changes. Empty : also ends the previous display. While waiting at the next at gate, or after EOF/stop, the previous display may finish its own lifetime. Display expiry does not advance Main; wait does not hide text.

Auxiliaries continue directly to at/Core boundaries, unaffected by wait/next/AUTO or reading estimates. Their duration remains purely visual. Old duration/fade callbacks may affect old content only, never its replacement.

## Inline formatting

Supported forms include `*italic*`, `**bold**`, `~~strikethrough~~` and `[desk]{pronunciation}`. Desugaring currently produces tag strings such as `<ruby="pronunciation">desk</ruby>`, not a separate structured Ruby object. Native tags pass through; the renderer determines whether it supports them.

Escape reserved characters with a backslash when they should appear literally. Do not use Markdown headings, lists or code fences as dialogue structure. Rich-text presentation must be checked separately in Web and Unity renderers.

## Literal fragments and blocks

Wrap literal text in three or more ASCII single quotes, inline or across multiple lines:

```ktory
Alice: Write '''.wait''' here; **bold** outside still works. .wait(seconds=1)
Alice:
  @en: '''
    .wait
    // This is text too
    <b>**This stays literal**</b>
  '''
  @zh: 正文包含'''.wait'''。
  .next(seconds=1)
: ''''Display ''' without an escape''''
```

Inside a fence, decorators, comments, locale labels, control flow, Markdown, Ruby, native markup and backslash escapes are all literal. Decorators outside belong to the whole beat. A multiline block is still one beat, and each locale can mix formatted and literal fragments independently.

Opening and closing fences must have exactly the same number of quotes, at least three. Other quote-run lengths inside are text, with no nesting. Choose a fence longer than any quote run in its content. To display only `'''`, place it on its own line inside a four-quote block so content does not merge with delimiters. Curly quotes are always ordinary text.

Inline fragments preserve their internal whitespace. A block starting with a newline removes the opening/closing layout lines and common body indentation, preserving relative indentation, interior blank lines and trailing spaces. Tabs count as two columns. An unclosed fence stops loading and reports its opening line and column.

Hosts use each resolved locale's `Segments`, when present: render `IsLiteral=true` as text with whitespace preserved, and other pieces with the existing rich-text handling. Reinterpreting the combined `Content` as markup loses this distinction. The shared Reader supports these fragments; other hosts must implement their own rendering.

## Declare project tags

Place `ktory.tags.json` in your VS Code workspace folder or Unity project. The project root is a convenient location. The Unity Minimal UI sample includes a declaration file, and Web Reader uses its own bundled example list. List the tags your project handles and their parameters under `tags`. For example, `{"tags":{"shake":{}}}` declares a `.shake` tag with no parameters.

Declarations apply to the whole project. If there are multiple files, Ktory merges them and shows a warning. A declaration file enables warnings for undeclared tags and arguments that do not match the declaration. Without one, undeclared tags produce no warnings. To turn off tag checking for one script, add `@tagCheck: off` at the top.

## Sample tags in Web Reader and Unity Minimal UI

These tags are conventions of the two samples, not Ktory syntax. Your project can define its own portrait, avatar, music and other tags with whatever names and arguments fit the game; only reserved tags such as `.wait` and `.at` are executed by Ktory.

| Tag | Parameters and behavior |
| --- | --- |
| `.playBgm(track, volume=0.8, loop=false)` | `track` is required and can be passed by position or by name. Playing the same track resumes it from its paused position and applies the new volume and loop settings. |
| `.setBgmVolume(volume, seconds=0)` | `volume` is required and can be passed by position or by name. The volume changes immediately when `seconds` is omitted. |
| `.pauseBgm()` | Pauses playback and preserves `music.position`. |
| `.stopBgm(seconds)` | Fades out and stops. Pass `seconds` by position or by name, or omit it to stop immediately. After stopping, `music.position` has no value. |
| `.portrait(id, side)` | `id` is required. Both arguments can be named. `side` is `left` or `right` and defaults to left in Web Reader or to `defaultSlot` in Unity. Use `id=none` to hide the selected side. |

Volume ranges from 0 to 1, durations use seconds, and `loop` is a boolean. Invalid arguments produce a warning with the script line in the Reader console or Unity Editor log, and the story continues.

Dialogue, narration, and empty input anchors recalculate both slots from the effective portrait tags, including speaker defaults. An omitted side is hidden. Directives with `.portrait` apply the same rule. Other directives keep the current portraits. The Unity template's portrait slots serve Main.
