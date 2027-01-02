---
title: Godot
sidebar:
  order: 5
---

The Godot integration is in preview and supports Godot 4.2 or later. Export targets include Windows, macOS, Linux, Android, iOS and Web. Web exports require Godot 4.3 or later.

A public download is not yet available. Until the package is released, follow the [build guide in the repository](https://github.com/Kutinana/Ktory/blob/main/docs/ktory-godot-package.md) to build it yourself. Merge the entire `addons/ktory/` directory into your project and enable **Ktory** under **Project Settings → Plugins**. Keep the plugin’s `bin/` directory so Godot can load the extension for your target platform.

| API | Usage |
| --- | --- |
| `KtoryPlayer` | Receive dialogue, choices and tags through native signals in your scene. |
| `KtorySession` | Drive the session from your own GDScript framework and process the returned dictionaries in order, without a scene tree. |

Drag an imported `.ktr` resource into the **Story** slot on a `KtoryPlayer` node. Attach this script to the node to see the dialogue in the Output panel:

```gdscript
extends KtoryPlayer

func _ready():
    line_shown.connect(func(_track_id, line): print(line.text.primary))
    play()
```

Copy the editable MinimalUI template (`addons/ktory/examples/minimal_ui/minimal_ui.tscn`) into your game directory to customize its layout. Press **F5** in the example project to open the demo menu. Phosphorescence shows dialogue in three languages and subtitles synchronized with the music. The Lantern Room demonstrates conditions, choices, saving and loading.

`evaluation_requested(requests)` delivers one batch for a condition chain or a menu, including its nested option conditions. Reply with `provide_evaluations(session_id, answers)`. **Condition evaluation must not mutate game state.** Hosts may receive requests whose answers are never used.

Custom views can read `line.text.primary.segments` and handle secondary text, names, and options in the same way. Godot Minimal UI displays ruby readings in parentheses in smaller type next to their base text.

[Godot native API reference](https://github.com/Kutinana/Ktory/blob/main/docs/phase-2/godot-api.md)

## Stage Standard v1

Build the addon and native library from the same revision. Open `res://addons/ktory/examples/stage_standard/stage_standard.tscn` and press **F6** to play First Light. Assign your script to **Story** on the root node. **Asset Root** overrides the default resource directory. Call `save_stage()` and `restore_stage(saved)` to keep the story, stage and audio positions together.

The released template supports 25 standard tags. The unreleased local build adds [portrait entry, exit and animation presets](/en/02-syntax/05-speaker-defaults/). Music loops by default. Use `.playBgm(theme, loop=false)` to play a track once.
