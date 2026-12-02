package com.acme.shop

@Suppress("ALL")
class OrderService {
    // Previously, this returned a nullable string.
    fun process(raw: String?, items: List<Int>): Int {
        val value = raw!!
        println(value)

        try {
            items.first()
        } catch (e: IllegalStateException) {
        }

        try {
            items.last()
        } catch (t: Throwable) {
            return -1
        }

        return deep(items)
    }

    fun deep(items: List<Int>): Int {
        if (items.isNotEmpty()) {
            for (item in items) {
                if (item > 0) {
                    var n = item
                    while (n > 1) {
                        if (n == 2) {
                            return 2
                        }
                        n--
                    }
                }
            }
        }
        return 0
    }

    fun clean(raw: String?): Int {
        val safe = raw ?: return 0
        try {
            return safe.length
        } catch (e: IllegalArgumentException) {
            throw e
        }
    }
}
