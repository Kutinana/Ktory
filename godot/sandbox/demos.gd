extends SceneTree

const STORY_SCENE := "res://addons/ktory/examples/phosphorescence/phosphorescence.tscn"
const INTERACTION_SCENE := "res://addons/ktory/examples/interaction/lantern_room.tscn"
const UI_SCRIPT := "res://addons/ktory/examples/minimal_ui/minimal_ui.gd"

var failures := 0


func _initialize() -> void:
	call_deferred("_run")


func _run() -> void:
	Engine.max_fps = 60
	var asset_library := "--asset-library" in OS.get_cmdline_user_args()
	_test_literal_text()
	if not asset_library:
		await _test_phosphorescence()
	await _test_lantern_room()
	# Let the audio thread release the last MP3 playback before quitting.
	await create_timer(0.2).timeout
	if failures == 0:
		print("KTORY_GODOT_ASSETLIB_OK" if asset_library else "KTORY_GODOT_DEMOS_OK")
	quit(0 if failures == 0 else 1)


func _test_literal_text() -> void:
	var template: GDScript = load(UI_SCRIPT)
	var label := RichTextLabel.new()
	label.bbcode_enabled = true
	root.add_child(label)
	template.write_text(label, {
		"content": "[b]Styled[/b] [color=red]literal[/color]",
		"segments": [
			{"content": "[b]Styled[/b] ", "isLiteral": false},
			{"content": "[color=red]literal[/color]", "isLiteral": true},
		],
	})
	_check(label.get_parsed_text() == "Styled [color=red]literal[/color]",
		"Rich text interprets styled segments and preserves literal BBCode")
	label.free()


func _test_phosphorescence() -> void:
	var scene: PackedScene = load(STORY_SCENE)
	if not _check(scene != null, "The staged Phosphorescence scene loads"):
		return
	var demo := scene.instantiate()
	root.add_child(demo)
	await process_frame
	var ui = demo.get_node("%StoryUI")

	var start: Button = ui.get_node("%Start")
	var bgm: AudioStreamPlayer = ui.get_node("%Bgm")
	var left: TextureRect = ui.get_node("%LeftPortrait")
	var right: TextureRect = ui.get_node("%RightPortrait")
	var lyric: RichTextLabel = ui.get_node("%LyricPrimary")
	var lines: Array[Dictionary] = []
	var cues: Array[Dictionary] = []
	ui.player.line_shown.connect(func(_track, line):
		if line.isMain:
			lines.append(line)
		else:
			cues.append({"line": line, "position": ui.music_position()})
	)
	_check(not start.disabled, "The staged story enables the Start button")
	start.pressed.emit()

	if not _check(await _until(func(): return bgm.playing and ui.music_position() != null),
			"Phosphorescence starts the bundled audio stream"):
		demo.free()
		return
	_check(ui.music_position() < 0.8 and cues.is_empty(),
		"The audio-driven cue stays gated before the first timestamp")
	_check(await _until(func(): return cues.size() >= 1), "The real audio playback head releases the first cue")
	if not cues.is_empty():
		_check(cues[0].position >= 0.8 and cues[0].position < 1.3,
			"The first cue arrives near its 0.8 s position")
		_check(lyric.get_parsed_text() == cues[0].line.content,
			"The released auxiliary cue is rendered in the lyric panel")
	if not _check(await _until(func(): return not lines.is_empty()),
			"Main dialogue arrives after the opening hold"):
		demo.free()
		return
	_check(lines[0].content.begins_with("七年前"), "The demo plays the canonical opening")

	var saw_left := false
	var saw_right := false
	for index in 240:
		saw_left = saw_left or (left.visible and left.texture != null)
		saw_right = saw_right or (right.visible and right.texture != null)
		if saw_left and saw_right:
			break
		ui.advance()
		await process_frame
	_check(saw_left and saw_right, "The two speakers appear in their own portrait slots")
	_check(await _until(func(): return cues.size() >= 2), "Live playback reaches another distinct cue")
	if cues.size() >= 2:
		_check(cues[1].position >= 2.4 and cues[1].position < 2.9,
			"The second cue follows the audio position while Main accepts input")
	_check(await _until(func(): return cues.size() >= 3), "The last soundtrack cue appears")
	if cues.size() >= 3:
		_check(cues[2].position >= 5.7 and cues[2].position < 6.2,
			"The last cue follows the same audio clock")

	var end: Control = ui.get_node("%EndPanel")
	var ended := [false]
	ui.player.completed.connect(func(): ended[0] = true)
	for index in 600:
		if ended[0]:
			break
		ui.advance()
		await process_frame
	_check(ended[0] and await _until(func(): return end.visible),
		"The entire story reaches the replay panel")
	var replay: Button = ui.get_node("%Replay")
	var old_count := lines.size()
	replay.pressed.emit()
	_check(await _until(func(): return lines.size() > old_count),
		"Replay starts a new presentation from the opening")
	demo.free()


func _test_lantern_room() -> void:
	var scene: PackedScene = load(INTERACTION_SCENE)
	if not _check(scene != null, "The Lantern Room scene loads"):
		return
	var demo = scene.instantiate()
	var save_path := "user://ktory-sandbox-%d-%d.json" % [OS.get_process_id(), Time.get_ticks_usec()]
	demo.checkpoint_path = save_path
	root.add_child(demo)
	await process_frame

	var lamp: CheckButton = demo.get_node("%Lamp")
	var save: Button = demo.get_node("%Save")
	var restore: Button = demo.get_node("%Load")
	var ui = demo.get_node("%StoryUI")
	var start: Button = ui.get_node("%Start")
	var dialogue: RichTextLabel = ui.get_node("%PrimaryText")
	var request_count := [0]
	var branch_lines: Array[String] = []
	ui.evaluation_requested.connect(func(_requests): request_count[0] += 1)
	ui.player.line_shown.connect(func(_track, line): branch_lines.append(line.content))

	start.pressed.emit()
	_check(" [b]KEEP OUT[/b]" in dialogue.get_parsed_text(),
		"The imported story displays literal BBCode as written")
	ui.advance()
	ui.advance()
	var hatch := _find_choice(ui, "Open the hatch")
	_check(request_count[0] == 1 and (hatch == null or hatch.disabled),
		"Host evaluation closes the hatch choice with the lamp off")

	ui.play()
	lamp.button_pressed = true
	ui.advance()
	ui.advance()
	hatch = _find_choice(ui, "Open the hatch")
	if _check(request_count[0] == 2 and hatch != null and not hatch.disabled,
			"The host's lamp state enables the hatch choice"):
		save.pressed.emit()
		var old_token: Dictionary = ui.player.current_token()
		_check(not restore.disabled and FileAccess.file_exists(save_path), "The menu saves to the test file")
		branch_lines.clear()
		hatch.pressed.emit()
		_check(branch_lines == ["The beacon answers with a steady amber glow."],
			"The button stops at the first branch beat, got %s" % [branch_lines])

		lamp.button_pressed = false
		restore.pressed.emit()
		hatch = _find_choice(ui, "Open the hatch")
		_check(lamp.button_pressed and hatch != null and not hatch.disabled,
			"Load restores both the lamp and saved menu")
		_check(ui.player.current_token() != old_token and request_count[0] == 2,
			"Restoration renews the token without re-evaluating the saved menu")
	if FileAccess.file_exists(save_path):
		DirAccess.remove_absolute(save_path)
	demo.free()


func _find_choice(ui: Control, caption: String) -> Button:
	for button: Button in ui.get_node("%Choices").get_children():
		if button.tooltip_text == caption:
			return button
	return null


func _until(condition: Callable, seconds := 5.0) -> bool:
	var deadline := Time.get_ticks_msec() + int(seconds * 1000.0)
	while not condition.call() and Time.get_ticks_msec() < deadline:
		await process_frame
	return condition.call()


func _check(condition: bool, description: String) -> bool:
	if not condition:
		failures += 1
		push_error(description)
	return condition
