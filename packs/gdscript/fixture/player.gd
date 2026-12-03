extends CharacterBody2D

func stub_handler() -> void:
	pass

func _physics_process(delta: float) -> void:
	# TODO: fix later
	var tex = load("res://icon.svg")
	var hud = $"../HUD"
	print(tex, hud, delta)
	OS.delay_msec(10)
	breakpoint

func deeply_nested(a: bool, b: bool, c: bool, d: bool, e: bool) -> int:
	if a:
		if b:
			if c:
				if d:
					if e:
						return 1
	return 0
