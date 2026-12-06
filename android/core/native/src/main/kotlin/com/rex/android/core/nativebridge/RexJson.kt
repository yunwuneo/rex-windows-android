package com.rex.android.core.nativebridge

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.json.Json
import uniffi.rex_ffi.RexEventListener

suspend fun <T> Json.decodeRexPayload(serializer: KSerializer<T>, payload: String): T =
    withContext(Dispatchers.Default) { decodeFromString(serializer, payload) }

data class RexCoreEvent(val name: String, val payloadJson: String)

class RexEventQueue : RexEventListener {
    private val queue = MutableSharedFlow<RexCoreEvent>(
        extraBufferCapacity = 64,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )
    val events = queue.asSharedFlow()
    private val degraded = MutableStateFlow(false)
    val secretsDegraded = degraded.asStateFlow()

    override fun onEvent(eventName: String, payloadJson: String) {
        if (eventName == "secrets://degraded") degraded.value = true
        runCatching { queue.tryEmit(RexCoreEvent(eventName, payloadJson)) }
    }
}
