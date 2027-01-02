extends "res://addons/ktory/examples/minimal_ui/minimal_ui.gd"
## Optional Stage Standard v1 presentation. The base scene owns text, choices and input.

@export_dir var asset_root := ""
@export var reduce_motion := false
var assets = preload("stage_assets.gd").new()
var audio = preload("stage_audio.gd").new()
var view = preload("stage_view.gd").new()
var _saved_stage := ""


func _layer(label: String, below_ui: bool) -> ColorRect:
	var rect := ColorRect.new()
	rect.name = label
	rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	rect.color = Color.TRANSPARENT
	add_child(rect)
	rect.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	if below_ui:
		move_child(rect, %AdvanceSurface.get_index())
	return rect


func _fit_stage() -> void:
	var parent := get_parent_control()
	var bounds := parent.size if parent else get_viewport_rect().size
	var ratio := minf(bounds.x / 1280.0, bounds.y / 720.0)
	scale = Vector2.ONE * ratio
	position = (bounds - size * ratio) * 0.5


func _ready() -> void:
	set_anchors_preset(Control.PRESET_TOP_LEFT)
	size = Vector2(1280, 720)
	if get_parent_control():
		get_parent_control().resized.connect(_fit_stage)
	else:
		get_viewport().size_changed.connect(_fit_stage)
	_fit_stage()
	for child in [$StageLight, %Backdrop, %LeftPortrait, %RightPortrait, $BottomShade, $TopShade]:
		child.hide()
	var panel := StyleBoxFlat.new()
	panel.bg_color = Color("#0b1223de")
	panel.content_margin_left = 30
	panel.content_margin_right = 30
	panel.content_margin_top = 16
	panel.content_margin_bottom = 15
	_dialogue.add_theme_stylebox_override("panel", panel)
	_layer("Base", true).color = Color("#0E0D0C")
	view.name = "Camera"
	add_child(view)
	move_child(view, %AdvanceSurface.get_index())
	view.assets = assets
	view.ui = $ReadingArea
	view.lower = _layer("Mask", true)
	view.curtain = _layer("Curtain", true)
	view.upper = _layer("CoverUI", false)
	view.flash = _layer("Flash", false)
	audio.name = "StageAudio"
	add_child(audio)
	audio.assets = assets
	player.stage_enabled = true
	player.stage_frame.connect(_apply_frame)
	player.stage_started.connect(_reset_effects)
	player.stage_skip.connect(view.finish)
	player.stopped.connect(_reset_effects)
	super._ready()


func _configure() -> void:
	assets.root = asset_root
	if asset_root.is_empty() and story != null:
		assets.root = story.resource_path.get_base_dir()
		if story.project_files.has("_project.ktr") and not story.entry_path.is_empty():
			assets.root = story.resource_path.trim_suffix(story.entry_path)
	view.reduced = reduce_motion
	player.reduce_stage_motion = reduce_motion


func play() -> void:
	_configure()
	super.play()


func _reset_effects() -> void:
	if is_instance_valid(view) and view.is_inside_tree():
		view.clear()
		audio.clear()
		_clock_session = ""


func _apply_frame(frame: Dictionary) -> void:
	for warning: Dictionary in frame.warnings:
		if warning.has("customAnimation") and view.animation_sampler(warning.customAnimation).is_valid():
			continue
		push_warning("Stage line %s: %s" % [warning.line, warning.message])
	if frame.kind == "directive":
		_dialogue.hide()
	view.apply(frame)
	audio.apply(frame)


func save_stage() -> Dictionary:
	var result: Dictionary = player.save_snapshot()
	if not result.has("error"):
		result.state = view.state.duplicate(true)
		result.music = music_position()
		result.ambience = audio.position_of("ambience")
		result.pan = view.pan
	return result


func restore_stage(saved: Dictionary) -> Dictionary:
	_configure()
	_saved_stage = JSON.stringify(saved.state) if not saved.state.is_empty() else ""
	var result := load_snapshot(saved.snapshot)
	_saved_stage = ""
	if not result.has("error"):
		_reset_effects()
		if not saved.state.is_empty():
			var state: Dictionary = saved.state.duplicate(true)
			if not state.has("activeSpeaker"):
				var previous = state.portraits.get(state.get("speakerSide", ""))
				state.activeSpeaker = previous.get("speaker", "") if previous is Dictionary else ""
				state.erase("speakerSide")
			var frame := {"state": state, "kind": "restore", "shots": [], "changed": [], "portraitExit": {}}
			view.apply(frame, true)
			view.resume_pan(saved.get("pan", 0.0))
			audio.apply(frame, true)
			audio.seek("bgm", saved.music)
			audio.seek("ambience", saved.ambience)
	return result


func _restore_player(snapshot: String) -> Dictionary:
	return player.load_snapshot(snapshot, "", "", "", _saved_stage)


func music_position() -> Variant:
	return audio.position_of("bgm")


func _reset_clock(source_name: String) -> void:
	if source_name == CLOCK_SOURCE:
		audio.seek("bgm", 0.0)
		_clock_session = ""


# Replace the Minimal UI sample's two-slot and music handlers.
func _dispatch_tags(_dispatch: Dictionary) -> void:
	pass


func _apply_portraits(_tags: Array) -> void:
	pass


func _fade_bgm_out(_seconds: float) -> void:
	_reset_effects()
