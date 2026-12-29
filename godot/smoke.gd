extends Label

func _ready() -> void:
	var ktory: RefCounted
	if ClassDB.class_exists(&"Ktory"):
		ktory = ClassDB.instantiate(&"Ktory") as RefCounted
	var ok := ktory != null
	if ok:
		var plugin := ConfigFile.new()
		var loaded := plugin.load("res://addons/ktory/plugin.cfg") == OK
		var version = ktory.call("version")
		var clean = JSON.parse_string(ktory.call("lint", ": Hello"))
		var errors = JSON.parse_string(ktory.call("lint", "-> Missing"))
		ok = loaded and version == plugin.get_value("plugin", "version", "") and clean == [] and errors is Array and errors.size() > 0
		if ok:
			ok = errors[0].line == 1 and errors[0].severity == 1 and "Missing" in errors[0].message
	text = "KTORY_SMOKE_OK" if ok else "KTORY_SMOKE_FAILED"
	print(text)
	if DisplayServer.get_name() == "headless":
		get_tree().quit(0 if ok else 1)
