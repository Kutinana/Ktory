# Ktory for Godot

Enable **Ktory** in **Project Settings → Plugins** after copying `addons/ktory/` into your Godot project. Open `res://addons/ktory/examples/interaction/lantern_room.tscn` to try choices, host evaluation and snapshots. The standalone project ZIP also opens on an example menu with the Phosphorescence showcase.

Import a `.ktr` file, add a `KtoryPlayer`, and assign the imported resource to **Story**. Configure **Play On Ready** or call `play()` from GDScript. Start with `examples/minimal_ui/` for a dialogue interface you can copy and edit in your game.

Use the `tags_dispatched` signal to handle custom tags. For `.cue(animation=fade(from=0.5, to=1))`, read `tag.namedArgs.animation` as a Dictionary with `name`, `positionalArgs` and `namedArgs`. The inner `fade` value produces no extra signal. A quoted `"fade()"` remains a String.

Open `res://addons/ktory/examples/stage_standard/stage_standard.tscn` and press **F6** to play **First Light**. Assign **Story** and optionally **Asset Root** on the root node to use Stage Standard with your own script. Use `save_stage()` and `restore_stage(saved)` to keep the stage and audio positions alongside the story. Include dynamically loaded assets when exporting selected scenes.

Use `#.portraitEnter(actor, animation=slide(from=left))` to keep a speaker's default portrait on stage across dialogue and narration. The active speaker is highlighted. Use `#.portraitExit(actor, animation=fade)` to remove that portrait. The UI accepts the same presets through `showUi` and `hideUi`.

For project presets, register a Callable through `view.register_animation("memory", sampler)`. It receives the original preset Dictionary, target slot or `ui`, entrance flag, eased progress and a mutable pose Dictionary. Set `pose.offset` (Vector2 in fractions of the canvas), `pose.opacity` or `pose.scale` and return `true` to handle the frame. Return `false` for the standard fade fallback. Skipping and restoration apply the stored final pose directly.

The addon targets Godot 4.2 or later. The complete export matrix, including the Emscripten Web template and iOS simulator requirements, is documented in the [Godot package guide](https://github.com/Kutinana/Ktory/blob/main/docs/ktory-godot-package.md).
