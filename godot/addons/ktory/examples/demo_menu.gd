extends Control

@export var phosphorescence: PackedScene
@export var lantern_room: PackedScene
@export var stage_standard: PackedScene

var _demo: Node


func _ready() -> void:
	%OpenPhosphorescence.pressed.connect(_open.bind(phosphorescence))
	%OpenLanternRoom.pressed.connect(_open.bind(lantern_room))
	%OpenStage.pressed.connect(_open.bind(stage_standard))
	%Back.pressed.connect(_close)
	%OpenPhosphorescence.grab_focus()


func _unhandled_input(event: InputEvent) -> void:
	if _demo != null and event.is_action_pressed("ui_cancel"):
		get_viewport().set_input_as_handled()
		_close()


func _open(scene: PackedScene) -> void:
	%Menu.hide()
	%Back.show()
	_demo = scene.instantiate()
	%Host.add_child(_demo)


func _close() -> void:
	%Host.remove_child(_demo)
	_demo.queue_free()
	_demo = null
	%Back.hide()
	%Menu.show()
	%OpenPhosphorescence.grab_focus()
