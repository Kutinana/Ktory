extends Control
## Editable sample presentation for KtoryPlayer.

signal evaluation_requested(requests: Array)

# Godot 4.2 can compile this scene before its first GDExtension scan.
# Keep the Inspector filter without resolving native types during that scan.
@export var story: Resource:
	set(value):
		if value != null and not value.is_class("KtoryScript"):
			push_error("Story must be an imported .ktr resource.")
			return
		story = value
		if is_node_ready():
			%Start.disabled = story == null
			if story != null and _start_panel.visible:
				%Start.grab_focus()
@export var title := "Ktory"
## Optional full-bleed scene art. The example has a neutral fallback.
@export var backdrop: Texture2D:
	set(value):
		backdrop = value
		if is_node_ready():
			%Backdrop.texture = value
@export var entry_label := ""
@export var primary_language := ""
@export var secondary_language := ""
@export var autostart := false
@export var portraits: Dictionary = {}
@export var audio_tracks: Dictionary = {}
@export var lyric_track_name := "lyrics"
@export_range(1.0, 160.0, 1.0) var characters_per_second := 48.0

const CLOCK_SOURCE := "music.position"
const LANGUAGES := ["", "zh", "ja", "en"]

@onready var player = %Player
@onready var _bgm: AudioStreamPlayer = %Bgm
@onready var _dialogue: PanelContainer = %Dialogue
@onready var _left_portrait: TextureRect = %LeftPortrait
@onready var _right_portrait: TextureRect = %RightPortrait
@onready var _speaker: RichTextLabel = %Speaker
@onready var _primary: RichTextLabel = %PrimaryText
@onready var _secondary: RichTextLabel = %SecondaryText
@onready var _lyrics: VBoxContainer = %Lyrics
@onready var _lyric_primary: RichTextLabel = %LyricPrimary
@onready var _lyric_secondary: RichTextLabel = %LyricSecondary
@onready var _choices: VBoxContainer = %Choices
@onready var _advance: Button = %Advance
@onready var _end_panel: PanelContainer = %EndPanel
@onready var _start_panel: PanelContainer = %StartPanel

var _main_track := ""
var _lyric_track := ""
var _line_token: Dictionary = {}
var _choice_token: Dictionary = {}
var _visible_tracks: Dictionary = {}
var _print_method := ""
var _print_speed := 0.0
var _print_duration := 0.0
var _print_elapsed := 0.0
var _print_pauses: Array[Dictionary] = []
var _print_grapheme_ends := PackedInt32Array()
var _next_pause := 0
var _paused_seconds := 0.0
var _last_language := ""
var _end_pending := false
var _restoring := false
var _restored_choice := false
var _lyric_fade: Tween
var _portrait_tweens: Dictionary = {}
var _portrait_targets: Dictionary = {}

var _bgm_track := ""
var _paused_position := 0.0
var _bgm_fade: Tween
var _clock_session := ""
var _last_music_position: Variant


func _validate_property(property: Dictionary) -> void:
	if property.name == "story":
		property.hint = PROPERTY_HINT_RESOURCE_TYPE
		property.hint_string = "KtoryScript"


func _ready() -> void:
	# Supply the audio sample before KtoryPlayer advances its internal clocks this frame.
	process_priority = -10
	%Backdrop.texture = backdrop
	%StartTitle.text = title
	_add_languages(%PrimaryLanguage, "Script", primary_language)
	_add_languages(%SecondaryLanguage, "Off", secondary_language)
	%PrimaryLanguage.item_selected.connect(_select_language)
	%SecondaryLanguage.item_selected.connect(_select_language)
	%LanguageToggle.toggled.connect(_toggle_languages)
	%Start.pressed.connect(play)
	%Replay.pressed.connect(play)
	_advance.pressed.connect(advance)
	%AdvanceSurface.gui_input.connect(_stage_input)
	resized.connect(_update_layout)
	_update_layout()
	player.line_shown.connect(_show_line)
	player.line_refreshed.connect(_refresh_line)
	player.line_hidden.connect(_hide_line)
	player.choices_presented.connect(_show_choices)
	player.tags_dispatched.connect(_dispatch_tags)
	player.clock_reset_requested.connect(_reset_clock)
	player.evaluation_requested.connect(_request_evaluations)
	player.fast_forward_requested.connect(_fast_forward)
	player.completed.connect(_on_completed)
	player.stopped.connect(_on_stopped)
	player.error.connect(_on_error)
	%Start.disabled = story == null
	if autostart and story != null:
		play()
	elif story != null:
		%Start.grab_focus()


func play() -> void:
	if story == null:
		return
	_clear_stage()
	_stop_bgm()
	_print_method = ""
	_end_pending = false
	_start_panel.hide()
	_end_panel.hide()
	%Error.hide()
	_dialogue.show()
	_advance.show()
	player.story = story
	player.entry_label = entry_label
	player.primary_language = primary_language
	player.secondary_language = secondary_language
	player.play()


func advance() -> void:
	if %LanguagePanel.visible:
		_dismiss_languages()
		return
	if _start_panel.visible or _end_panel.visible or not _choice_token.is_empty():
		return
	var token: Dictionary = player.current_token()
	if not token.is_empty():
		player.advance(token)


func load_snapshot(snapshot: String) -> Dictionary:
	player.story = story
	player.primary_language = primary_language
	player.secondary_language = secondary_language
	_restored_choice = false
	_restoring = true
	var result := _restore_player(snapshot)
	_restoring = false
	if not result.has("error"):
		_end_pending = false
		_start_panel.hide()
		_end_panel.hide()
		%Error.hide()
		if not _restored_choice:
			_clear_choices()
			if result.get("status") == "SuspendedAtBeat":
				_dialogue.show()
				_advance.show()
	return result


func _restore_player(snapshot: String) -> Dictionary:
	return player.load_snapshot(snapshot)


func _unhandled_key_input(event: InputEvent) -> void:
	if %LanguagePanel.visible:
		if event.is_action_pressed("ui_cancel"):
			_dismiss_languages()
			%LanguageToggle.grab_focus()
			get_viewport().set_input_as_handled()
		return
	if not event.is_echo() and event.is_action_pressed("ui_accept") and _advance.visible:
		advance()
		get_viewport().set_input_as_handled()


func _stage_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_LEFT and event.pressed:
		advance()
		%AdvanceSurface.accept_event()


func _update_layout() -> void:
	var inset := clampi(roundi(size.x * 0.092), 20, 112)
	%ReadingArea.add_theme_constant_override("margin_left", inset)
	%ReadingArea.add_theme_constant_override("margin_right", inset)
	%ReadingArea.add_theme_constant_override("margin_bottom", clampi(roundi(size.y * 0.085), 26, 60))
	# The portrait textures include transparent space around each figure. Let
	# their slots overlap on narrow screens so the figures still read as closeups.
	var compact := 1.0 - smoothstep(0.75, 1.35, size.x / maxf(size.y, 1.0))
	var slot_width := size.x * lerpf(0.485, 0.86, compact)
	var slot_size := Vector2(slot_width, minf(size.y * 1.28, slot_width * 1.5))
	var top := size.y * 0.095
	_left_portrait.size = slot_size
	_right_portrait.size = slot_size
	_left_portrait.position = Vector2(size.x * 0.2575 - slot_width * 0.5, top)
	_right_portrait.position = Vector2(size.x * 0.7425 - slot_width * 0.5, top)


func _toggle_languages(open: bool) -> void:
	%LanguagePanel.visible = open
	if open:
		%PrimaryLanguage.grab_focus()


func _dismiss_languages() -> void:
	%LanguageToggle.button_pressed = false


func _process(delta: float) -> void:
	_tick_printing(delta)
	_update_audio_clock()


func _add_languages(menu: OptionButton, empty_label: String, selected: String) -> void:
	menu.add_item(empty_label)
	menu.add_item("简体中文")
	menu.add_item("日本語")
	menu.add_item("English")
	var index := LANGUAGES.find(selected)
	if index < 0:
		menu.add_item(selected)
		index = menu.item_count - 1
	menu.select(index)


func _selected_language(menu: OptionButton) -> String:
	if menu.selected < LANGUAGES.size():
		return LANGUAGES[menu.selected]
	return menu.get_item_text(menu.selected)


func _select_language(_index: int) -> void:
	primary_language = _selected_language(%PrimaryLanguage)
	secondary_language = _selected_language(%SecondaryLanguage)
	player.set_languages(primary_language, secondary_language)
	if _end_panel.visible:
		_update_end_labels()


func _show_line(track_id: String, line: Dictionary) -> void:
	if line.isMain:
		_main_track = track_id
		_visible_tracks[track_id] = _has_tag(line.tags, "duration")
		_line_token = line.token.duplicate()
		_last_language = _string_value(line.text.primary.get("actualLanguage"))
		_clear_choices()
		var pauses := _fill_dialogue(line, true)
		_apply_portraits(line.tags)
		_dialogue.show()
		_advance.show()
		_start_printing(line.tags, pauses)
	elif lyric_track_name.is_empty() or _string_value(line.trackName) == lyric_track_name:
		_lyric_track = track_id
		_visible_tracks[track_id] = _has_tag(line.tags, "duration")
		_fill_lyrics(line)
		if not _lyrics.visible:
			_lyrics.modulate.a = 0.0
		_lyrics.show()
		_fade_lyrics(1.0)
		player.notify_printing_finished(line.token)
	else:
		player.notify_printing_finished(line.token)


func _refresh_line(track_id: String, line: Dictionary) -> void:
	if track_id == _main_track:
		_last_language = _string_value(line.text.primary.get("actualLanguage"))
		if line.languageChange == 2:
			_fill_dialogue(line)
			_finish_printing(false)
		else:
			_fill_secondary(line.text.secondary)
	elif track_id == _lyric_track:
		_fill_lyrics(line)


func _hide_line(track_id: String) -> void:
	if not _view_is_live():
		return
	_visible_tracks.erase(track_id)
	if track_id == _main_track:
		_main_track = ""
		_line_token = {}
		_print_method = ""
		# Empty Main beats can still accept advance with an invisible text surface.
		_speaker.clear()
		_speaker.hide()
		_primary.clear()
		_primary.hide()
		_secondary.clear()
		_secondary.hide()
		_advance.show()
		_apply_portraits([])
	if track_id == _lyric_track:
		_lyric_track = ""
		_fade_lyrics(0.0)
	_finish_if_ready()


func _fill_dialogue(line: Dictionary, collect_pauses := false) -> Array[Dictionary]:
	var speaker: Variant = line.speakerName
	write_text(_speaker, null if speaker == null else speaker.primary, false, false)
	_speaker.visible = speaker != null and not speaker.primary.content.is_empty()
	var pauses := write_text(_primary, line.text.primary, collect_pauses)
	_primary.show()
	_fill_secondary(line.text.secondary)
	return pauses


func _fill_secondary(secondary: Variant) -> void:
	write_text(_secondary, secondary)
	_secondary.visible = secondary != null


func _fill_lyrics(line: Dictionary) -> void:
	write_text(_lyric_primary, line.text.primary)
	write_text(_lyric_secondary, line.text.secondary)
	_lyric_secondary.visible = line.text.secondary != null


static func write_text(label: RichTextLabel, localized: Variant, collect_pauses := false, allow_native_markup := true) -> Array[Dictionary]:
	label.clear()
	label.language = "" if localized == null else _string_value(localized.get("actualLanguage"))
	return _append_text(label, localized, collect_pauses, allow_native_markup)


static func _append_text(label: RichTextLabel, localized: Variant, collect_pauses := false, allow_native_markup := true) -> Array[Dictionary]:
	var pauses: Array[Dictionary] = []
	if localized == null:
		return pauses
	var segments: Variant = localized.get("segments")
	if segments == null:
		label.append_text(_bbcode(localized.content) if allow_native_markup else _escape_bbcode(localized.content))
		return pauses
	var bbcode := ""
	var readings: Array[String] = []
	for segment: Dictionary in segments:
		match segment.get("kind", "text"):
			"text":
				bbcode += _escape_bbcode(segment.content) if segment.isLiteral or not allow_native_markup else _bbcode(segment.content)
			"tag":
				match segment.name:
					"wait":
						if collect_pauses:
							pauses.append({"offset": bbcode.length(), "seconds": _number(_argument(segment, "seconds", 0, 0.0), 0.0)})
					"b", "i", "s":
						bbcode += "[%s]" % segment.name
					"ruby":
						readings.append(_string_value(_argument(segment, "text", 0, "")))
			"endTag":
				match segment.name:
					"b", "i", "s":
						bbcode += "[/%s]" % segment.name
					"ruby":
						if not readings.is_empty():
							# Godot BBCode renders the reading in smaller type beside its base.
							var size := maxi(1, roundi(label.get_theme_font_size("normal_font_size") * 0.65))
							bbcode += "[font_size=%d](%s)[/font_size]" % [size, _escape_bbcode(readings.pop_back())]
	# One append preserves native and Ktory spans across all wait and literal boundaries.
	label.append_text(bbcode)
	if not pauses.is_empty():
		# Use the engine's BBCode parser to count laid-out characters before each cue.
		var measure := RichTextLabel.new()
		measure.bbcode_enabled = true
		for pause: Dictionary in pauses:
			measure.parse_bbcode(bbcode.left(pause.offset))
			pause.offset = measure.get_total_character_count()
		measure.free()
	return pauses


static func _escape_bbcode(content: String) -> String:
	return content.replace("[", "[lb]")


static func _bbcode(content: String) -> String:
	# Keep supporting authored BBCode and these native angle-bracket spellings.
	for tag in ["b", "i", "s", "u"]:
		content = content.replace("<%s>" % tag, "[%s]" % tag)
		content = content.replace("</%s>" % tag, "[/%s]" % tag)
	return content


func _start_printing(tags: Array, pauses: Array[Dictionary]) -> void:
	_print_method = "typewriter"
	_print_speed = characters_per_second
	_print_duration = 0.3
	_print_elapsed = 0.0
	_print_pauses = pauses
	_next_pause = 0
	_paused_seconds = 0.0
	for tag: Dictionary in tags:
		if _tag_name(tag) == "typemethod":
			_print_method = _string_value(_argument(tag, "method", 0, "typewriter")).to_lower()
			_print_speed = maxf(1.0, _number(_argument(tag, "charspersecond", -1, _print_speed), _print_speed))
			_print_duration = maxf(0.0, _number(_argument(tag, "duration", -1, _print_duration), _print_duration))
	_primary.modulate.a = 1.0
	_primary.visible_characters = -1
	if _print_method == "typewriter":
		var text_server := TextServerManager.get_primary_interface()
		var text := _primary.get_parsed_text()
		var character_count := _primary.get_total_character_count()
		# Some native BBCode inserts indentation or drop caps only into the parsed text.
		if text.length() == character_count:
			_print_grapheme_ends = text_server.string_get_character_breaks(text, _primary.language)
		else:
			_print_grapheme_ends = PackedInt32Array(range(1, character_count + 1))
		_print_grapheme_ends.insert(0, 0)
		for pause in _print_pauses:
			# If markup splits a grapheme, delay after revealing the entire grapheme.
			pause.grapheme = _print_grapheme_ends.bsearch(pause.offset)
		_primary.visible_characters = 0
	elif _print_method == "fade" and _print_duration > 0.0:
		_primary.modulate.a = 0.0
	else:
		_finish_printing(true)


func _tick_printing(delta: float) -> void:
	if _print_method.is_empty():
		return
	_print_elapsed += delta
	if _print_method == "typewriter":
		var typing_seconds := _print_elapsed - _paused_seconds
		while _next_pause < _print_pauses.size():
			var pause := _print_pauses[_next_pause]
			var starts_at: float = pause.grapheme / _print_speed
			if typing_seconds < starts_at:
				break
			if typing_seconds < starts_at + pause.seconds:
				_primary.visible_characters = _print_grapheme_ends[pause.grapheme]
				return
			typing_seconds -= pause.seconds
			_paused_seconds += pause.seconds
			_next_pause += 1
		var grapheme_count := _print_grapheme_ends.size() - 1
		var revealed := clampi(floori(typing_seconds * _print_speed), 0, grapheme_count)
		_primary.visible_characters = _print_grapheme_ends[revealed]
		if revealed < grapheme_count or _next_pause < _print_pauses.size():
			return
	elif _print_method == "fade":
		_primary.modulate.a = minf(1.0, _print_elapsed / _print_duration)
		if _print_elapsed < _print_duration:
			return
	_finish_printing(true)


func _finish_printing(notify: bool) -> void:
	_print_method = ""
	_primary.visible_characters = -1
	_primary.modulate.a = 1.0
	if notify and not _line_token.is_empty():
		player.notify_printing_finished(_line_token)


func _fast_forward(track_id: String, token: Dictionary) -> void:
	if track_id == _main_track and token == _line_token:
		_finish_printing(false)


func _show_choices(choice: Dictionary) -> void:
	_clear_choices()
	_restored_choice = _restoring
	_choice_token = choice.token.duplicate()
	_advance.hide()
	var first_available: Button
	for option: Dictionary in choice.options:
		var button := Button.new()
		button.custom_minimum_size.y = 68.0 if option.text.secondary != null else 46.0
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		button.disabled = not option.canSelect
		button.tooltip_text = option.label
		var label := RichTextLabel.new()
		label.add_theme_font_size_override("normal_font_size", 20)
		label.bbcode_enabled = true
		label.fit_content = true
		label.scroll_active = false
		label.mouse_filter = Control.MOUSE_FILTER_IGNORE
		button.add_child(label)
		label.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		label.offset_left = 16.0
		label.offset_top = 9.0
		label.offset_right = -16.0
		label.offset_bottom = -9.0
		write_text(label, option.text.primary)
		if option.text.secondary != null:
			label.newline()
			label.push_color(Color("#c6beb0"))
			_append_text(label, option.text.secondary)
			label.pop()
		if button.disabled:
			label.modulate.a = 0.5
		elif first_available == null:
			first_available = button
		_choices.add_child(button)
		label.resized.connect(_fit_choice.bind(button, label), CONNECT_DEFERRED)
		_fit_choice.call_deferred(button, label)
		button.pressed.connect(_submit_choice.bind(option.id, _choice_token))
	_choices.show()
	_dialogue.show()
	if first_available != null:
		first_available.grab_focus()


func _fit_choice(button: Button, label: RichTextLabel) -> void:
	if is_instance_valid(button) and button.is_inside_tree() and label.size.x > 0:
		# Force reflow at the final width. Godot 4.2 can cache one character
		# per row while a newly added choice still has a zero-width parent.
		label.get_line_count()
		button.custom_minimum_size.y = maxf(46.0, label.get_content_height() + 18.0)


func _submit_choice(option_id: String, token: Dictionary) -> void:
	if token != _choice_token or token != player.current_token():
		return
	_clear_choices()
	_advance.show()
	player.submit_choice(option_id, token)


func _clear_choices() -> void:
	_choices.hide()
	_choice_token = {}
	for button in _choices.get_children():
		_choices.remove_child(button)
		button.queue_free()


func _request_evaluations(requests: Array) -> void:
	evaluation_requested.emit(requests)


func _dispatch_tags(dispatch: Dictionary) -> void:
	var line_number: int = dispatch.lineNumber
	for tag: Dictionary in dispatch.tags:
		match _tag_name(tag):
			"playbgm":
				_play_bgm(tag, line_number)
			"setbgmvolume":
				var volume := _number(_argument(tag, "volume", 0, 0.8), 0.8)
				var seconds := _number(_argument(tag, "seconds", -1, 0.0), 0.0)
				_change_bgm_volume(volume, seconds)
			"pausebgm":
				if _bgm.playing and not _bgm.stream_paused:
					_paused_position = _bgm.get_playback_position()
					_bgm.stream_paused = true
			"stopbgm":
				_fade_bgm_out(_number(_argument(tag, "seconds", 0, 0.0), 0.0))
	var payload: Variant = dispatch.currentPayload
	if dispatch.isMain and (payload == null or payload.stepType == 1) and _has_tag(dispatch.tags, "portrait"):
		# A directive's tag batch may precede both the payload and the previous line's retirement.
		var token: Dictionary = player.current_token()
		var tags: Array = dispatch.tags if payload == null else payload.tags
		_apply_directive_portraits.call_deferred(token, tags)


func _apply_directive_portraits(token: Dictionary, tags: Array) -> void:
	if _view_is_live() and _line_token != token and player.current_token() == token:
		_apply_portraits(tags)


func _apply_portraits(tags: Array) -> void:
	var left := ""
	var right := ""
	for tag: Dictionary in tags:
		if _tag_name(tag) != "portrait":
			continue
		var portrait := _string_value(_argument(tag, "id", 0, ""))
		match _string_value(_argument(tag, "side", 1, "left")).to_lower():
			"left": left = portrait
			"right": right = portrait
			_: push_warning("Ktory Minimal UI portrait side must be left or right.")
	_show_portrait(_left_portrait, left)
	_show_portrait(_right_portrait, right)


func _show_portrait(slot: TextureRect, portrait_id: String) -> void:
	var texture: Texture2D
	if not portrait_id.is_empty() and portrait_id.to_lower() != "none":
		texture = portraits.get(portrait_id) as Texture2D
		if texture == null:
			push_warning("Ktory Minimal UI has no portrait '%s'." % portrait_id)
	if _portrait_targets.get(slot) == texture:
		return
	_portrait_targets[slot] = texture
	var previous: Tween = _portrait_tweens.get(slot)
	if previous != null:
		previous.kill()
	var transition := create_tween()
	_portrait_tweens[slot] = transition
	if texture == null:
		transition.tween_property(slot, "modulate:a", 0.0, 0.2)
		transition.tween_callback(func() -> void: slot.texture = null)
	else:
		if slot.texture != texture:
			slot.texture = texture
			slot.modulate.a = 0.0
		transition.tween_property(slot, "modulate:a", 1.0, 0.25)


func _fade_lyrics(alpha: float) -> void:
	if _lyric_fade != null:
		_lyric_fade.kill()
	_lyric_fade = create_tween()
	_lyric_fade.tween_property(_lyrics, "modulate:a", alpha, 0.2)
	if alpha == 0.0:
		_lyric_fade.tween_callback(_lyrics.hide)


func _play_bgm(tag: Dictionary, line_number: int) -> void:
	var track := _string_value(_argument(tag, "track", 0, ""))
	var stream := audio_tracks.get(track) as AudioStream
	if stream == null:
		push_warning("Ktory Minimal UI line %d has no BGM '%s'." % [line_number, track])
		return
	var already_playing := _bgm.playing and track == _bgm_track
	_cancel_bgm_fade()
	if not already_playing:
		_stop_bgm()
		_bgm_track = track
		# Loop settings belong to this player, never the shared project asset.
		_bgm.stream = stream.duplicate() as AudioStream
	var loop: Variant = _argument(tag, "loop", -1, false)
	_set_loop(_bgm.stream, loop is bool and loop)
	_change_bgm_volume(_number(_argument(tag, "volume", -1, 0.8), 0.8), 0.0)
	_bgm.stream_paused = false
	if not already_playing:
		_bgm.play()


func _set_loop(stream: AudioStream, enabled: bool) -> void:
	if stream is AudioStreamMP3 or stream is AudioStreamOggVorbis:
		stream.set("loop", enabled)
	elif stream is AudioStreamWAV:
		var wav := stream as AudioStreamWAV
		wav.loop_mode = AudioStreamWAV.LOOP_FORWARD if enabled else AudioStreamWAV.LOOP_DISABLED
		if enabled and wav.loop_end <= wav.loop_begin:
			wav.loop_end = int(wav.get_length() * wav.mix_rate)


func music_position() -> Variant:
	if _bgm.stream == null or not _bgm.playing:
		return null
	if _bgm.stream_paused:
		return _paused_position
	return _bgm.get_playback_position()


func _update_audio_clock() -> void:
	var token: Dictionary = player.current_token()
	var session_id: String = token.get("sessionId", "")
	if session_id.is_empty():
		_clock_session = ""
		return
	var position: Variant = music_position()
	if session_id != _clock_session or position != _last_music_position:
		_clock_session = session_id
		_last_music_position = position
		player.update_clocks(session_id, {CLOCK_SOURCE: position})


func _reset_clock(source_name: String) -> void:
	if source_name == CLOCK_SOURCE and _bgm.playing:
		_paused_position = 0.0
		_bgm.seek(0.0)
		_clock_session = ""


func _change_bgm_volume(volume: float, seconds: float) -> void:
	_cancel_bgm_fade()
	var target := linear_to_db(clampf(volume, 0.0001, 1.0))
	if seconds <= 0.0:
		_bgm.volume_db = target
	else:
		_bgm_fade = create_tween()
		_bgm_fade.tween_property(_bgm, "volume_db", target, seconds)


func _fade_bgm_out(seconds: float) -> void:
	if seconds <= 0.0 or not _bgm.playing:
		_stop_bgm()
		return
	_cancel_bgm_fade()
	_bgm_fade = create_tween()
	_bgm_fade.tween_property(_bgm, "volume_db", -80.0, seconds)
	_bgm_fade.tween_callback(func() -> void:
		_bgm_fade = null
		_stop_bgm()
	)


func _cancel_bgm_fade() -> void:
	if _bgm_fade != null:
		_bgm_fade.kill()
		_bgm_fade = null


func _stop_bgm() -> void:
	_cancel_bgm_fade()
	_bgm.stop()
	_bgm.stream_paused = false
	_bgm.stream = null
	_bgm_track = ""
	_paused_position = 0.0


func _on_completed() -> void:
	_end_pending = true
	_advance.hide()
	_finish_if_ready()


func _finish_if_ready() -> void:
	if not _end_pending or _visible_tracks.values().has(true):
		return
	_end_pending = false
	_clear_stage()
	_fade_bgm_out(0.45)
	_update_end_labels()
	_end_panel.show()
	%Replay.grab_focus()


func _update_end_labels() -> void:
	var language := primary_language if not primary_language.is_empty() else _last_language
	if language.begins_with("zh"):
		%EndTitle.text = "演出结束"
		%Replay.text = "重新开始"
	elif language.begins_with("ja"):
		%EndTitle.text = "終演"
		%Replay.text = "最初から"
	else:
		%EndTitle.text = "The End"
		%Replay.text = "Replay"


func _on_stopped() -> void:
	if not _view_is_live():
		return
	_end_pending = false
	_clear_stage()
	_stop_bgm()
	_end_panel.hide()
	_start_panel.show()


func _on_error(message: String) -> void:
	%Error.text = message
	%Error.show()
	if player.current_token().get("sessionId", "").is_empty():
		_on_stopped()


func _clear_stage() -> void:
	_clear_choices()
	_dialogue.hide()
	_advance.hide()
	_main_track = ""
	_lyric_track = ""
	_line_token = {}
	_visible_tracks.clear()
	_print_method = ""
	_lyric_primary.clear()
	_lyric_secondary.clear()
	_fade_lyrics(0.0)
	_apply_portraits([])


func _view_is_live() -> bool:
	# Player also signals stop while the scene tree is tearing down.
	return is_instance_valid(_dialogue) and _dialogue.is_inside_tree()


static func _has_tag(tags: Array, name: String) -> bool:
	for tag: Dictionary in tags:
		if _tag_name(tag) == name:
			return true
	return false


static func _tag_name(tag: Dictionary) -> String:
	return _string_value(tag.get("name")).to_lower()


static func _argument(tag: Dictionary, name: String, index: int, fallback: Variant) -> Variant:
	var named: Dictionary = tag.get("namedArgs", {})
	for key: String in named:
		if key.to_lower() == name:
			return named[key]
	var positional: Array = tag.get("positionalArgs", [])
	if index >= 0 and index < positional.size():
		return positional[index]
	return fallback


static func _number(value: Variant, fallback: float) -> float:
	return float(value) if value is float or value is int else fallback


static func _string_value(value: Variant) -> String:
	return "" if value == null else str(value)
