fn stub():
    pass

def run(a: Bool, b: Bool, c: Bool, d: Bool, e: Bool) -> Int:
    # TODO: fix later
    print("debug")
    var p = UnsafePointer[Int].alloc(1)
    try:
        if a:
            if b:
                if c:
                    if d:
                        if e:
                            return 1
    except:
        return 0
    return 0
