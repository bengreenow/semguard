package shop

func g() int { return 1 }

func branches(x, y int) int {
	if x > 0 {
		g()
	} else {
		g()
	}
	if x > 0 {
		g()
	} else if y > 0 {
		g()
	}
	if true {
		g()
	}
	for {
		g()
		break
	}
	m := map[string]int{"a": 1, "b": 2, "a": 3}
	n := map[string]int{"a": 1, "b": 2}
	return m["a"] + n["a"]
	g()
}

type store struct{ failed bool }

func (s *store) open(path string) bool { s.failed = path == ""; return !s.failed }

func (s *store) load() int {
	if s.open("graph") {
		return 1
	} else if s.failed {
		return 2
	} else if s.open("chain") {
		return 3
	} else if s.failed {
		return 4
	}
	return 0
}
