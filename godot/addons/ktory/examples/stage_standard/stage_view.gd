extends Control
## Coordinates are fractions of the visible canvas. Only this node is transformed by the camera.

const SLOTS := {"left": 0.22, "center": 0.5, "right": 0.78}
const Preset := preload("stage_animation.gd")
var _samplers := {}
var assets: RefCounted
var ui: Control
var lower: ColorRect
var upper: ColorRect
var flash: ColorRect
var curtain: ColorRect
var reduced := false
var state := {}
var pictures := {}
var cast := {}
var tweens := {}
var motions := {}
var pan := 0.0
var tint := Color.TRANSPARENT
var zoom := Vector3(1, 0.5, 0.5)
var shake := Vector2.ZERO
var rng := RandomNumberGenerator.new()


func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	resized.connect(_camera)


func register_animation(name: String, sampler: Callable) -> void:
	_samplers[name.to_lower()] = sampler


func animation_sampler(name: String) -> Callable:
	return _samplers.get(name.to_lower(), Callable())


func _sample(clip: Dictionary, t: float, opacity: float) -> Dictionary:
	var sampler := animation_sampler(clip.custom.name) if clip.has("custom") else Callable()
	return Preset.sample(clip, t, opacity, sampler)


func _animate(key: String, seconds: float, action: Callable) -> void:
	if tweens.has(key):
		tweens[key].kill()
		tweens.erase(key)
	if reduced or seconds <= 0.0:
		action.call(1.0)
		return
	action.call(0.0)
	var tween := create_tween()
	tweens[key] = tween
	tween.tween_method(action, 0.0, 1.0, seconds)
	tween.tween_callback(func(): tweens.erase(key))


func finish() -> void:
	# Panning follows the background, not individual advances.
	for key: String in tweens.keys():
		if key != "pan" and tweens.has(key):
			tweens[key].custom_step(1.0e20)


func clear() -> void:
	for tween: Tween in tweens.values():
		tween.kill()
	tweens.clear()
	state = {}
	pictures.clear()
	cast.clear()
	motions.clear()
	pan = 0.0
	tint = Color.TRANSPARENT
	zoom = Vector3(1, 0.5, 0.5)
	shake = Vector2.ZERO
	for layer: ColorRect in [lower, upper, flash, curtain]:
		layer.color = Color.TRANSPARENT
	_set_ui(1.0, 1.0, Vector2.ZERO)
	_camera()
	queue_redraw()


func _camera() -> void:
	pivot_offset = size * Vector2(zoom.y, zoom.z)
	scale = Vector2.ONE * zoom.x
	position = shake * size.y


func _overlay(key: String, layer: ColorRect, item: Dictionary) -> void:
	var goal := Color(item.get("color", "#000000"), item.opacity)
	var initial := layer.color if layer.color.a > 0.0 else Color(goal, 0)
	_animate(key, item.get("seconds", 0.0), func(t: float): layer.color = initial.lerp(goal, t))


func _set_ui(alpha: float, factor: float, offset: Vector2) -> void:
	ui.modulate.a = alpha
	ui.pivot_offset = size * 0.5
	ui.scale = Vector2.ONE * factor
	# Preserve the full-rect anchors even while the text temporarily grows taller.
	var shift := size * offset
	ui.offset_left = shift.x
	ui.offset_top = shift.y
	ui.offset_right = shift.x
	ui.offset_bottom = shift.y


func _animate_ui(frame: Dictionary, previous: Dictionary, instant: bool) -> void:
	var clip := Preset.for_target(frame, "ui")
	if not instant and clip.is_empty() and state.hidden == previous.get("hidden", false) \
			and state.get("uiScale", 1.0) == previous.get("uiScale", 1.0) \
			and state.get("uiOpacity", 1.0) == previous.get("uiOpacity", 1.0):
		return
	var alpha: float = 0.0 if state.hidden else state.get("uiOpacity", 1.0)
	var factor: float = state.get("uiScale", 1.0)
	var initial := ui.modulate.a
	var initial_scale := ui.scale.x
	_animate("ui", clip.get("seconds", state.uiSeconds), func(t: float):
		if t >= 1.0:
			_set_ui(alpha, factor, Vector2.ZERO)
		elif clip.is_empty():
			_set_ui(lerpf(initial, alpha, t), factor, Vector2.ZERO)
		else:
			var pose := _sample(clip, t, alpha if clip.entering else initial)
			_set_ui(pose.opacity, (factor if clip.entering else initial_scale) * pose.scale, pose.offset))


func apply(frame: Dictionary, instant := false) -> void:
	# The player runs before Tween advances. A new Main beat can arrive on
	# the very frame the old curtain is due to finish.
	if tweens.has("cut") and frame.kind in ["line", "choice", "directive"]:
		tweens.cut.custom_step(1.0e20)
	var previous := state
	state = frame.state
	var changes: Array = frame.changed
	var normal := reduced
	reduced = reduced or instant
	if instant or "tint" in changes:
		var target := Color(state.tint.get("color", "#000000"), state.tint.opacity)
		var origin := tint if tint.a > 0 else Color(target, 0)
		_animate("tint", state.tint.get("seconds", 0), func(t: float):
			tint = origin.lerp(target, t)
			queue_redraw())
	if instant or "fadeout" in changes or "fadein" in changes:
		var cover: bool = state.mask.get("coverUI", false)
		(lower if cover else upper).color = Color.TRANSPARENT
		_overlay("mask", upper if cover else lower, state.mask)
	if instant or "camerazoom" in changes:
		var start := zoom
		var goal := Vector3(state.camera.scale * 0.01, state.camera.x * 0.01, state.camera.y * 0.01)
		_animate("camera", state.camera.get("seconds", 0), func(t: float):
			zoom = start.lerp(goal, smoothstep(0.0, 1.0, t))
			_camera())
	_animate_ui(frame, previous, instant)
	var bg_change := instant or "bg" in changes or "bgclear" in changes
	var cg_change := instant or "cg" in changes or "cgclear" in changes
	var cut := {}
	for key: String in ["bg", "cg"]:
		if not (bg_change if key == "bg" else cg_change):
			continue
		var item: Dictionary = state[key]
		if not reduced and item.get("transition") in ["black", "white"] and item.seconds > cut.get("seconds", 0):
			cut = item
	if not cut.is_empty():
		var swapped := [false]
		var color := Color(cut.transition)
		_animate("cut", cut.seconds, func(t: float):
			curtain.color = Color(color, 1.0 - absf(2.0 * t - 1.0))
			if t >= 0.5 and not swapped[0]:
				swapped[0] = true
				_scene(frame, previous, bg_change, cg_change, true))
	elif not tweens.has("cut") or bg_change or cg_change:
		if tweens.has("cut"):
			tweens.cut.custom_step(1.0e20)
		_scene(frame, previous, bg_change, cg_change, reduced)
	if not reduced:
		for shot: Dictionary in frame.shots:
			_shot(shot)
	reduced = normal


func _scene(frame: Dictionary, previous: Dictionary, bg_change: bool, cg_change: bool, immediate: bool) -> void:
	var target: Dictionary = frame.state
	if bg_change:
		_picture("bg", target.bg, immediate)
	if cg_change:
		_picture("cg", target.cg, immediate)
	var old_pan: Variant = previous.get("pan")
	var motion: Variant = target.pan
	if bg_change or motion != old_pan:
		if tweens.has("pan"):
			tweens.pan.kill()
			tweens.erase("pan")
		if bg_change or motion == null:
			pan = 0
		if motion != null and not motion.stopped:
			if bg_change or old_pan == null or old_pan.direction != motion.direction or old_pan.seconds != motion.seconds:
				pan = 0.0
			resume_pan(pan)
	for side: String in SLOTS:
		var item: Variant = target.portraits.get(side)
		var old: Dictionary = cast.get(side, {})
		var old_item: Variant = old.get("item")
		var clip := Preset.for_target(frame, side)
		if clip.is_empty() and item == old_item:
			continue
		# An automatic directive can be followed by a speaking expression in the same frame.
		# Swap the face without restarting the entrance.
		if clip.is_empty() and old.has("clip") and old.clip.entering and old.t < 1.0 \
				and item != null and old_item != null and item.id == old_item.id \
				and item.has("speaker") and item.speaker == old_item.get("speaker"):
			old.item = item
			old.texture = assets.find("portrait", item)
			continue
		var duration := 0.3
		var swap: bool = old_item != null and item != null and (old_item.id != item.id or old_item.expression != item.expression)
		if item == null:
			duration = frame.portraitExit.get(side, 0.25)
		elif swap:
			duration = 0.15
		var slot := {"item": item, "texture": assets.find("portrait", item) if item != null else null, "old": old, "swap": swap}
		if not clip.is_empty():
			slot.clip = clip
			duration = clip.seconds
		cast[side] = slot
		_animate(side, 0.0 if immediate else duration, func(t: float):
			slot.t = t
			if t >= 1.0:
				slot.old = {}
				slot.erase("clip")
			queue_redraw())
	queue_redraw()


func resume_pan(progress: float) -> void:
	pan = 0.0 if reduced else progress
	if not reduced and state.pan != null and not state.pan.stopped:
		_animate("pan", state.pan.seconds * (1.0 - progress), func(t: float):
			pan = lerpf(progress, 1.0, t)
			queue_redraw())


func _picture(key: String, item: Dictionary, immediate: bool) -> void:
	var old: Dictionary = pictures.get(key, {})
	var picture := {"item": item, "texture": assets.find(key, item), "old": old, "pan": pan}
	pictures[key] = picture
	_animate(key, 0.0 if immediate else item.get("seconds", 0), func(t: float):
		picture.t = t
		if t >= 1.0:
			picture.old = {}
		queue_redraw())


func _shot(fx: Dictionary) -> void:
	match fx.name:
		"flash":
			_animate("flash", fx.seconds, func(t: float): flash.color = Color(fx.color, (1.0 - t) * (1.0 - t)))
		"shake":
			_animate("shake", fx.seconds, func(t: float):
				shake = Vector2.from_angle(rng.randf() * TAU) * fx.strength * 0.04 * (1.0 - t)
				_camera())
		"portraitmotion":
			_animate("motion" + fx.side, fx.seconds, func(t: float):
				var pulse := sin(PI * t)
				match fx.motion:
					"hop": motions[fx.side] = Vector2(0, -0.04 * pulse)
					"nod": motions[fx.side] = Vector2(0, 0.03 * pulse)
					"shiver": motions[fx.side] = Vector2(0.009 * sin(16 * PI * t) * pulse, 0)
					"flinch": motions[fx.side] = Vector2(-0.02 if fx.side == "left" else 0.02, 0.012) * sin(PI * sqrt(t))
				queue_redraw())


func _draw() -> void:
	if state.is_empty() or size.x <= 0 or size.y <= 0:
		return
	_draw_picture("bg")
	if not pictures.has("cg") or pictures.cg.item.id.is_empty() or pictures.cg.t < 1.0:
		for side: String in cast:
			_draw_slot(side, cast[side])
	_draw_picture("cg")
	draw_rect(Rect2(Vector2.ZERO, size), tint)


func _draw_picture(key: String) -> void:
	if not pictures.has(key):
		return
	var p: Dictionary = pictures[key]
	var wipe: bool = p.item.get("transition") == "wipe"
	var empty: bool = p.item.id.is_empty()
	if not p.old.is_empty():
		_art(p.old, (1.0 - p.t) if empty else 1.0, "", 1.0, null)
	if not empty:
		_art(p, 1.0 if wipe else p.t, p.item.get("from", "left") if wipe else "", p.t, state.pan if key == "bg" else null)


func _art(p: Dictionary, alpha: float, wipe: String, t: float, movement: Variant) -> void:
	if p.item.id.is_empty():
		return
	var texture: Texture2D = p.texture
	if texture == null:
		_placeholder(p.item.id, Rect2(Vector2.ZERO, size), alpha, false)
		return
	var source := texture.get_size()
	var ratio := maxf(size.x / source.x, size.y / source.y)
	var span := source - size / ratio
	var start := span * 0.5
	if movement != null:
		match movement.direction:
			"left": start.x = span.x * pan
			"right": start.x = span.x * (1.0 - pan)
			"up": start.y = span.y * pan
			"down": start.y = span.y * (1.0 - pan)
	var dest := Rect2(Vector2.ZERO, size)
	match wipe:
		"left": dest.size.x *= t
		"right":
			dest.position.x = size.x * (1.0 - t)
			dest.size.x *= t
		"up": dest.size.y *= t
		"down":
			dest.position.y = size.y * (1.0 - t)
			dest.size.y *= t
	draw_texture_rect_region(texture, dest, Rect2(start + dest.position / ratio, dest.size / ratio), Color(Color.WHITE, alpha))


func _draw_slot(side: String, slot: Dictionary) -> void:
	var old: Variant = slot.old.get("item")
	var t: float = slot.t
	var item: Variant = slot.item
	if slot.has("clip"):
		var actor: Dictionary = slot if slot.clip.entering else slot.old
		var source: Variant = actor.get("item")
		if source != null:
			var pose := _sample(slot.clip, t, source.get("opacity", 1.0))
			_actor(side, actor, pose.opacity, source.x + pose.offset.x * 100.0,
				source.y + pose.offset.y * 100.0, source.scale * pose.scale)
		return
	if old != null and (item == null or slot.swap):
		_actor(side, slot.old, (1.0 - t) * old.get("opacity", 1.0), old.x, old.y, old.scale)
	if item != null:
		var from: Variant = item if old == null or slot.swap else old
		var rise := 2.0 * (1.0 - t) if old == null else 0.0
		var alpha: float = item.get("opacity", 1.0) * (t if old == null or slot.swap else 1.0)
		_actor(side, slot, alpha, lerpf(from.x, item.x, t), lerpf(from.y, item.y, t) + rise, lerpf(from.scale, item.scale, t))


func _light(side: String, item: Dictionary) -> float:
	if state.speakerSide == side or (state.speakerSide == "" and not item.has("speaker")):
		return 1.0
	return 0.8


func _actor(side: String, slot: Dictionary, alpha: float, x: float, y: float, factor: float) -> void:
	var texture: Texture2D = slot.texture
	var height := size.y * 1.6 * factor / 100.0
	var width := height * (texture.get_size().aspect() if texture else 0.4)
	var point := size * Vector2(SLOTS[side] + x / 100.0, 0.04 + y / 100.0) + size.y * Vector2(motions.get(side, Vector2.ZERO))
	var rect := Rect2(point - Vector2(width * 0.5, 0), Vector2(width, height))
	if texture == null:
		_placeholder(slot.item.id, rect, alpha, true)
		return
	var light := _light(side, slot.item)
	if slot.item.flip:
		rect.size.x *= -1.0
	draw_texture_rect(texture, rect, false, Color(light, light, light, alpha))


func _placeholder(id: String, rect: Rect2, alpha: float, portrait: bool) -> void:
	if portrait:
		draw_circle(rect.position + rect.size * Vector2(0.5, 0.14), rect.size.x * 0.24, Color(0.52, 0.55, 0.6, 0.7 * alpha))
		rect.position.y += rect.size.y * 0.24
	draw_rect(rect, Color(0.18, 0.21, 0.27, 0.75 * alpha))
	draw_string(get_theme_default_font(), rect.position + Vector2(0, size.y * (0.1 if portrait else 0.5)), id, HORIZONTAL_ALIGNMENT_CENTER, rect.size.x, 22, Color(Color.WHITE, alpha))
