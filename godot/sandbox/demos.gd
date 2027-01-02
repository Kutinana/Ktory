extends SceneTree

const STORY_SCENE := "res://addons/ktory/examples/phosphorescence/phosphorescence.tscn"
const INTERACTION_SCENE := "res://addons/ktory/examples/interaction/lantern_room.tscn"
const UI_SCRIPT := "res://addons/ktory/examples/minimal_ui/minimal_ui.gd"
const UI_SCENE := "res://addons/ktory/examples/minimal_ui/minimal_ui.tscn"

var failures := 0


func _initialize() -> void:
	call_deferred("_run")


func _run() -> void:
	Engine.max_fps = 60
	var asset_library := "--asset-library" in OS.get_cmdline_user_args()
	_test_literal_text()
	await _test_inline_timing()
	await _test_stage()
	_check(_test_stage_animations(), "Persistent cast and animation checks reached their end")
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
			{"kind": "tag", "name": "b"},
			{"kind": "text", "content": "Styled ", "isLiteral": false},
			{"kind": "text", "content": "[color=red]literal[/color]", "isLiteral": true},
			{"kind": "endTag", "name": "b"},
		],
	})
	_check(label.get_parsed_text() == "Styled [color=red]literal[/color]",
		"Rich text interprets styled segments and preserves literal BBCode")
	label.free()


func _test_inline_timing() -> void:
	var scene: PackedScene = load(UI_SCENE)
	var ui = scene.instantiate()
	var story := KtoryScript.new()
	story.source = """
@defaultLang: en
: <.wait(0.5)><.b>[color=red]AB<.wait(seconds=0.25)><.wait(0.25)><.i>CD</.i>[/color]</.b><.wait(0)>!<.wait(0.5)> .skippable(false)
: <.wait(10)><.ruby(\"read\")><.s>Base</.s></.ruby>
: Follow-up
@speaker actor: en="[b]Name[/b] <.i>Styled</.i>"
@speaker plain: en="[i]Literal[/i]"
actor: <.b>é</.b>👩‍❤️‍💋‍👩<.wait(0.5)>\\<b>escaped\\</b>
plain: Plain speaker
"""
	ui.story = story
	ui.characters_per_second = 4.0
	root.add_child(ui)
	ui.set_process(false)
	ui.player.manual_tick = true
	var label: RichTextLabel = ui.get_node("%PrimaryText")
	ui.play()
	_check(label.get_parsed_text() == "ABCD!", "Formatted spans keep native character offsets")
	ui._tick_printing(0.375)
	_check(label.visible_characters == 0, "A leading wait delays the first character")
	ui._tick_printing(0.4375)
	_check(label.visible_characters == 1, "Remaining frame time reveals text after the leading wait")
	ui._tick_printing(0.5625)
	_check(label.visible_characters == 2, "Adjacent waits retain their combined duration")
	ui._tick_printing(0.4375)
	_check(label.visible_characters == 3, "Printing resumes after both waits")
	ui._tick_printing(0.5)
	_check(label.visible_characters == 5, "Zero wait adds no delay before the last character")
	ui.advance()
	_check(label.get_parsed_text() == "ABCD!", "A locked trailing wait holds the line after its last character")
	ui._tick_printing(0.5)
	ui.advance()
	_check(label.get_parsed_text() == "Base(read)" and label.visible_characters == 0,
		"Ruby adds a reading and the branch starts in its explicit pause")
	ui.advance()
	_check(label.get_parsed_text() == "Base(read)" and label.visible_characters == -1,
		"Fast-forward reveals Ruby and skips the remaining wait without advancing")
	ui.advance()
	_check(label.get_parsed_text() == "Follow-up", "The next input advances the completed line")
	ui.advance()
	ui.advance()
	var speaker: RichTextLabel = ui.get_node("%Speaker")
	var title_font: Font = ui.theme.get_font("font", "StoryTitle")
	_check(speaker.theme_type_variation == &"StoryRichTitle" and speaker.get_theme_font("normal_font") == title_font
		and speaker.get_theme_font_size("normal_font_size") == 17
		and speaker.get_theme_color("default_color").is_equal_approx(Color(0.95, 0.78, 0.50, 1)),
		"The RichTextLabel retains the speaker title font, size and color")
	_check(speaker.get_parsed_text() == "[b]Name[/b] Styled",
		"Speaker names interpret Ktory tags and display authored BBCode literally")
	_check(label.get_parsed_text() == "é👩‍❤️‍💋‍👩<b>escaped</b>",
		"Escaped native angle brackets appear alongside styled graphemes")
	ui._tick_printing(0.25)
	_check(label.visible_characters == 2, "A combining mark is revealed with its base")
	ui._tick_printing(0.25)
	_check(label.visible_characters == 10, "The entire ZWJ emoji is revealed together")
	ui._tick_printing(0.375)
	_check(label.visible_characters == 10, "A wait after the emoji holds at its visible boundary")
	ui._tick_printing(0.375)
	_check(label.visible_characters == 11, "Printing continues with the literal angle bracket")
	ui.advance()
	ui.advance()
	_check(speaker.get_parsed_text() == "[i]Literal[/i]",
		"Speaker names without Ktory segments also escape BBCode")
	ui.queue_free()
	await process_frame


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
	var request_count := [0]
	var branch_lines: Array[String] = []
	ui.evaluation_requested.connect(func(_requests): request_count[0] += 1)
	ui.player.line_shown.connect(func(_track, line): branch_lines.append(line.content))

	start.pressed.emit()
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


func _test_stage() -> void:
	var scene: PackedScene = load("res://addons/ktory/examples/stage_standard/stage_standard.tscn")
	if not _check(scene != null, "Stage Standard scene loads"):
		return
	var ui = scene.instantiate()
	ui.autostart = false
	root.add_child(ui)
	ui.set_process(false)
	ui.player.manual_tick = true
	var frames := []
	ui.player.stage_frame.connect(func(frame: Dictionary): frames.append(frame))
	ui.play()
	var view = ui.view
	_check(frames.size() == 1 and view.state.bg.id == "summit", "Opening directive holds the stage")
	ui.player.tick(0.6)
	_check(frames.size() == 1, "Automatic advance waits for the curtain")
	view.tweens.cut.custom_step(0.6)
	_check(view.tweens.has("cut"), "The curtain still owns the old frame before the next tick")
	ui.player.tick(0.11)
	_check(view.pictures.bg.texture != null and view.cast.left.texture != null, "Load backdrop and default portrait")
	_check(ui.audio.channels.size() == 2 and ui.audio.channels.bgm.stream.loop_mode != 0, "BGM loops independently of ambience")
	var song = ui.audio.channels.bgm
	ui.advance()
	ui.advance()
	_check(view.state.portraits.left.expression == "lit" and (not is_instance_valid(ui.audio.voice) or ui.audio.voice.is_queued_for_deletion()), "Expression and voice interruption")
	var saved: Dictionary = ui.save_stage()
	var count := frames.size()
	ui.player.set_languages("zh", "en")
	_check(frames.size() == count, "Refreshing languages does not replay effects")
	ui.advance()
	view.finish()
	ui.player.tick(1.3)
	_check(view.state.cg.id == "comet" and not view.state.hidden and not ui._choice_token.is_empty(), "Choice restores UI over CG")
	for i in range(4):
		await process_frame
	_check(ui._choices.get_child_count() == 2, "Both choices present")
	for button in ui._choices.get_children():
		var bounds: Rect2 = button.get_global_rect()
		_check(bounds.has_area() and ui.get_global_rect().encloses(bounds), "Choice fits inside the stage")
	var token: Dictionary = ui._choice_token
	ui._choices.get_child(1).pressed.emit()
	_check(frames.back().shots.size() == 3 and view.tweens.has("flash"), "Branch plays flash, shake and SE once")
	_check(ui.audio.channels.bgm == song, "Changing volume retains the source")
	ui.advance()
	ui.advance()
	_check(song.stream_paused and not ui.audio.channels.has("ambience"), "Pause music and stop ambience independently")
	ui.player.tick(0.46)
	_check(ui.audio.channels.bgm == song and not song.stream_paused, "Resume the same music source")
	_check(view.state.hidden and view.state.cg.id.is_empty(), "Keep the UI hidden during the return transition")
	ui.player.tick(0.66)
	_check(not view.state.hidden and view.state.portraits.right.flip and view.state.pan.stopped, "Show UI and return to a mirrored portrait over the stopped pan")
	var result: Dictionary = ui.restore_stage(saved)
	_check(not result.has("error") and view.state.portraits.left.expression == "lit" and not view.tweens.has("flash"), "Restore only persistent stage state")
	var before := frames.size()
	ui.player.advance(token)
	_check(frames.size() == before, "Obsolete input is ignored")
	ui.reduce_motion = true
	ui.play()
	_check(view.tweens.is_empty() and view.state.portraits.left.id == "orbit", "Reduced motion skips transition delays")
	ui.asset_root = ui.assets.root
	var story := KtoryScript.new()
	story.source = "#.bg(unknown, 0).playBgm(night)\norbit: Ready .portrait(orbit).expression(no_such_expression)"
	ui.story = story
	ui.play()
	_check(view.pictures.bg.texture == null and view.cast.left.texture != null, "Missing art draws a placeholder and missing expression uses the base portrait")
	ui.advance()
	ui.advance()
	_check(view.state.is_empty() and ui.audio.channels.is_empty() and ui._end_panel.visible, "Release the stage at completion")
	ui.play()
	_check(view.state.bg.id == "unknown" and ui.audio.channels.has("bgm"), "Restart rebuilds stage and audio")
	ui.player.stop()
	_check(view.state.is_empty() and ui.audio.channels.is_empty(), "Stop clears the stage")
	ui.queue_free()
	await process_frame


func _test_stage_animations() -> bool:
	var scene: PackedScene = load("res://addons/ktory/examples/stage_standard/stage_standard.tscn")
	var ui = scene.instantiate()
	ui.autostart = false
	root.add_child(ui)
	ui.set_process(false)
	ui.player.manual_tick = true
	ui.asset_root = ui.story.resource_path.get_base_dir()
	var story := KtoryScript.new()
	story.source = """
@speaker a: en="Ada"
  .portrait(orbit, left)
@speaker b: en="Ben"
  .portrait(orbit, right)
#.portraitEnter(a, side=right, animation=scale(from=0.6, to=1.2, seconds=1))
#.portraitEnter(b, side=left, animation=fade(from=0.1, to=0.7)).showUi(animation=slide(from=left, seconds=1, easing=linear))
a: Hello .expression(lit)
: Silence
b: Hi
#.portraitExit(a, animation=jump(to=right, seconds=1, height=0.08)).hideUi(animation=fade(seconds=1))
: After
#.portraitExit(animation=instant).showUi(animation=scale(to=1.1))
: Empty
"""
	ui.story = story
	ui.play()
	var view = ui.view
	var layer: Control = view.ui
	_check(view.state.activeSpeaker == "a" and view.cast.right.item.speaker == "a"
		and view.cast.left.item.speaker == "b" and view.cast.right.item.expression == "lit",
		"Speaker identity survives a side override and drives the active expression")
	_check(view.cast.right.clip.name == "scale" and view.cast.left.clip.name == "fade"
		and is_equal_approx(view.cast.left.item.opacity, 0.7) and is_equal_approx(view.cast.right.item.scale, 120.0),
		"The first spoken line keeps both entrance tweens and the target values")
	var preset: GDScript = preload("res://addons/ktory/examples/stage_standard/stage_animation.gd")
	var start: Dictionary = preset.sample(view.cast.right.clip, 0.0, 1.0, Callable())
	_check(is_equal_approx(start.scale, 0.5), "Scale starts relative to its final multiplier")
	view.tweens.ui.custom_step(0.5)
	_check(is_equal_approx(layer.position.x, -0.06 * view.size.x), "Slide uses canvas width")
	var saved: Dictionary = ui.save_stage()
	ui.advance()
	_check(view.tweens.is_empty() and layer.position.is_zero_approx(), "Fast-forward lands on the UI target")
	ui.advance()
	_check(view.state.activeSpeaker == "" and view.cast.right.item.expression == "lit"
		and view.cast.left.item.speaker == "b",
		"Narration keeps both actors and their expressions")
	ui.advance()
	ui.advance()
	_check(view.state.activeSpeaker == "b" and view.cast.right.item.expression == "lit",
		"Activity switches without adding a duplicate portrait")
	ui.advance()
	ui.advance()
	view.tweens.ui.custom_step(0.5)
	var jump: Dictionary = preset.sample(view.cast.right.clip, 0.5, 1.0, Callable())
	_check(jump.offset.is_equal_approx(Vector2(0.06, -0.08)) and is_equal_approx(layer.modulate.a, 0.5)
		and view.cast.right.old.item.speaker == "a", "The exit draws the previous actor while the UI fades")
	ui.advance()
	ui.advance()
	_check(view.cast.left.old.is_empty() and view.cast.left.item == null and view.cast.right.old.is_empty()
		and not view.tweens.has("left"), "An instant exit removes the last actor")
	view.finish()
	_check(layer.scale.is_equal_approx(Vector2.ONE * 1.1), "UI scale persists after the transition")
	var result: Dictionary = ui.restore_stage(saved)
	_check(not result.has("error") and view.tweens.is_empty() and layer.scale.is_equal_approx(Vector2.ONE)
		and view.state.activeSpeaker == "a" and is_equal_approx(view.cast.left.item.opacity, 0.7)
		and is_equal_approx(view.cast.right.item.scale, 120.0), "Restore saved targets without replaying animations")
	saved.state.erase("activeSpeaker")
	saved.state.speakerSide = "right"
	result = ui.restore_stage(saved)
	_check(not result.has("error") and view.state.activeSpeaker == "a" and not view.state.has("speakerSide"),
		"Legacy saves recover the speaker from the occupied slot")
	ui.reduce_motion = true
	ui.play()
	_check(view.tweens.is_empty() and not view.cast.right.has("clip") and layer.position.is_zero_approx(),
		"Reduced motion skips actor and UI transitions")
	ui.reduce_motion = false
	story.source = """
#.portraitEnter(guest, id=orbit, animation=instant)
#.portraitExit(guest, animation=fade(from=left))
#.showUi(animation=memory(strength=0.5))
: Waiting
"""
	view.register_animation("Memory", func(data: Dictionary, target: String, entering: bool, t: float, pose: Dictionary):
		if data.name != "memory" or target != "ui" or not entering:
			return false
		pose.opacity = lerpf(data.namedArgs.strength, 1.0, t)
		return true)
	ui.play()
	_check(view.cast.left.item.speaker == "guest" and not view.tweens.has("left"),
		"An invalid fade direction cannot displace a persistent actor")
	_check(is_equal_approx(layer.modulate.a, 0.5), "A custom UI preset receives the original argument dictionary")
	view.finish()
	_check(is_equal_approx(layer.modulate.a, 1.0), "Finishing a project preset restores its stored target")
	ui.player.stop()
	ui.queue_free()
	return true
