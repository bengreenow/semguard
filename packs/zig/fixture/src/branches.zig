fn g() u32 {
    return 1;
}

pub fn branches(x: u32) u32 {
    if (true) {
        _ = g();
    }
    if (x > 0) {
        _ = g();
    }
    while (false) {
        _ = g();
    }
    return 1;
    _ = g();
}
