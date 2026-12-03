extends Node

func _ready():
    connect("pressed", self, "_on_pressed")

func _process(_delta):
    var sprite = get_node("Sprite2D")
    var label = $Label
    print(sprite, label)
