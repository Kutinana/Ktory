extends Node

var assets: RefCounted
var channels := {}
var voice: AudioStreamPlayer


func _set_loop(stream: AudioStream, loop: bool) -> void:
	if stream is AudioStreamMP3 or stream is AudioStreamOggVorbis:
		stream.set("loop", loop)
	elif stream is AudioStreamWAV:
		var wav := stream as AudioStreamWAV
		wav.loop_mode = AudioStreamWAV.LOOP_FORWARD if loop else AudioStreamWAV.LOOP_DISABLED
		if loop and wav.loop_end <= wav.loop_begin:
			wav.loop_end = int(wav.get_length() * wav.mix_rate)


func _source(stream: AudioStream, loop: bool, volume: float) -> AudioStreamPlayer:
	var source := AudioStreamPlayer.new()
	source.stream = stream.duplicate()
	source.volume_db = linear_to_db(volume)
	_set_loop(source.stream, loop)
	add_child(source)
	source.play()
	return source


func _remove(source: AudioStreamPlayer) -> void:
	source.stop()
	source.queue_free()


func _fade(source: AudioStreamPlayer, level: float, seconds: float, retire := false) -> void:
	if source.has_meta("fade"):
		var previous: Tween = source.get_meta("fade")
		previous.kill()
	if seconds <= 0.0 or source.stream_paused:
		source.volume_db = linear_to_db(level)
		if retire:
			_remove(source)
		return
	var tween := source.create_tween()
	source.set_meta("fade", tween)
	tween.tween_method(func(v: float): source.volume_db = linear_to_db(v), db_to_linear(source.volume_db), level, seconds)
	if retire:
		tween.tween_callback(_remove.bind(source))


func _channel(kind: String, item: Dictionary, instant: bool, play: bool) -> void:
	var source: AudioStreamPlayer = channels.get(kind)
	var seconds: float = 0.0 if instant else item.seconds
	if source and source.get_meta("track") != item.id:
		_fade(source, 0.0, seconds, true)
		channels.erase(kind)
		source = null
	if item.id.is_empty():
		return
	if source == null:
		var stream: AudioStream = assets.find(kind, item)
		if not stream:
			return
		if kind == "bgm":
			seconds = 0.0
		source = _source(stream, item.loop, 0.0 if seconds > 0.0 else item.volume)
		source.set_meta("track", item.id)
		channels[kind] = source
	else:
		if play and kind == "bgm" and not instant:
			seconds = 0.15
		_set_loop(source.stream, item.loop)
		if play and not source.playing and not source.stream_paused:
			source.play()
	source.stream_paused = item.paused
	_fade(source, item.volume, seconds)


func apply(frame: Dictionary, instant := false) -> void:
	var changed: Array = frame.changed
	if instant or "playbgm" in changed or "pausebgm" in changed or "stopbgm" in changed or "setbgmvolume" in changed:
		_channel("bgm", frame.state.bgm, instant, "playbgm" in changed)
	if instant or "playambience" in changed or "stopambience" in changed:
		_channel("ambience", frame.state.ambience, instant, "playambience" in changed)
	if frame.kind == "line":
		_stop_voice()
	for fx: Dictionary in frame.shots:
		if fx.name not in ["playse", "voice"]:
			continue
		var speech: bool = fx.name == "voice"
		if speech:
			_stop_voice()
		var stream: AudioStream = assets.find("voice" if speech else "se", fx)
		if stream:
			var source := _source(stream, false, fx.volume)
			source.finished.connect(source.queue_free)
			if speech:
				voice = source


func _stop_voice() -> void:
	if is_instance_valid(voice):
		_remove(voice)
	voice = null


func clear() -> void:
	channels.clear()
	voice = null
	for source in get_children():
		_remove(source)


func position_of(kind: String) -> Variant:
	var source: AudioStreamPlayer = channels.get(kind)
	if source and (source.playing or source.stream_paused):
		return source.get_playback_position()
	return null


func seek(kind: String, seconds: Variant) -> void:
	if channels.has(kind) and seconds != null:
		channels[kind].seek(seconds)
