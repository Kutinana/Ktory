@tool
extends EditorPlugin

const ScriptImporter = preload("res://addons/ktory/editor/script_importer.gd")
const THREADED_IMPORT := "editor/import/use_multiple_threads"

var importer: EditorImportPlugin
var _restore_threaded_import := false
var _threaded_import_default := true


func _enter_tree() -> void:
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


func _exit_tree() -> void:
	if importer != null:
		remove_import_plugin(importer)
		importer = null
	if _restore_threaded_import:
		ProjectSettings.set_initial_value(THREADED_IMPORT, _threaded_import_default)
		ProjectSettings.set_setting(THREADED_IMPORT, true)
		_restore_threaded_import = false
