---
title: Control Flow & Section Topology
description: Named sections, jumps, subcalls, and call stack management
sidebar:
  order: 3
---

> This page follows the [Ktory design principles](/en/01-overview/03-design-principles/), which distinguish current contracts from longer-term goals.

# Control Flow and Sections

The root executes in source order and skips named section bodies. A named section's body must be indented deeper than `=== Label ===`; returning to the header's indentation resumes root content. Unindented content immediately after the header also belongs to the root.

A section name contains one or more Unicode letters (`\p{L}`), marks (`\p{M}`), numbers (`\p{N}`), underscores (`_`), or hyphens (`-`). Whitespace and other punctuation are excluded. Names are compared as written, ignoring case and without Unicode normalization (NFC/NFD). For example, `Été` and `été` refer to the same section, while precomposed `é` and `é` with a combining mark can name separate sections.

`Start()` executes only the root by default. A file containing only named sections completes immediately when its root is empty. Enter a named section through an explicit root jump or call, or a host-specified entry point.

```ktory
: The story begins.
=> 塔顶
: Continue the main story.
-> 归途

=== 塔顶 ===
  Alice: Welcome.
  -> return

=== 归途 ===
  : Head home.
  -> end
```

`=> 塔顶` establishes a return position, and `-> return` resumes at “Continue the main story.” Replacing the call with `-> 塔顶` clears the call stack, so no return position may be assumed.

| Instruction | Meaning |
| --- | --- |
| `-> Label` | Clear the call stack and jump to the target section |
| `=> Label` | Record a return position and call the target section |
| `-> return` | Pop a call frame; an empty stack is a control-flow error |
| `-> break` | Exit the nearest active loop and continue after it |
| `-> end` | Main: end the session in root, or resume later root content after a named section; auxiliary: end itself |

Reaching a named section's end is equivalent to `-> end` there; it **does not implicitly return to the caller**. Write `-> return` when a return is intended. A host can select an entry with `Start(entryLabel: "塔顶")`, but that does not establish a call frame: the `return` in `塔顶` requires a call frame.

Forward-only does not prohibit backward jumps or loops. It means earlier external side effects are not automatically undone. Re-entering a beat dispatches its presentation or state decorators again.

The root-continuation rule above belongs to Main. An auxiliary named-section EOF/end ends that auxiliary, without searching for later root content. Jumps and calls retain identity, and calls still require explicit return. Main can enter the same section through `#.track(source="塔顶", name="greeting")`; without a call frame, its end must not return. Future external-file entries start at the target root, but explicit URL syntax and loading remain deferred.

## Conditional branches

Start a chain with `#if`. Add `#elif` for additional conditions and an optional `#else` for the fallback. Align the headers, indent each branch, and omit trailing colons.

```ktory
#if has_key
  : The door opens.
#elif has_pick
  : You take out your lockpick.
#else
  : The door is locked.
```

Ktory runs the first matching branch, then continues after the chain. A branch can contain dialogue, directives, jumps, choices, or another condition chain. The condition itself produces no presentation beat. A branch inherits `#AUTO` from its enclosing source scope.

Ktory can resolve `true`, `false`, and host-set booleans directly, including negated variables with `not`. A game host can answer unknown expressions for the entire chain in one batch. Evaluating them must be read-only. [Host evaluation](/en/03-integration/02-standalone-csharp/#conditions-and-game-state)
