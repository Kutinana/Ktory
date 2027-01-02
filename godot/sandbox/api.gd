extends SceneTree

const CHOICE_SCRIPT := """
#if has_key
  : Open .effect()
#choice
  + [Accept] .select()
    : Inside
    : After
"""

const CLOCK_SCRIPT := """
#.clock(name=cue, source=music.position)
: Ready .at(3, clock=cue)
"""

const MUSIC_TRACKS_SCRIPT := """
#.playBgm("song")
#.clock(name=song, source=music.position)
#.track(source=Lyrics, name=lyrics)
#.track(source=Cues, name=cues)
: Main stays playable
=== Lyrics ===
  : First lyric .at(2, clock=song)
  : Second lyric .at(4, clock=song)
=== Cues ===
  : Cue .at(3, clock=song)
"""

const SNAPSHOT_SCRIPT := """
: First .voice(first)
: Second
"""

const TRACK_SCRIPT := """
@defaultLang: zh
#.clock(name=scene)
#.track(source=Lyrics, name=lyric)
: 主线 .voice(main)
  @en: Main
: 后续
=== Lyrics ===
  : 旁白 .at(1, clock=scene).duration(2).voice(aside)
    @en: Aside
"""

const RESET_SCRIPT := """
#.clock(name=cue, source=music.position)
#.before().resetClock(cue).after()
: Ready .at(3, clock=cue)
"""

const PLAYER_SNAPSHOT_SCRIPT := """
@defaultLang: en
#.track(source=Aside, name=aside)
: Prelude .voice(prelude)
#choice
  + [Take] .picked()
    : Selected
=== Aside ===
  : Retained .voice(aside)
    @ja: 保持
"""

var _failures := 0


func _initialize() -> void:
	call_deferred("_run")


func _run() -> void:
	var tests: Array[Callable] = [
		_test_imported_story, _test_parameterized_values,
		_test_session_choices, _test_session_clocks, _test_session_snapshots,
		_test_session_languages_and_lint, _test_player_tracks, _test_player_reset_order,
		_test_player_reentrant_choice, _test_secondary_refresh_during_printing,
		_test_player_snapshots, _test_player_snapshot_defers_auto, _test_player_batch_limit,
		_test_player_music_tracks, _test_bad_inputs,
	]
	for test in tests:
		_check(test.call() == true, "%s reached its end" % test.get_method())
	_check(await _test_player_process(), "Node process test reached its end")
	if _failures == 0:
		print("KTORY_GODOT_API_OK")
	else:
		push_error("%d Godot API checks failed" % _failures)
	quit(0 if _failures == 0 else 1)


func _test_imported_story() -> bool:
	var path := "res://addons/ktory/examples/interaction/lantern_room.ktr"
	var story := load(path) as KtoryScript
	var source := FileAccess.get_file_as_string(path)
	_check(story != null and not source.is_empty() and story.source == source,
		"Imported Lantern Room matches its .ktr source")
	return true


func _test_parameterized_values() -> bool:
	var source := """
@speaker actor: en="Actor"
  .cue(point(12, 24), animation=fade(from=0.5, to=1), enabled=true)
actor: First
actor: Second .cue("point(12, 24)", animation=instant()).after()
"""
	var player := KtoryPlayer.new()
	player.manual_tick = true
	root.add_child(player)
	var dispatched: Array = []
	player.tags_dispatched.connect(func(dispatch): dispatched.append_array(dispatch.tags))
	player.start(source)
	player.advance(player.current_token())
	player.free()
	_check(dispatched.map(func(tag): return tag.name) == ["cue", "cue", "after"],
		"Nested values are data. Only the outer tags dispatch, with whole-tag overrides")
	if dispatched.size() != 3:
		return false
	var cue: Dictionary = dispatched[0]
	_check(cue.positionalArgs == [{"name": "point", "positionalArgs": [12, 24], "namedArgs": {}}],
		"A positional value is delivered as a dictionary with ordered arguments")
	var fade: Dictionary = cue.namedArgs.animation
	_check(fade.name == "fade" and fade.positionalArgs.is_empty() and cue.namedArgs.enabled == true
		and fade.namedArgs["from"] is float and fade.namedArgs["from"] == 0.5
		and fade.namedArgs.to is int and fade.namedArgs.to == 1,
		"The Variant bridge preserves scalar types and nested argument scopes")
	_check(dispatched[1].positionalArgs == ["point(12, 24)"]
		and dispatched[1].namedArgs == {"animation": {"name": "instant", "positionalArgs": [], "namedArgs": {}}},
		"Quoted text stays literal and an empty preset stays structured")
	var session := KtorySession.new()
	var first := session.start(source)
	_check(_output(first).payload.tags[0] == cue, "Session and player preserve the same nested shape")
	for invalid in ["a(b(c()))", "fade(from=1, FROM=0)", "fade(from=1"]:
		var rejected := session.start("#.cue(animation=" + invalid + ")")
		_check(rejected.has("error") and _deliveries(rejected, "tags").is_empty(),
			"Malformed parameterized value does not dispatch: " + invalid)
	return true


func _test_session_choices() -> bool:
	var session := KtorySession.new()
	var start := session.start(CHOICE_SCRIPT)
	var requests: Array = start.get("evaluationRequests", [])
	_check(requests.size() == 1, "Session prompts the host to resolve the condition")
	if requests.size() != 1:
		return false
	_check(start.status == "WaitingForEvaluation" and _deliveries(start, "output").is_empty(),
		"An unresolved host condition suspends output")
	var paused := session.step(start.token)
	_check(paused.status == "WaitingForEvaluation" and _deliveries(paused, "output").is_empty(),
		"Advance cannot bypass a pending condition")
	var incomplete := session.provide_evaluations(start.sessionId, {})
	_check(incomplete.status == "WaitingForEvaluation"
		and _deliveries(incomplete, "output").is_empty(), "The condition still waits for its answer")
	var answer := {str(requests[0].requestId): true}
	var resolved := session.provide_evaluations(start.sessionId, answer)
	_check(_content(_output(resolved)) == "Open", "Evaluation enters the matching branch")
	_check(_deliveries(resolved, "tags").size() == 1, "Branch tag dispatches once")

	var menu := session.step(resolved.token)
	var choice: Variant = _output(menu).get("choice")
	_check(choice is Dictionary, "Stepping from a line can present a choice")
	if not choice is Dictionary:
		return false
	var options: Array = choice.get("options", [])
	_check(options.size() == 1, "The menu presents the single available option")
	if options.size() != 1:
		return false
	var branch := session.submit_choice(options[0].id, menu.token)
	_check(_content(_output(branch)) == "Inside", "Choice submit stops on the first branch line")
	var duplicate := session.submit_choice(options[0].id, menu.token)
	_check(_deliveries(duplicate, "output").is_empty(), "Consumed menu token cannot advance a line")
	_check(_deliveries(duplicate, "tags").is_empty(), "Consumed menu token cannot replay tags")
	_check(_content(_output(session.step(branch.token))) == "After", "Branch advances on the next input")
	return true


func _test_session_clocks() -> bool:
	var session := KtorySession.new()
	var start := session.start(CLOCK_SCRIPT)
	session.step(start.token)
	var below := session.update_clocks(0.0, {"music.position": 2.0}, start.sessionId)
	_check(below.is_empty(), "Below-threshold sample takes the empty clock return path")
	_check(session.update_clocks(0.25, {}, start.sessionId).is_empty(), "No-output polls stay empty")
	var invalid := session.update_clocks(0.0, {"music.position": "3"}, start.sessionId)
	_check(invalid.has("error"), "Nonnumeric clock position yields a contract error")
	_check(session.update_clocks(0.0, {}, start.sessionId).is_empty(), "Bad sample leaves the gate closed")
	var threshold := session.update_clocks(0.0, {"music.position": 3.0}, start.sessionId)
	_check(_content(_output(threshold)) == "Ready", "Threshold sample releases the gate")

	var restarted := session.start(CLOCK_SCRIPT)
	session.step(restarted.token)
	var stale := session.update_clocks(0.0, {"music.position": 10.0}, start.sessionId)
	_check(_deliveries(stale, "output").is_empty(), "Old session cannot inject samples into a restarted clock")
	_check(session.update_clocks(0.0, {}, restarted.sessionId).is_empty(), "Restart clears clock samples")
	return true


func _test_session_snapshots() -> bool:
	var session := KtorySession.new()
	var initial := session.start(SNAPSHOT_SCRIPT)
	var saved := session.save_snapshot()
	var snapshot: String = saved.get("snapshot", "")
	_check(not snapshot.is_empty(), "Session saves a serialized snapshot")
	if snapshot.is_empty():
		return false

	var second := session.step(initial.token)
	_check(_content(_output(second)) == "Second", "Session advances before restoring")
	var restored := session.load_snapshot(snapshot)
	_check(_content(_output(restored)) == "First", "Restore emits the original active line")
	_check(_deliveries(restored, "tags").is_empty(), "Restoring the line does not replay its tag")
	_check(restored.get("sessionId") != initial.sessionId, "Restore replaces the session identity")
	_check(_deliveries(session.step(initial.token), "output").is_empty(), "Token from before restore is stale")

	var fresh := KtorySession.new()
	var fresh_result := fresh.load_snapshot(snapshot, SNAPSHOT_SCRIPT)
	_check(_content(_output(fresh_result)) == "First", "Fresh RefCounted restores from source and snapshot")
	_check(_deliveries(fresh_result, "tags").is_empty(), "Fresh restore does not execute the opening tag")

	var broken := session.load_snapshot("{invalid")
	_check(broken.has("error"), "Bad snapshot returns an error")
	_check(_content(_output(session.step(restored.token))) == "Second", "Bad snapshot preserves the live session")
	return true


func _test_session_languages_and_lint() -> bool:
	var files := {"main.ktr": "-> missing.ktr"}
	var full: Dictionary = Ktory.inspect_project(files, "main.ktr")
	var imported: Dictionary = Ktory.inspect_project(files, "main.ktr", false)
	_check(full.has("files") and full.has("definitions"), "Editor inspection includes navigation by default")
	_check(not imported.has("files") and not imported.has("definitions"), "Import skips navigation")
	_check(imported.diagnostics == full.diagnostics and imported.diagnostics.size() == 1, "Import preserves diagnostics")
	var session := KtorySession.new()
	var source := "@defaultLang: zh\n: 主线 .voice(cue)\n  @en: Translation"
	var initial := session.start(source, "", "zh")
	var refreshed := session.set_languages("zh", "en", initial.sessionId)
	_check(_content(_output(refreshed), "secondary") == "Translation", "Session returns secondary locale")
	_check(initial.token == refreshed.token, "Session language change keeps the presentation identity")
	_check(_deliveries(refreshed, "tags").is_empty(), "Session language choice never replays tags")
	var swapped := session.set_languages("en", "zh", initial.sessionId)
	_check(_content(_output(swapped)) == "Translation" and _content(_output(swapped), "secondary") == "主线",
		"Swapping primary and secondary refreshes both text channels")
	_check(initial.token == swapped.token and _deliveries(swapped, "tags").is_empty(),
		"Primary hot-switch keeps its token and never replays tags")
	var original := session.start("@speaker saki: zh=祥子\nsaki: Original .voice(cue)\n  @en: Translation")
	var line: Dictionary = _output(original).payload
	_check(line.text.primary.requestedLanguage == null and line.text.primary.actualLanguage == null,
		"An untagged original has no request or language without a script default")
	_check(line.speakerName.primary.actualLanguage == "zh", "The name retains its own language")
	var translated := session.set_languages("en", "", original.sessionId)
	_check(_content(_output(translated)) == "Translation", "Explicit request selects a translation")
	var cleared := session.set_languages("", "", original.sessionId)
	var restored: Dictionary = _output(cleared).payload
	_check(restored.content == "Original" and restored.requestedLanguage == null and restored.actualLanguage == null,
		"Clearing the request restores the untagged original")
	_check(original.token == cleared.token and _deliveries(cleared, "tags").is_empty(),
		"Clearing the request preserves the token without replaying tags")
	var diagnostics := session.lint(": Good\n-> Missing")
	_check(
		diagnostics.size() == 1 and diagnostics[0].line == 2 and "Missing" in diagnostics[0].message,
		"Session lint returns a source line and diagnostic message"
	)
	return true


func _test_player_tracks() -> bool:
	var player := KtoryPlayer.new()
	player.manual_tick = true
	player.auto_complete_printing = false
	root.add_child(player)
	var visible := {}
	var hidden: Array = []
	var order: Array = []
	var refreshed := {}
	var dispatched: Array = []
	player.line_shown.connect(func(track_id, line):
		visible[track_id] = line
		order.append("show:" + String(track_id))
	)
	player.line_hidden.connect(func(track_id):
		hidden.append(track_id)
		order.append("hide:" + String(track_id))
	)
	player.line_refreshed.connect(func(track_id, line): refreshed[track_id] = line)
	player.tags_dispatched.connect(func(dispatch): dispatched.append_array(dispatch.tags))
	player.completed.connect(func(): order.append("completed"))
	player.stopped.connect(func(): order.append("stopped"))

	player.start(TRACK_SCRIPT, "", "zh", "")
	var main_token := player.current_token()
	_check(visible.size() == 1 and visible.has("root"), "Start drives invisible directives to the Main line")
	player.tick(1.0)
	_check(visible.size() == 2, "Tick releases the auxiliary line at its named clock gate")
	if visible.size() != 2 or not visible.has("root"):
		player.free()
		return false
	var aux_id: Variant
	for track_id in visible:
		if track_id != "root":
			aux_id = track_id
	var aux_token: Dictionary = visible[aux_id].token
	_check(_content(visible[aux_id]) == "旁白", "Auxiliary text is routed separately from Main")
	var tag_count := dispatched.size()
	var voice_cues := dispatched.filter(func(tag): return tag.name == "voice")
	_check(voice_cues.map(func(tag): return tag.positionalArgs[0]) == ["main", "aside"],
		"Main and auxiliary host tags dispatch exactly once each")
	player.tick(3.0)
	_check(hidden.is_empty(), "Duration does not elapse while auxiliary is printing")

	player.set_languages("zh", "en")
	_check(refreshed.size() == 2, "Language update refreshes Main and retained auxiliary lines")
	_check(_content(refreshed.get("root", {}), "secondary") == "Main", "Main receives the new secondary text")
	_check(_content(refreshed.get(aux_id, {}), "secondary") == "Aside", "Retained auxiliary receives its translation")
	_check(dispatched.size() == tag_count, "Language change does not replay tags")
	_check(player.current_token() == main_token, "Language change preserves presentation token")

	player.notify_printing_finished(aux_token)
	player.tick(1.0)
	_check(hidden.is_empty(), "Auxiliary remains visible before duration expires")
	player.tick(1.0)
	_check(hidden == [aux_id], "Auxiliary hide signal follows its own printing and duration")
	refreshed.clear()
	player.set_languages("zh", "")
	_check(not refreshed.has(aux_id), "Language refresh cannot revive an expired line")

	player.notify_printing_finished(main_token)
	player.advance(main_token)
	_check(_content(visible.get("root", {})) == "后续", "Main advances after its own printing completes")
	_check(order.slice(-2) == ["hide:root", "show:root"], "Replacing a line hides it before the next show")
	var new_token := player.current_token()
	player.advance(main_token)
	_check(player.current_token() == new_token, "Old line cannot advance the replacement")
	player.notify_printing_finished(new_token)
	player.advance(new_token)
	_check(order.back() == "completed", "Natural completion is signaled once after the final line")
	_check(hidden == [aux_id, "root"], "Natural completion preserves the last line's display")
	player.stop()
	_check(order.back() == "stopped", "Explicit stop has a separate signal")
	player.free()
	return true


func _test_player_reset_order() -> bool:
	var player := KtoryPlayer.new()
	player.manual_tick = true
	root.add_child(player)
	var events: Array = []
	player.tags_dispatched.connect(func(dispatch):
		for tag in dispatch.tags:
			if tag.name in ["before", "after"]:
				events.append(tag.name)
	)
	player.clock_reset_requested.connect(func(source_name):
		events.append(String(source_name))
		player.update_clocks(player.current_token().sessionId, {source_name: 3.0})
	)
	player.line_shown.connect(func(_track_id, line): events.append(_content(line)))
	player.start(RESET_SCRIPT)
	_check(
		events == ["before", "music.position", "after", "Ready"],
		"Reset signal stays between adjacent tags, and a synchronous fresh sample releases the gate"
	)
	player.free()
	return true


func _test_player_music_tracks() -> bool:
	var player := KtoryPlayer.new()
	player.manual_tick = true
	root.add_child(player)
	var lines: Array = []
	var music_tags: Array = []
	player.line_shown.connect(func(_track_id, line):
		lines.append([line.trackName, _content(line)])
	)
	player.tags_dispatched.connect(func(dispatch):
		for tag in dispatch.tags:
			if tag.name == "playBgm":
				music_tags.append_array(tag.positionalArgs)
	)
	player.start(MUSIC_TRACKS_SCRIPT)
	var main_token := player.current_token()
	var session_id: String = main_token.sessionId
	var main_line: Array = lines.duplicate()
	_check(music_tags == ["song"] and main_line.size() == 1
		and main_line[0][1] == "Main stays playable", "BGM command dispatches while both auxiliary gates wait")
	player.tick(10.0)
	player.update_clocks(session_id, {"music.position": 1.9})
	_check(lines == main_line, "Engine delta and a sub-threshold position cannot satisfy the BGM gate")
	player.update_clocks(session_id, {"music.position": 2.0})
	_check(lines.slice(1) == [["lyrics", "First lyric"]],
		"The first music sample releases just the lyric at its threshold")
	player.update_clocks(session_id, {"music.position": null})
	player.tick(10.0)
	_check(lines.size() == 2, "Removing an unavailable BGM sample leaves both pending gates closed")
	player.update_clocks(session_id, {"music.position": 3.0})
	player.update_clocks(session_id, {"music.position": 4.0})
	_check(lines.slice(1) == [["lyrics", "First lyric"], ["cues", "Cue"], ["lyrics", "Second lyric"]],
		"Each track follows its own cue threshold on the shared BGM clock")
	_check(player.current_token() == main_token and music_tags == ["song"],
		"Audio and lyrics updates leave Main input ownership intact and emit no duplicate BGM tag")
	player.free()
	return true


func _test_bad_inputs() -> bool:
	var player := KtoryPlayer.new()
	player.manual_tick = true
	root.add_child(player)
	var errors: Array[String] = []
	var lines: Array = []
	player.error.connect(func(message): errors.append(message))
	player.line_shown.connect(func(_track_id, line): lines.append(_content(line)))
	player.start(CLOCK_SCRIPT)
	var original_token := player.current_token()
	var session_id: String = original_token.sessionId
	player.advance({"sessionId": session_id, "presentationId": "broken"})
	player.tick(-1.0)
	player.tick(INF)
	player.update_clocks(session_id, {"music.position": "3"})
	player.update_clocks(session_id, {"music.position": NAN})
	player.provide_evaluations(session_id, {"0": "not a boolean"})
	_check(errors.size() == 6 and errors.all(func(message): return not message.is_empty()),
		"Malformed tokens, invalid delta and clock values, and bad answers report errors to GDScript")
	_check(lines.is_empty() and player.current_token() == original_token,
		"Rejected input preserves the current gate and session")
	player.update_clocks(session_id, {"music.position": 3.0})
	_check(lines == ["Ready"], "The same player still advances after invalid input")
	player.free()
	return true


func _test_player_reentrant_choice() -> bool:
	var player := KtoryPlayer.new()
	player.manual_tick = true
	root.add_child(player)
	var events: Array = []
	player.line_shown.connect(func(_track_id, line): events.append(_content(line)))
	player.evaluation_requested.connect(func(requests):
		var request: Dictionary = requests[0]
		events.append("evaluation")
		player.provide_evaluations(request.sessionId, {str(request.requestId): true})
	)
	player.choices_presented.connect(func(choice):
		events.append("choice")
		player.submit_choice(choice.options[0].id, choice.token)
	)
	player.error.connect(func(message): events.append("error:" + String(message)))
	player.start(CHOICE_SCRIPT)
	_check(events == ["evaluation", "Open"], "Synchronous host evaluation resumes after the signal batch")
	player.advance(player.current_token())
	_check(events == ["evaluation", "Open", "choice", "Inside"], "Synchronous choice submit stops on first branch line")
	player.start("-> Missing")
	var last := String(events.back()) if not events.is_empty() else ""
	_check(
		last.begins_with("error:") and "Missing" in last,
		"Invalid story reports its original script error through the player signal"
	)
	player.free()
	return true


func _test_secondary_refresh_during_printing() -> bool:
	var player := KtoryPlayer.new()
	player.manual_tick = true
	player.auto_complete_printing = false
	root.add_child(player)
	var lines: Array = []
	player.line_shown.connect(func(_track_id, line): lines.append(_content(line)))
	var source := "@defaultLang: zh\n: Main .next(1)\n  @en: Translation\n: Followup"
	player.start(source, "", "zh", "")
	var token := player.current_token()
	player.set_languages("zh", "en")
	player.tick(1.5)
	_check(lines == ["Main"], "Secondary refresh does not finish printing or start the Main hold")
	player.notify_printing_finished(token)
	player.tick(0.5)
	_check(lines == ["Main"], "Main holds after the host finishes printing")
	player.tick(0.5)
	_check(lines == ["Main", "Followup"], "Hold expiry advances Main automatically")
	player.free()
	return true


func _test_player_snapshots() -> bool:
	var player := KtoryPlayer.new()
	player.manual_tick = true
	root.add_child(player)
	var lines: Array = []
	var choices: Array[Dictionary] = []
	var tags: Array = []
	var hidden: Array = []
	player.line_shown.connect(func(_track_id, line): lines.append(_content(line)))
	player.line_hidden.connect(func(track_id): hidden.append(track_id))
	player.choices_presented.connect(func(choice): choices.append(choice))
	player.tags_dispatched.connect(func(dispatch): tags.append_array(dispatch.tags))
	player.start(PLAYER_SNAPSHOT_SCRIPT)
	player.advance(player.current_token())
	_check(choices.size() == 1 and "Retained" in lines, "The save point includes a choice and retained auxiliary text")
	if choices.size() != 1:
		player.free()
		return false
	var original_menu := choices[0]
	var option_id: String = original_menu.options[0].id
	var snapshot: String = player.save_snapshot().get("snapshot", "")
	_check(not snapshot.is_empty(), "Player saves the live narrative while at a menu")
	if snapshot.is_empty():
		player.free()
		return false
	player.submit_choice(option_id, original_menu.token)
	_check(lines.back() == "Selected", "Player advances before replacing the active session")

	var busy_results: Array[Dictionary] = []
	player.choices_presented.connect(func(_choice):
		busy_results.append(player.save_snapshot())
		busy_results.append(player.load_snapshot(snapshot))
	)
	var tag_count := tags.size()
	lines.clear()
	choices.clear()
	hidden.clear()
	var restored := player.load_snapshot(snapshot)
	_check(restored.get("scriptChanged") == false, "Player restore identifies the same script")
	_check(lines == ["Retained"] and choices.size() == 1,
		"Player restore reissues the retained line and open choice")
	_check(tags.size() == tag_count, "Player restore does not replay tag side effects")
	_check("root" in hidden, "Player restore retires the previous Main line")
	_check(busy_results.size() == 2 and busy_results.all(func(result): return result.has("error")),
		"Snapshot operations are rejected while the player dispatches its restore signals")
	if choices.size() != 1:
		player.free()
		return false

	var restored_menu := choices[0]
	_check(restored_menu.token.sessionId != original_menu.token.sessionId, "Player restore renews the menu session ID")
	player.submit_choice(option_id, original_menu.token)
	_check(lines == ["Retained"] and player.current_token() == restored_menu.token,
		"A pre-restore choice callback cannot advance the restored menu")
	var hidden_before := hidden.size()
	var failed := player.load_snapshot("{invalid")
	_check(failed.has("error") and player.current_token() == restored_menu.token
		and lines == ["Retained"] and hidden.size() == hidden_before,
		"Malformed player restore preserves the live menu and emits no replacement line")
	player.submit_choice(restored_menu.options[0].id, restored_menu.token)
	_check(lines == ["Retained", "Selected"], "Restored menu advances with its renewed token")
	player.free()

	var fresh := KtoryPlayer.new()
	fresh.manual_tick = true
	var script := KtoryScript.new()
	script.source = PLAYER_SNAPSHOT_SCRIPT
	fresh.story = script
	root.add_child(fresh)
	var fresh_lines: Array[Dictionary] = []
	var fresh_menus: Array = []
	var fresh_tags: Array = []
	fresh.line_shown.connect(func(_track_id, line): fresh_lines.append(line))
	fresh.choices_presented.connect(func(choice): fresh_menus.append(choice))
	fresh.tags_dispatched.connect(func(dispatch): fresh_tags.append_array(dispatch.tags))
	var loaded := fresh.load_snapshot(snapshot)
	_check(loaded.get("scriptChanged") == false and fresh_lines.size() == 1
		and _content(fresh_lines[0]) == "Retained" and fresh_menus.size() == 1,
		"A fresh player restores directly through its configured story resource")
	_check(fresh_tags.is_empty(), "A fresh player restore does not execute initial or retained tags")
	fresh_lines.clear()
	var edited := PLAYER_SNAPSHOT_SCRIPT.replace(": Retained", ": Revised")
	var revised := fresh.load_snapshot(snapshot, edited, "en", "ja")
	_check(revised.get("scriptChanged") == true and fresh_lines.size() == 1
		and _content(fresh_lines[0]) == "Revised" and _content(fresh_lines[0], "secondary") == "保持",
		"Edited source reports a new fingerprint and restores retained text in the requested languages")
	fresh.free()
	return true


func _test_player_snapshot_defers_auto() -> bool:
	var source := ": Automatic .next(0)\n: Followup .effect()"
	var session := KtorySession.new()
	session.start(source)
	var snapshot: String = session.save_snapshot().get("snapshot", "")
	_check(not snapshot.is_empty(), "A low-level session can snapshot the automatic line")
	if snapshot.is_empty():
		return false

	var player := KtoryPlayer.new()
	player.manual_tick = true
	root.add_child(player)
	var lines: Array = []
	var effects: Array = []
	player.line_shown.connect(func(_track_id, line): lines.append(_content(line)))
	player.tags_dispatched.connect(func(dispatch): effects.append_array(dispatch.tags))
	var restored := player.load_snapshot(snapshot, source)
	_check(restored.get("scriptChanged") == false and lines == ["Automatic"] and effects.is_empty(),
		"Reading a snapshot shows the saved beat without running its automatic advance")
	player.tick(0.0)
	_check(lines == ["Automatic", "Followup"] and effects.size() == 1 and effects[0].name == "effect",
		"The next tick resumes playback and dispatches the followup effect once")
	player.free()
	return true


func _test_player_batch_limit() -> bool:
	var player := KtoryPlayer.new()
	player.manual_tick = true
	root.add_child(player)
	var pulses: Array = []
	var lines: Array = []
	player.tags_dispatched.connect(func(dispatch):
		pulses.append_array(dispatch.tags)
	)
	player.line_shown.connect(func(_track_id, line): lines.append(_content(line)))
	var count := 150
	player.start("#.pulse()\n".repeat(count) + ": Settled")
	var first_batch := pulses.size()
	_check(first_batch > 0 and first_batch < count and lines.is_empty(),
		"An automatic command chain yields before reaching its final line")
	player.tick(0.0)
	_check(pulses.size() > first_batch, "Manual tick resumes the deferred command chain")
	for _batch in range(4):
		if not lines.is_empty():
			break
		player.tick(0.0)
	_check(pulses.size() == count and lines == ["Settled"],
		"Subsequent ticks finish the chain without dropping or repeating dispatches")
	player.free()
	return true


func _test_player_process() -> bool:
	Engine.max_fps = 60
	var player := KtoryPlayer.new()
	var script := KtoryScript.new()
	script.source = "#.clock()\n: Timed .at(0.02).next(0.02)\n: After"
	player.story = script
	player.play_on_ready = true
	var lines: Array = []
	player.line_shown.connect(func(_track_id, line): lines.append(_content(line)))
	root.add_child(player)
	_check(lines.is_empty(), "Configured story first waits at its clock gate")
	await create_timer(0.25).timeout
	_check(lines == ["Timed", "After"], "The regular Node process advances clock gate and then Main hold")
	player.free()
	return true


func _deliveries(turn: Dictionary, kind: String) -> Array:
	var result: Array = []
	for delivery in turn.get("deliveries", []):
		if delivery.kind == kind:
			result.append(delivery.value)
	return result


func _output(turn: Dictionary) -> Dictionary:
	var outputs := _deliveries(turn, "output")
	return outputs.back() if not outputs.is_empty() else {}


func _content(line: Dictionary, language := "primary") -> String:
	var payload: Variant = line.get("payload", line)
	if not payload is Dictionary:
		return ""
	var text: Variant = payload.get("text", {})
	if not text is Dictionary:
		return ""
	var localized: Variant = text.get(language)
	return localized.get("content", "") if localized is Dictionary else ""


func _check(ok: bool, description: String) -> void:
	if not ok:
		_failures += 1
		push_error(description)
