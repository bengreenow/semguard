//  THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY.

// ==========
// TODO: fix later
// Previously, we returned the first line.
// let first = lines[0]
// See PR #123 for why.
// A legacy shim for the old clients.
// 🚀 Fast path.

// Helpers

// The total of an order, in cents: tax is added at checkout, and the
// start of the next order resets it.

// A robust, seamless way through.
// The total, as written — not rounded.
// swiftlint:disable force_cast
// swiftlint:disable:next force_try - the fixture is valid JSON.
func first(of lines: [Int]) -> Int? {
    lines.first
}

func count(of lines: [Int]) -> Int {
    // Count the lines.
    let count = lines.count
    return count
}

func priced(_ lines: [Int]) -> Int {
    var total = 0
    total += lines.count > 0 ? lines[0] : 0
    total += lines.count > 1 ? lines[1] : 0
    total += lines.count > 2 ? lines[2] : 0
    total += lines.count > 3 ? lines[3] : 0
    total += lines.count > 4 ? lines[4] : 0
    total += lines.count > 5 ? lines[5] : 0
    total += lines.count > 6 ? lines[6] : 0
    total += lines.count > 7 ? lines[7] : 0
    total += lines.count > 8 ? lines[8] : 0
    total += lines.count > 9 ? lines[9] : 0
    total += lines.count > 10 ? lines[10] : 0
    total += lines.count > 11 ? lines[11] : 0
    total += lines.count > 12 ? lines[12] : 0
    total += lines.count > 13 ? lines[13] : 0
    total += lines.count > 14 ? lines[14] : 0
    total += lines.count > 15 ? lines[15] : 0
    total += lines.count > 16 ? lines[16] : 0
    total += lines.count > 17 ? lines[17] : 0
    total += lines.count > 18 ? lines[18] : 0
    total += lines.count > 19 ? lines[19] : 0
    total += lines.count > 20 ? lines[20] : 0
    total += lines.count > 21 ? lines[21] : 0
    total += lines.count > 22 ? lines[22] : 0
    total += lines.count > 23 ? lines[23] : 0
    total += lines.count > 24 ? lines[24] : 0
    total += lines.count > 25 ? lines[25] : 0
    total += lines.count > 26 ? lines[26] : 0
    total += lines.count > 27 ? lines[27] : 0
    total += lines.count > 28 ? lines[28] : 0
    total += lines.count > 29 ? lines[29] : 0
    total += lines.count > 30 ? lines[30] : 0
    total += lines.count > 31 ? lines[31] : 0
    total += lines.count > 32 ? lines[32] : 0
    total += lines.count > 33 ? lines[33] : 0
    total += lines.count > 34 ? lines[34] : 0
    total += lines.count > 35 ? lines[35] : 0
    total += lines.count > 36 ? lines[36] : 0
    total += lines.count > 37 ? lines[37] : 0
    total += lines.count > 38 ? lines[38] : 0
    total += lines.count > 39 ? lines[39] : 0
    total += lines.count > 40 ? lines[40] : 0
    total += lines.count > 41 ? lines[41] : 0
    total += lines.count > 42 ? lines[42] : 0
    total += lines.count > 43 ? lines[43] : 0
    total += lines.count > 44 ? lines[44] : 0
    total += lines.count > 45 ? lines[45] : 0
    total += lines.count > 46 ? lines[46] : 0
    total += lines.count > 47 ? lines[47] : 0
    total += lines.count > 48 ? lines[48] : 0
    total += lines.count > 49 ? lines[49] : 0
    total += lines.count > 50 ? lines[50] : 0
    total += lines.count > 51 ? lines[51] : 0
    total += lines.count > 52 ? lines[52] : 0
    total += lines.count > 53 ? lines[53] : 0
    total += lines.count > 54 ? lines[54] : 0
    total += lines.count > 55 ? lines[55] : 0
    total += lines.count > 56 ? lines[56] : 0
    total += lines.count > 57 ? lines[57] : 0
    total += lines.count > 58 ? lines[58] : 0
    total += lines.count > 59 ? lines[59] : 0
    total += lines.count > 60 ? lines[60] : 0
    total += lines.count > 61 ? lines[61] : 0
    total += lines.count > 62 ? lines[62] : 0
    total += lines.count > 63 ? lines[63] : 0
    total += lines.count > 64 ? lines[64] : 0
    total += lines.count > 65 ? lines[65] : 0
    total += lines.count > 66 ? lines[66] : 0
    total += lines.count > 67 ? lines[67] : 0
    total += lines.count > 68 ? lines[68] : 0
    total += lines.count > 69 ? lines[69] : 0
    total += lines.count > 70 ? lines[70] : 0
    total += lines.count > 71 ? lines[71] : 0
    total += lines.count > 72 ? lines[72] : 0
    total += lines.count > 73 ? lines[73] : 0
    total += lines.count > 74 ? lines[74] : 0
    total += lines.count > 75 ? lines[75] : 0
    total += lines.count > 76 ? lines[76] : 0
    total += lines.count > 77 ? lines[77] : 0
    total += lines.count > 78 ? lines[78] : 0
    total += lines.count > 79 ? lines[79] : 0
    return total
}

func deep(_ a: Int) -> Int {
    if a > 1 {
        if a > 2 {
            if a > 3 {
                if a > 4 {
                    if a > 5 {
                        return 5
                    }
                }
            }
        }
    }
    return 0
}

// grade's `else if`s continue its first `if`: it nests three deep, not six.
func grade(_ score: Int, _ bonus: [Int]) -> String {
    for b in bonus {
        if score + b > 90 {
            return "a"
        } else if score + b > 80 {
            return "b"
        } else if score + b > 70 {
            return "c"
        } else if score + b > 60 {
            if b > 0 {
                return "d+"
            }
        }
    }
    return "f"
}
