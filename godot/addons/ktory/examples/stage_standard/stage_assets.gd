extends RefCounted

const FOLDERS := {
	"bg": ["backgrounds"], "portrait": ["portraits"], "cg": ["cg", "backgrounds"],
	"bgm": ["audio", "bgm"], "ambience": ["audio", "ambience", "bgm"],
	"voice": ["audio", "voice"], "se": ["audio", "se"]
}
const IMAGES := [".webp", ".png", ".jpg", ".jpeg"]
const AUDIO := [".ogg", ".mp3", ".wav"]

var root := ""
var reported := {}


func find(kind: String, item: Dictionary) -> Resource:
	var id: String = item.get("id", "")
	if id.is_empty():
		return null
	var ids := [id]
	var expression: String = item.get("expression", "")
	if not expression.is_empty():
		var stem := id.get_basename()
		ids = [stem + "_" + expression, stem + "/" + expression, expression, id]
	var paths := PackedStringArray()
	var image := kind in ["bg", "portrait", "cg"]
	for key: String in ids:
		if key.is_absolute_path() or ".." in key.split("/") or "\\" in key or ":" in key:
			continue
		for folder: String in FOLDERS[kind]:
			for ext: String in ([""] if key.get_extension() else (IMAGES if image else AUDIO)):
				var path := root.path_join(folder).path_join(key + ext)
				paths.append(path)
				if not ResourceLoader.exists(path):
					continue
				var resource := load(path)
				if (image and resource is Texture2D) or (not image and resource is AudioStream):
					if key != ids[0]:
						_warn(item, "expression %s fell back to %s" % [expression, path])
					return resource
	_warn(item, "missing %s '%s' (%s)" % [kind, id, ", ".join(paths)])
	return null


func _warn(item: Dictionary, message: String) -> void:
	var warning := "Stage line %s: %s" % [item.get("expressionLine", item.get("line", 0)), message]
	if not reported.has(warning):
		reported[warning] = true
		push_warning(warning)
