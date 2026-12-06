package com.rex.android.core.model

import java.net.URI
import java.net.URLEncoder
import java.util.Locale

fun normalizeExternalImageUri(value: String?): String? {
    val text = value?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val uri = runCatching { URI(text) }.getOrNull() ?: return null
    if (uri.host == null || uri.userInfo != null) return null
    return when (uri.scheme?.lowercase(Locale.ROOT)) {
        "rex-img" -> if (uri.scheme == "rex-img") text else "rex-img" + text.substring(uri.scheme.length)
        "https" -> "rex-img://localhost/ext?url=" + URLEncoder.encode(text, Charsets.UTF_8.name())
        else -> null
    }
}
