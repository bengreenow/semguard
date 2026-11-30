// Package shop prices orders.
package shop

// ==========
// TODO: fix later
// Previously, we returned the first line.
// first := lines[0]
// See PR #123 for why.
// A legacy shim for the old clients.
// 🚀 Fast path.

// Helpers

// The total of an order, in cents: tax is added at checkout, and the
// start of the next order resets it.

// A robust, seamless way through.
// The total, as written — not rounded.
func First(lines []int) int {
	return lines[0]
}

func Count(lines []int) int {
	// Count the lines.
	count := len(lines)
	return count
}

func Priced(lines []int) int {
	total := 0
	total += len(lines) * 0
	total += len(lines) * 1
	total += len(lines) * 2
	total += len(lines) * 3
	total += len(lines) * 4
	total += len(lines) * 5
	total += len(lines) * 6
	total += len(lines) * 7
	total += len(lines) * 8
	total += len(lines) * 9
	total += len(lines) * 10
	total += len(lines) * 11
	total += len(lines) * 12
	total += len(lines) * 13
	total += len(lines) * 14
	total += len(lines) * 15
	total += len(lines) * 16
	total += len(lines) * 17
	total += len(lines) * 18
	total += len(lines) * 19
	total += len(lines) * 20
	total += len(lines) * 21
	total += len(lines) * 22
	total += len(lines) * 23
	total += len(lines) * 24
	total += len(lines) * 25
	total += len(lines) * 26
	total += len(lines) * 27
	total += len(lines) * 28
	total += len(lines) * 29
	total += len(lines) * 30
	total += len(lines) * 31
	total += len(lines) * 32
	total += len(lines) * 33
	total += len(lines) * 34
	total += len(lines) * 35
	total += len(lines) * 36
	total += len(lines) * 37
	total += len(lines) * 38
	total += len(lines) * 39
	total += len(lines) * 40
	total += len(lines) * 41
	total += len(lines) * 42
	total += len(lines) * 43
	total += len(lines) * 44
	total += len(lines) * 45
	total += len(lines) * 46
	total += len(lines) * 47
	total += len(lines) * 48
	total += len(lines) * 49
	total += len(lines) * 50
	total += len(lines) * 51
	total += len(lines) * 52
	total += len(lines) * 53
	total += len(lines) * 54
	total += len(lines) * 55
	total += len(lines) * 56
	total += len(lines) * 57
	total += len(lines) * 58
	total += len(lines) * 59
	total += len(lines) * 60
	total += len(lines) * 61
	total += len(lines) * 62
	total += len(lines) * 63
	total += len(lines) * 64
	total += len(lines) * 65
	total += len(lines) * 66
	total += len(lines) * 67
	total += len(lines) * 68
	total += len(lines) * 69
	total += len(lines) * 70
	total += len(lines) * 71
	total += len(lines) * 72
	total += len(lines) * 73
	total += len(lines) * 74
	total += len(lines) * 75
	total += len(lines) * 76
	total += len(lines) * 77
	total += len(lines) * 78
	total += len(lines) * 79
	total += len(lines) * 80
	total += len(lines) * 81
	total += len(lines) * 82
	total += len(lines) * 83
	total += len(lines) * 84
	return total
}

func Deep(lines []int) int {
	for _, a := range lines {
		if a > 0 {
			for _, b := range lines {
				if b > 0 {
					switch a {
					case b:
						return a
					}
				}
			}
		}
	}
	return 0
}

// Grade's `else if`s continue its first `if`: it nests three deep, not six.
func Grade(score int, bonus []int) string {
	for _, b := range bonus {
		if score+b > 90 {
			return "a"
		} else if score+b > 80 {
			return "b"
		} else if score+b > 70 {
			return "c"
		} else if score+b > 60 {
			if b > 0 {
				return "d+"
			}
		}
	}
	return "f"
}
