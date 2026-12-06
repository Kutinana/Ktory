# Ktory for Godot

Enable **Ktory** in **Project Settings → Plugins** after copying `addons/ktory/` into your Godot project. Open `res://addons/ktory/examples/interaction/lantern_room.tscn` to try choices, host evaluation and snapshots. The standalone project ZIP also opens on an example menu with the Phosphorescence showcase.

Import a `.ktr` file, add a `KtoryPlayer`, and assign the imported resource to **Story**. Configure **Play On Ready** or call `play()` from GDScript. Start with `examples/minimal_ui/` for a dialogue interface you can copy and edit in your game.

The addon targets Godot 4.2 or later. The complete export matrix, including the Emscripten Web template and iOS simulator requirements, is documented in the [Godot package guide](https://github.com/Kutinana/Ktory/blob/main/docs/ktory-godot-package.md).
