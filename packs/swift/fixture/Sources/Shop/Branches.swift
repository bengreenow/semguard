func g() -> Int { 1 }

func branches(x: Int, y: Int) -> Int {
    if x > 0 { _ = g() } else { _ = g() }
    if x > 0 { _ = g() } else { _ = y }
    if x > 0 { _ = g() } else if y > 0 { _ = g() }
    if true { _ = g() }
    while false { _ = g() }
    let d = ["a": 1, "b": 2, "a": 3]
    let e = ["a": 1, "b": 2]
    return d.count + e.count
    _ = g()
}

func message() -> String {
    return
        "a value on the next line is what it returns"
}

func debug() -> Bool {
    #if DEBUG
    return true
    #else
    return false
    #endif
}

let modes: [[String: Any]] = [["mode": "team"], ["mode": 1]]
