package com.acme.shop

fun g(): Int = 1

fun branches(x: Int, y: Int): Int {
    if (x > 0) { g() } else { g() }
    if (x > 0) { g() } else { y + 1 }
    if (x > 0) { g() } else if (y > 0) { g() }
    if (true) { g() }
    while (false) { g() }
    while (true) { g(); break }
    return 1
    g()
}
