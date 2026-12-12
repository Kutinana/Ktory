@tool
extends EditorPlugin

const ScriptImporter = preload("res://addons/ktory/editor/script_importer.gd")
const THREADED_IMPORT := "editor/import/use_multiple_threads"
const STORY_INPUTS := "story_source_digests"

var importer: EditorImportPlugin
var _restore_threaded_import := false
var _threaded_import_default := true
var _story_inputs := {}
var _story_refresh_queued := false
var _reimporting_story := false


func _enter_tree() -> void:
	var saved: Variant = EditorInterface.get_editor_settings().get_project_metadata("ktory", STORY_INPUTS, {})
	if saved is Dictionary:
		_story_inputs = saved
	# Godot 4.2 has no per-importer threading override.
	var version := Engine.get_version_info()
	if version.major == 4 and version.minor == 2:
		_restore_threaded_import = bool(ProjectSettings.get_setting(THREADED_IMPORT))
		if _restore_threaded_import:
			_threaded_import_default = bool(ProjectSettings.property_get_revert(THREADED_IMPORT))
			# Preserve the on-disk setting if the editor saves other project settings.
			ProjectSettings.set_initial_value(THREADED_IMPORT, false)
			ProjectSettings.set_setting(THREADED_IMPORT, false)
	importer = ScriptImporter.new()
	add_import_plugin(importer)
	var filesystem := EditorInterface.get_resource_filesystem()
	filesystem.filesystem_changed.connect(_queue_story_refresh)
	filesystem.resources_reimported.connect(_story_resources_reimported)


func _exit_tree() -> void:
	var filesystem := EditorInterface.get_resource_filesystem()
	filesystem.filesystem_changed.disconnect(_queue_story_refresh)
	filesystem.resources_reimported.disconnect(_story_resources_reimported)
	if importer != null:
		remove_import_plugin(importer)
		importer = null
	if _restore_threaded_import:
		ProjectSettings.set_initial_value(THREADED_IMPORT, _threaded_import_default)
		ProjectSettings.set_setting(THREADED_IMPORT, true)
		_restore_threaded_import = false


func _story_resources_reimported(resources: PackedStringArray) -> void:
	for path: String in resources:
		if path.get_extension().to_lower() == "ktr":
			_queue_story_refresh()
			return


func _queue_story_refresh() -> void:
	_story_refresh_queued = true


func _process(_delta: float) -> void:
	if not _story_refresh_queued or importer == null or _reimporting_story:
		return
	var filesystem := EditorInterface.get_resource_filesystem()
	if filesystem.is_scanning():
		return
	_story_refresh_queued = false
	var inputs := {}
	_collect_story_inputs(filesystem.get_filesystem(), inputs)
	if inputs == _story_inputs:
		return
	var had_inputs := not _story_inputs.is_empty()
	_story_inputs = inputs
	if had_inputs and not inputs.is_empty():
		_reimporting_story = true
		filesystem.reimport_files(PackedStringArray(inputs.keys()))
		_reimporting_story = false
	EditorInterface.get_editor_settings().set_project_metadata("ktory", STORY_INPUTS, inputs)


func _collect_story_inputs(directory: EditorFileSystemDirectory, inputs: Dictionary) -> void:
	if directory == null:
		return
	for index in directory.get_file_count():
		var path := directory.get_file_path(index)
		if path.get_extension().to_lower() == "ktr":
			inputs[path] = FileAccess.get_md5(path)
	for index in directory.get_subdir_count():
		_collect_story_inputs(directory.get_subdir(index), inputs)
