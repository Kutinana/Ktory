---
title: Speaker default decorators
---

Indent default decorators below a `@speaker` declaration. Each matching dialogue applies these defaults; local decorators replace the entire same-name default group. The next line starts from the defaults again.

```ktory
@speaker alice: zh="爱丽丝" | en="Alice"
  .portrait(normal).emotion(calm).voice(soft)

alice: 默认呈现。
alice: 本句覆盖。 .portrait(happy).emotion(happy)
Alice: 再次使用默认值。
```

Definitions apply within the current file, through every declared alias, regardless of declaration order. They create no beat and do not apply to narration, directives or choice items. Matching dialogue inside a choice branch still receives them.

Names are compared case-insensitively. Replacement is by whole decorator group, not by individual argument; repeated local decorators remain in source order. Unreplaced defaults come first, followed by local decorators. `TextPayload.Tags` already contains the effective list.

Any decorator may be a default, behaving as if written on each line. Existing `.wait/.next/.loop` semantics remain. If your host interprets `.sfx(bell)` as playing a sound once, placing it in the defaults plays it on every matching line. Language refresh does not replay decorators.

The host resolves resource IDs and actions. Web Reader and Unity Minimal UI use the effective `.portrait` tags each sentence, including speaker defaults when there is no local override, and hide any omitted side. In Unity, bind portrait IDs to sprites through a Portrait Set.

An anonymous `#` anchor can be followed directly by decorators: `#.sfx("wind.ogg").wait(seconds=1).next()`. The portal, Reader source editor and VS Code use the same TextMate grammar, though themes may choose different colors.

## Keep speakers on stage

> Requires Ktory 0.7.0 or later.

To keep both characters visible through dialogue and narration, use `.portraitEnter` with speaker IDs on a separate `#` directive. The example assumes the host has portraits named `April` and `June`.

```ktory
@defaultLang: en
@speaker april: en="April"
  .portrait(April, left)
@speaker june: en="June"
  .portrait(June, right)

#.portraitEnter(april, animation=fade(from=0.5, to=1)).portraitEnter(june, animation=slide(from=right))
april: The light’s still on.
: They stopped at the door.
june: I’ll check.
#.portraitExit(june, animation=slide(to=right, seconds=0.4))
#.portraitExit()
```

Entry takes the image and layout from the speaker’s first default `.portrait`. Override them with `id` and `side` on `.portraitEnter`. Available slots are `left`, `center`, and `right`. Narration keeps both characters visible. The game decides how to indicate who is speaking. `.portraitExit(june)` dismisses June, and `.portraitExit()` dismisses everyone who entered this way. If June speaks again after leaving, her default portrait still applies to that line.

Put settings inside `animation`. For `fade`, `from` and `to` are opacities from 0 to 1. For `scale`, they are positive scale factors. For `slide` and `jump`, set `from` on entry or `to` on exit. Choose `left`, `right`, `top`, or `bottom`. `jump` also accepts `height` as a fraction of the screen height. `instant` takes no arguments.

All other presets support `seconds` and `easing` (`linear`, `easeIn`, `easeOut`, or the default `easeInOut`). Portrait entry and exit default to a fade and let the script continue immediately. `.showUi` and `.hideUi` also accept these presets, as in `#.showUi(animation=slide(from=bottom))`. When using a preset, put `seconds` inside it and omit the outer duration.

## Target expressions and motions by speaker (development build)

`.expression(smile)` and `.portraitMotion(nod)` target the speaker of the current line. During narration, write `.expression(shock, april).expression(shock, speaker=june)` to surprise both characters. The second argument identifies a speaker even after they move.

If April’s declaration includes `.expression(smile)`, she enters smiling. Her surprised expression persists through narration and June’s lines. When April speaks again, she returns to her smile unless you give her another expression. To restore it earlier, write `.expression(smile, april)`. The name `default` has no special meaning.
