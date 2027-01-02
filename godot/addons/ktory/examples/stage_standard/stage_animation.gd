extends RefCounted
## Shared by the portrait and UI renderers. Offsets are fractions of the canvas.
## Scale is relative to the stored pose. Opacity is an absolute value.

const DIRECTIONS := {
	"left": Vector2.LEFT, "right": Vector2.RIGHT, "top": Vector2.UP, "bottom": Vector2.DOWN,
}


static func for_target(frame: Dictionary, target: String) -> Dictionary:
	var animations: Array = frame.get("animations", [])
	for i in range(animations.size() - 1, -1, -1):
		if animations[i].target == target:
			return animations[i]
	return {}


static func _ease(t: float, easing: String) -> float:
	match easing.to_lower():
		"linear": return t
		"easein": return t * t
		"easeout": return t * (2.0 - t)
		_: return 2.0 * t * t if t < 0.5 else 1.0 - 2.0 * (1.0 - t) * (1.0 - t)


static func sample(clip: Dictionary, progress: float, opacity: float, custom: Callable) -> Dictionary:
	var pose := {"offset": Vector2.ZERO, "opacity": opacity, "scale": 1.0}
	var t := _ease(progress, clip.get("easing", "easeInOut"))
	if clip.has("custom") and custom.is_valid():
		# A project can fill in its own pose or decline and use the standard fallback.
		if custom.call(clip.custom, clip.target, clip.entering, t, pose) == true:
			return pose
	match clip.name:
		"fade":
			pose.opacity = lerpf(clip["from"], clip.to, t)
		"scale":
			# The saved target already includes the final entrance multiplier.
			pose.scale = lerpf(clip["from"], clip.to, t) / (clip.to if clip.entering else 1.0)
		"slide", "jump":
			var offset: Vector2 = DIRECTIONS[clip.direction] * 0.12 * (1.0 - t if clip.entering else t)
			if clip.name == "jump":
				offset.y -= clip.height * 4.0 * t * (1.0 - t)
			pose.offset = offset
	return pose
