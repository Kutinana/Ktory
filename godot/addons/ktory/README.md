# Ktory for Godot

Enable **Ktory** in **Project Settings → Plugins** after copying `addons/ktory/` into your Godot project. Open `res://addons/ktory/examples/interaction/lantern_room.tscn` to try choices, host evaluation and snapshots. The standalone project ZIP also opens on an example menu with the Phosphorescence showcase.

Import a `.ktr` file, add a `KtoryPlayer`, and assign the imported resource to **Story**. Configure **Play On Ready** or call `play()` from GDScript. Start with `examples/minimal_ui/` for a dialogue interface you can copy and edit in your game.

Open `res://addons/ktory/examples/stage_standard/stage_standard.tscn` and press **F6** to play **First Light**. Assign **Story** and optionally **Asset Root** on the root node to use the 25 Stage Standard v1 tags with your own script. Use `save_stage()` and `restore_stage(saved)` to keep the stage and audio positions alongside the story. Include dynamically loaded assets when exporting selected scenes.

The addon targets Godot 4.2 or later. The complete export matrix, including the Emscripten Web template and iOS simulator requirements, is documented in the [Godot package guide](https://github.com/Kutinana/Ktory/blob/main/docs/ktory-godot-package.md).
