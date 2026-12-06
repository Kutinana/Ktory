extends Control

@export var checkpoint_path := "user://ktory-lantern-room-v1.json"

@onready var ui = %StoryUI
@onready var lamp: CheckButton = %Lamp
@onready var save_button: Button = %Save
@onready var load_button: Button = %Load
@onready var status: Label = %Status


func _ready() -> void:
	ui.evaluation_requested.connect(_answer)
	save_button.pressed.connect(_save)
	load_button.pressed.connect(_load)
	load_button.disabled = not FileAccess.file_exists(checkpoint_path)


func _answer(requests: Array) -> void:
	if requests.is_empty():
		return
	var answers := {}
	for request: Dictionary in requests:
		answers[request.requestId] = request.expression == "lamp_is_on" and lamp.button_pressed
	ui.player.provide_evaluations(requests[0].sessionId, answers)


func _save() -> void:
	var result: Dictionary = ui.player.save_snapshot()
	if result.has("error"):
		status.text = result.error
		return
	var temporary := checkpoint_path + ".tmp"
	var file := FileAccess.open(temporary, FileAccess.WRITE)
	if file == null:
		status.text = "Could not open the save file."
		return
	file.store_string(JSON.stringify({"lamp_on": lamp.button_pressed, "snapshot": result.snapshot}))
	file.flush()
	var write_error := file.get_error()
	file.close()
	if write_error != OK or DirAccess.rename_absolute(temporary, checkpoint_path) != OK:
		status.text = "Could not write the checkpoint."
		return
	load_button.disabled = false
	status.text = "Saved the current beat and lamp state."


func _load() -> void:
	var save: Variant = JSON.parse_string(FileAccess.get_file_as_string(checkpoint_path))
	if not save is Dictionary or not save.get("snapshot") is String or not save.get("lamp_on") is bool:
		status.text = "Could not read the checkpoint."
		return
	var previous_lamp := lamp.button_pressed
	lamp.button_pressed = save.lamp_on
	var result: Dictionary = ui.load_snapshot(save.snapshot)
	if result.has("error"):
		lamp.button_pressed = previous_lamp
		status.text = result.error
	else:
		status.text = "Restored the current beat and lamp state."
