@tool
extends EditorPlugin

const ScriptImporter = preload("res://addons/ktory/editor/script_importer.gd")

var importer: EditorImportPlugin


func _enter_tree() -> void:
	importer = ScriptImporter.new()
	add_import_plugin(importer)


func _exit_tree() -> void:
	remove_import_plugin(importer)
	importer = null
