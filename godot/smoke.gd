extends Label

func _ready() -> void:
	var ok := ClassDB.class_exists(&"Ktory")
	if ok:
		var version = Ktory.version()
		var clean = JSON.parse_string(Ktory.lint(": Hello"))
		var errors = JSON.parse_string(Ktory.lint("-> Missing"))
		ok = version == "0.1.0" and clean == [] and errors is Array and errors.size() > 0
		if ok:
			ok = errors[0].line == 1 and errors[0].severity == 1 and "Missing" in errors[0].message
	text = "KTORY_SMOKE_OK" if ok else "KTORY_SMOKE_FAILED"
	print(text)
	if DisplayServer.get_name() == "headless":
		get_tree().quit(0 if ok else 1)
