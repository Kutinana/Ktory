extends Control

const CONTENT := "res://addons/ktory/examples/phosphorescence/generated/"

@onready var ui = %StoryUI


func _ready() -> void:
	var story := _asset("sample.ktr")
	var soundtrack := _asset("phosphorescence.mp3") as AudioStream
	var hakumei := _asset("hakumei.webp") as Texture2D
	var phos := _asset("phos.webp") as Texture2D
	if (story == null or not story.is_class("KtoryScript")
			or soundtrack == null or hakumei == null or phos == null):
		ui.hide()
		%MissingContent.show()
		return

	ui.story = story
	ui.audio_tracks = {"phosphorescence.mp3": soundtrack}
	ui.portraits = {"hakumei": hakumei, "phos": phos}


func _asset(filename: String) -> Resource:
	var path := CONTENT.path_join(filename)
	return ResourceLoader.load(path) if ResourceLoader.exists(path) else null
