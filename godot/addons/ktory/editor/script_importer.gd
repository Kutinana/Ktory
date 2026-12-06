@tool
extends EditorImportPlugin

const DECLARATIONS := "ktory.tags.json"


func _get_importer_name() -> String:
	return "ktory.script"


func _get_visible_name() -> String:
	return "Ktory Script"


func _get_recognized_extensions() -> PackedStringArray:
	return ["ktr"]


func _get_save_extension() -> String:
	return "res"


func _get_resource_type() -> String:
	return "KtoryScript"


func _get_priority() -> float:
	return 1.0


func _get_import_order() -> int:
	return 0


func _can_import_threaded() -> bool:
	return false


func _get_preset_count() -> int:
	return 1


func _get_preset_name(_preset_index: int) -> String:
	return "Default"


func _get_import_options(_path: String, _preset_index: int) -> Array[Dictionary]:
	return []


func _import(source_file: String, save_path: String, _options: Dictionary,
		_platform_variants: Array[String], _gen_files: Array[String]) -> Error:
	if OS.get_thread_caller_id() != OS.get_main_thread_id():
		push_error("Ktory imports must run on the editor main thread: %s" % source_file)
		return ERR_UNAVAILABLE

	var file := FileAccess.open(source_file, FileAccess.READ)
	if file == null:
		return FileAccess.get_open_error()

	# On a fresh Godot 4.2 project the extension is loaded by the filesystem scan,
	# after GDScript has initialized its native class names but before asset imports.
	if not ClassDB.class_exists(&"KtoryScript") or not ClassDB.class_exists(&"Ktory"):
		push_error("The Ktory extension is required to import %s." % source_file)
		return ERR_UNAVAILABLE

	var source := file.get_as_text()
	var story := ClassDB.instantiate(&"KtoryScript") as Resource
	story.set(&"source", source)

	var declarations := {}
	_collect_declarations(EditorInterface.get_resource_filesystem().get_filesystem(), declarations)
	var linter := ClassDB.instantiate(&"Ktory") as RefCounted
	var report: Dictionary = linter.call(&"lint_with_project_declarations", source, declarations)
	for diagnostic: Dictionary in report.scriptDiagnostics:
		_report(source_file, diagnostic)
	for entry: Dictionary in report.declarationDiagnostics:
		_report(entry.path, entry.diagnostic)

	return ResourceSaver.save(story, save_path + "." + _get_save_extension())


func _collect_declarations(directory: EditorFileSystemDirectory, files: Dictionary) -> void:
	if directory == null:
		return
	# Use the editor's directory tree but read the manifest as plain text,
	# including in Godot versions that do not index JSON as a resource.
	var path := directory.get_path().path_join(DECLARATIONS)
	if FileAccess.file_exists(path):
		var file := FileAccess.open(path, FileAccess.READ)
		if file != null:
			files[path] = file.get_as_text()
		else:
			push_warning("%s:1:1 Could not read the Ktory tag declarations." % path)
	for index in directory.get_subdir_count():
		_collect_declarations(directory.get_subdir(index), files)


func _report(path: String, diagnostic: Dictionary) -> void:
	var message := "%s:%d:%d [%s] %s" % [
		path, diagnostic.line, diagnostic.column, diagnostic.code, diagnostic.message,
	]
	if diagnostic.severity == 1:
		push_error(message)
	else:
		push_warning(message)
