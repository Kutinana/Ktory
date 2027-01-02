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

## Inline pauses, styles, and ruby

```ktory
Phosphorescence: <.wait(0.3)>Look. <.b>It's phosphorescence.</.b>
  @ja: ほら。<.wait(0.2)> <.b><.ruby("りんこう")>燐光</.ruby>だ。</.b>
```

| Syntax | Effect |
| --- | --- |
| `<.wait(0.3)>` or `<.wait(seconds=0.3)>` | Pauses here for a required finite, nonnegative number of seconds |
| `<.b>text</.b>` | Bold, also spelled `strong` |
| `<.i>text</.i>` | Italic, also spelled `em` |
| `<.s>text</.s>` | Strikethrough, also spelled `del` or `delete` |
| `<.ruby("りんこう")>燐光</.ruby>` | Adds a reading to the enclosed text |

A pause at the start delays the first character. Consecutive pauses run in source order. A final pause produces a suggestion to use a line-end `.wait(...)`. Use `<.wait(0)>` to suppress any automatic punctuation delay at that point. A permitted fast-forward skips remaining inline pauses. Reading estimates for bare line-end `.wait` and `#AUTO.wait` include all inline waits in the primary dialogue.

Close paired tags in reverse order of opening. Both ends must use the same tag name, ignoring case. Unknown tags, missing pause lengths, invalid arguments, and unmatched or crossed closes produce errors. Dialogue, translations, option labels, and speaker display names use the same syntax. Each language can mark up its text independently.

Use `\<.wait>` or a literal fence to show the tag as text. A lone `*` can appear directly in dialogue. A pair such as `*text*` is recognized as legacy formatting and reported as an error. Write `\*text\*` to display the asterisks literally. Native tags such as `<color=red>` pass through for the host to interpret. The linter offers edits for recognized legacy formatting.

Command-line migration requires a checkout of the Ktory repository and a Rust toolchain. Run the command for your system from the repository root to preview the conversion. Add `--write` before the filename to update the file.

- On macOS or Linux, run `sh scripts/migrate-ktory-syntax.sh story.ktr`.
- In Windows PowerShell, run `.\scripts\migrate-ktory-syntax.ps1 story.ktr`.

In VS Code, open the script and select **Rewrite all legacy Ktory syntax** from the Quick Fix menu on a legacy syntax diagnostic. This updates the current file without a Rust installation. [Multilingual example script](https://github.com/Kutinana/Ktory/blob/main/samples/inline-conditions.ktr)

## Literal fragments and blocks

Wrap literal text in three or more ASCII single quotes, inline or across multiple lines:

```ktory
Alice: Write '''.wait''' here; <.b>bold</.b> outside still works. .wait(seconds=1)
Alice:
  @en: '''
    .wait
    // This is text too
    <.b>These tags stay literal</.b>
  '''
  @zh: 正文包含'''.wait'''。
  .next(seconds=1)
: ''''Display ''' without an escape''''
```

Inside a fence, decorators, comments, locale labels, control flow, native markup, and backslash escapes are all literal. Decorators outside belong to the whole beat. A multiline block is still one beat, and each locale can mix formatted and literal fragments independently.

Opening and closing fences must have exactly the same number of quotes, at least three. Other quote-run lengths inside are text, with no nesting. Choose a fence longer than any quote run in its content. To display only `'''`, place it on its own line inside a four-quote block so content does not merge with delimiters. Curly quotes are always ordinary text.

Inline fragments preserve their internal whitespace. A block starting with a newline removes the opening/closing layout lines and common body indentation, preserving relative indentation, interior blank lines and trailing spaces. Tabs count as two columns. An unclosed fence stops loading and reports its opening line and column.

Read each resolved locale’s `Segments` in order. Render `IsLiteral=true` with plain text and preserve its whitespace. Map paired tags to host formatting, and delay the next characters at a pause. If there are no segments, use `Content` directly.

## Parameterized values

> Available in local development builds only. This feature has not shipped.

Put a value’s own settings in parentheses after its name. Here a project-defined `.cue` tag accepts a point and a transform on the same line.

```ktory
#.cue(point(12, 24), transform=scale(from=1, to=1.2))
#.cue("point(12, 24)")
```

`point(12, 24)` counts as one positional argument. `from` and `to` belong to `scale`. Quoting `"point(12, 24)"` keeps it a string. Ktory delivers the structured values to the `.cue` handler without dispatching any inner names as tags.

Only one level of scalar arguments is allowed. Named arguments must be unique within each list. `point()` carries an empty list, while `point` is a string. In `ktory.tags.json`, use `parameterized` to require a structured value or `any` to also allow scalars.

## Declare project tags

Place `ktory.tags.json` in your VS Code workspace folder or Unity project. The project root is a convenient location. The Unity Minimal UI sample includes its own declaration file. Web Reader bundles Stage Standard v1 declarations. It checks names, types, required arguments and positional arguments. The stage checks ranges and resources during playback. List the tags your project handles and their parameters under `tags`. For example, `{"tags":{"shake":{}}}` declares a `.shake` tag with no parameters.

Declarations apply to the whole project. If there are multiple files, Ktory merges them and shows a warning. A declaration file enables warnings for undeclared tags and arguments that do not match the declaration. Without one, undeclared tags produce no warnings. To turn off tag checking for one script, add `@tagCheck: off` at the top.

## Sample tags in Unity Minimal UI

The table describes Unity Minimal UI. Web Reader follows Stage Standard v1. It loops music by default and supports a `center` portrait slot alongside `left` and `right`. The default slot is `left`. Your project can define its own effects.

| Tag | Parameters and behavior |
| --- | --- |
| `.playBgm(track, volume=0.8, loop=false)` | `track` is required and can be passed by position or by name. Playing the same track resumes it from its paused position and applies the new volume and loop settings. |
| `.setBgmVolume(volume, seconds=0)` | `volume` is required and can be passed by position or by name. The volume changes immediately when `seconds` is omitted. |
| `.pauseBgm()` | Pauses playback and preserves `music.position`. |
| `.stopBgm(seconds)` | Fades out and stops. Pass `seconds` by position or by name, or omit it to stop immediately. After stopping, `music.position` has no value. |
| `.portrait(id, side)` | `id` is required. Both arguments can be named. `side` is `left` or `right` and defaults to `defaultSlot` in Unity. Use `id=none` to hide the selected side. |

Volume ranges from 0 to 1, durations use seconds, and `loop` is a boolean. Invalid arguments produce a warning with the script line in the Unity Editor log, and the story continues.

Dialogue, narration, and empty input anchors recalculate both slots from the effective portrait tags, including speaker defaults. An omitted side is hidden. Directives with `.portrait` apply the same rule. Other directives keep the current portraits. The Unity template's portrait slots serve Main.
