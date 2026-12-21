---
title: Localization
description: Native single-file multilingual variants and side-effect-free runtime hot reloading
sidebar:
  order: 4
---

This section introduces how to implement single-file multilingual authoring in Ktory.

## Single-file Localization

Use `@locale:` to label translations of dialogue and choice labels. Untagged text belongs to the section’s baseline language when one is set.

You can leave the source language unspecified. Try this scene without `@defaultLang`.

```ktory
@speaker saki: en=Sakiko | zh=丰川 祥子

saki: Good morning.
  @zh: 早上好。
```

With no primary request or baseline, the reader shows `Sakiko` and `Good morning.`. The first available name is tagged `en`. The untagged line takes priority over its translation and has `actualLanguage: null`. Choose `zh` to see `丰川 祥子` and `早上好。`. Select **Auto** to return to the original.

Once you know the source language, set the baseline with `@defaultLang`. The following scene uses English as the baseline and provides translations for both dialogue and choices.

```ktory
@defaultLang: en

Alice:
  @zh: 你好，旅行者。
  @en: Hello, traveler.
  @ja: こんにちは、旅人さん。
  .expression(smile)

#choice
  * [@zh: "继续"]
    [@en: "Continue"]
    [@ja: "続ける"]
    Alice: Let's set sail.
```

## Character Names and Aliases

Character names appear frequently throughout scripts. Therefore, Ktory provides a specialized syntax for defining character names and their translations.

The `@speaker` declaration defines character names, translations, and aliases, and is case-sensitive. Names and aliases are file-wide. Each line resolves the display name using its own section’s settings. Aliases are optional; they are never treated as output languages and can only be used as invocation inputs.

Using the bundled story *Phosphorescence* as an example, any of 磷光, 燐光, or Phosphorescence identifies the same speaker when the declaration omits an alias.

```ktory
@speaker: zh="磷光" | ja="燐光" | en="Phosphorescence"

磷光:
  @zh: 不是，你尝尝就知道了。
  @ja: 違うって、食べてみれば分かるよ。
  @en: No, no. Just try it and you'll see.
```

To define an alias, simply add the alias followed by a colon after `@speaker`. However, declarations such as `@speaker alice:` that lack any non-empty display names will report the line number and halt loading.

```ktory
@speaker phos: zh="磷光" | ja="燐光" | en="Phosphorescence"
  .portrait(phos, right)
@speaker hakumei: zh="薄明" | ja="薄明" | en="Hakumei"
  .portrait(hakumei, left)

phos: 不是，你尝尝就知道了。  // Call the speaker by their alias
```

This syntax also supports defining default decorators used when presenting the character.


## Section languages and fixed primary or secondary output

- `@defaultLang: <locale>` sets the source baseline for untagged text and translation fallback.
- `@primaryLang: <locale>` fixes the primary output language.
- `@secondaryLang: <locale|off>` fixes the secondary output language. Use `off` to show only primary output.

Declaration names and `off` are case-insensitive. Use either `:` or `=`. Put declarations in the file header alongside `@tagCheck`, or indent them immediately after `=== Section ===` before any section content. Other positions produce an error with a line and column. The `root` section uses the file header settings. Named sections inherit each omitted setting from the header. Project files can inherit settings from `_project.ktr`. If the section, file and project all omit `@defaultLang`, the baseline stays `null`. Adding translations or speaker names leaves it unchanged.

```ktory
@defaultLang: ja
: 本文
  @zh: 正文
  @en: Prose

=== Lyrics ===
  @defaultLang: en
  @primaryLang: en
  : English lyrics
    @ja: 歌詞
    @zh: 歌词
```

Dialogue, speaker names, and choice labels resolve using their source section on either playhead. A host override supplies both output locales for its section and has highest priority. For other sections, apply these rules.

1. Primary takes the section’s fixed primary language if set, then the global primary preference. With a null global preference, a section without a fixed primary follows its baseline. Without a baseline, the section’s effective primary request is also `null`.
2. Secondary takes the fixed secondary language if set, with `off` disabling it. When only primary is fixed, use the first nonempty locale among the global primary and global secondary, in that order, that differs from the fixed primary. If neither qualifies, omit secondary output. When neither position is fixed, use global secondary. Locale comparisons are case-insensitive.

| Global primary / secondary | Lyrics primary / secondary | Prose primary / secondary |
| --- | --- | --- |
| zh / en | en / zh | zh / en |
| ja / off | en / ja | ja / off |
| en / zh | en / zh | en / zh |
| en / off | en / off | en / off |

A host calls `SetSectionLanguageOutput(section, primaryLocale, secondaryLocale)` to override the complete pair. Pass `null` to disable secondary. The override takes priority over script settings. `ClearSectionLanguageOutput(section)` restores the script and global settings. An unknown section name raises `ArgumentException`. Use `root` for the root section. Both methods have a `PresentationToken` overload, and a new `Start` clears the overrides. Unity provides `SetSectionLanguages` and `ClearSectionLanguages`. Hosts can inspect the declarations and inherited values on `KtoryBlock.DeclaredLanguages` and `KtoryBlock.Languages`.

## Output and fallback

Dialogue and choices try the effective primary language and its locale fallbacks, the section baseline, untagged text and finally the first available translation in source order. For `@speaker` names, Ktory also tries the file baseline after the section baseline, then uses the first available name in declaration order. This last step emits a `Warning` with the source location only when there was an effective language request.

Use hyphenated BCP 47 tags in new scripts. Legacy tags such as `zh_tw` normalize to `zh-TW`. After the exact match, `zh-TW`, `zh-HK`, and `zh-MO` try `zh-Hant` before the section baseline. `zh-CN` and `zh-SG` try `zh-Hans`, then `zh`. Other regional tags normally try the primary language, such as `en-GB` → `en`.

Secondary tries the exact tag first, then the same locale fallback chain. Untagged text can match when a candidate equals the section baseline. If no candidate has a translation, or the selected language equals the field’s actual primary language, secondary is `null`. Text and names resolve independently. Identical text in different languages remains eligible. Unlocalized text and literal names of undeclared speakers can have a null `ActualLanguage`.

`KtorySequencer.RequestedLanguage` reports the session preference or the entry file’s effective baseline. It returns `null` if both are absent. The entry file’s default applies only in that file. Check the language fields on each result when a project spans multiple files.

`TextPayload.Text`, nullable `TextPayload.SpeakerName`, and `ChoiceOption.Text` each contain `Primary` and nullable `Secondary`. Each result reports `Content`, the effective `RequestedLanguage`, and the selected translation’s `ActualLanguage`. Existing `Content`, `Speaker`, and `Label` properties map to primary. Renderers can display and arrange the two values independently.

For dialogue and choices with tagged translations, the linter checks for missing translations in the section baseline, if set, and any fixed output languages. `off` disables the fixed-secondary check.

## Switching language during playback

```csharp
sequencer.Start(requestedLocale: "zh", secondaryLocale: "en");
sequencer.SetSecondaryLanguage("ja");
presentations.RefreshLanguage();
```

Use `SetLanguage(locale)` for the global primary, `SetSecondaryLanguage(locale)` for the global secondary, or `SetLanguageOutput(primary, secondary)` for both. Pass `null` to `SetLanguage` to clear the primary preference. Token overloads accept requests after another beat or natural completion in the same session. Setting and clearing a section override uses the same refresh mechanism.

Each retained output gets a `LanguageRefresh` with its original token. `LanguageChange` reports `PrimaryChanged`, `SecondaryOnly`, or `Unchanged`. Primary comparison uses the content, actual language, and literal or rich-text segments of the text and speaker name. Single- and multitrack controllers use the actual change to update printing and reading progress. Secondary-only and unchanged displays keep their typewriter and timers running. Reading estimates use the actual primary text only.

Refresh preserves choice identities, conditions, consumption, execution position, tag dispatch, and display lifetime. Each new statement, including an empty beat, replaces the previous display on its playhead. While the next statement is gated by `at` or `await`, or after a playhead ends, a statement still on display remains refreshable. Call `ReleaseOutput(token)` when removing it to end its refresh lifetime.

## Fragments in each language

Keep `@locale:` outside the fence and wrap literal fragments separately in each variant; see [literal fragments and blocks](/en/02-syntax/01-anchor-decorator/#literal-fragments-and-blocks). An `@en:` inside a fence is text, not a new translation. Literal formatting does not change primary fallback, absent secondary translations or side-effect-free language refresh.

Each `Primary` or `Secondary` can carry its own `Segments`, with text, tags, and closing tags. Each language variant can specify its own pauses, styles, and ruby. The variant actually selected supplies the fragments and, for primary dialogue, the reading estimate. A declared speaker display name can include fragments, and the name after stripping inline tags can be used as an alias.
