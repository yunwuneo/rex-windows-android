package com.rex.android.core.nativebridge

import com.sun.jna.NativeLibrary

/** libmpv uses unsigned long for the client API major/minor word. Rex ships 64-bit ABIs. */
fun mpvClientApiVersion(): Long =
    NativeLibrary.getInstance("mpv").use { library ->
        library.getFunction("mpv_client_api_version").invokeLong(emptyArray())
    }


internal fun isMpvApiCompatible(version: Long): Boolean =
    version ushr 16 == 2L && (version and 0xffffL) >= 3L

private val mpvSupported by lazy {
    runCatching { isMpvApiCompatible(mpvClientApiVersion()) }.getOrDefault(false)
}

fun isMpvSupported(): Boolean = mpvSupported
