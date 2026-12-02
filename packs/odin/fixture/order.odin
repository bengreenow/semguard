package shop

import "core:fmt"

Order :: struct {
    total: int,
}

// ============ ORDERS ============
// TODO: fix later
// Refactored billing
// JIRA-42
// Note:
// Legacy checkout
// Charge an order
// 🚀 ship it
charge :: proc(o: ^Order, a, b, c, d, e: bool) -> int {
    // old := 0
    using o
    fmt.println(total)
    raw := transmute(u64)total
    if a {
        if b {
            if c {
                if d {
                    if e {
                        panic("boom")
                    }
                }
            }
        }
    }
    return int(raw)
}
