package shop

bad_unchecked_alloc :: proc() {
    buf, _ := make([]u8, 64)
    defer delete(buf)
    buf[0] = 1
}

bad_missing_delete :: proc() {
    items := make([dynamic]int)
    append(&items, 1)
}

good_defer_delete :: proc() {
    items := make([dynamic]int)
    defer delete(items)
    append(&items, 1)
}
