package com.acme.shop

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext

class Defects(private val io: CoroutineDispatcher) {
    lateinit var uninjectedState: String

    fun badGlobalScope() {
        GlobalScope.launch {
            delay(10)
        }
    }

    fun badRunBlocking() {
        runBlocking {
            delay(10)
        }
    }

    suspend fun badHardcodedDispatcher() {
        withContext(Dispatchers.IO) {
            delay(10)
        }
    }

    suspend fun goodInjectedDispatcher() {
        withContext(io) {
            delay(10)
        }
    }

    suspend fun badBlockingInSuspend() {
        Thread.sleep(50)
    }

    suspend fun badCatchCancellation() {
        try {
            delay(10)
        } catch (e: Exception) {
            e.printStackTrace()
        }
    }

    suspend fun goodCatchCancellation() {
        try {
            delay(10)
        } catch (e: CancellationException) {
            throw e
        } catch (e: IllegalStateException) {
            val msg = e.message
            if (msg != null) delay(1)
        }
    }

    fun badUnsafeCast(x: Any): String {
        return x as String
    }

    fun goodSafeCast(x: Any): String? {
        return x as? String
    }
}
