package com.rex.android.core.network

import java.io.Closeable
import java.io.IOException
import java.io.InputStream
import java.util.UUID
import okhttp3.Headers
import okhttp3.HttpUrl
import okhttp3.Request
import okhttp3.Response
import okhttp3.OkHttpClient

/** Routes progressive remote media through the same redirect policy used by Media3. */
class GuardedMediaProxy : Closeable {
    private val serverDelegate = lazy { SmbLoopbackServer() }
    private val server by serverDelegate

    fun open(source: HttpUrl, headers: Map<String, String>, allowHttp: Boolean, allowPrivateSource: Boolean = false): Lease {
        val client = SafeRedirectInterceptor.client(source, allowHttp, allowPrivateSource = allowPrivateSource)
        val upstream = Request.Builder().url(source).headers(Headers.headersOf(*headers.flatMap {
            listOf(it.key, it.value)
        }.toTypedArray())).header("Accept-Encoding", "identity").build()
        val meta = client.newCall(upstream.newBuilder().head().build()).execute().use { response ->
            if (!response.isSuccessful) throw IOException("Media server declined the file probe")
            val length = response.header("Content-Length")?.toLongOrNull()?.takeIf { it > 0 }
                ?: throw IOException("Media server did not provide a file size")
            val mime = response.header("Content-Type")?.substringBefore(';')?.trim()?.lowercase()
                ?: "application/octet-stream"
            if (!(mime.startsWith("video/") || mime.startsWith("audio/") || mime == "application/octet-stream") ||
                source.encodedPath.endsWith(".m3u", true) || source.encodedPath.endsWith(".m3u8", true) ||
                source.encodedPath.endsWith(".mpd", true) || mime.contains("mpegurl")) {
                throw IOException("Adaptive streams require a Rex Core proxy or Media3")
            }
            Meta(length, mime, response.header("ETag"))
        }
        val session = UUID.randomUUID().toString()
        val address = server.lease(session, source.pathSegments.last().ifBlank { "stream" }, meta.mime) { MediaFile(client, upstream, meta) }
        return Lease(address) {
            server.revoke(session)
            client.dispatcher.cancelAll()
            client.connectionPool.evictAll()
        }
    }

    override fun close() {
        if (serverDelegate.isInitialized()) server.close()
    }

    class Lease(val uri: String, val revoke: () -> Unit)
    private data class Meta(val length: Long, val mime: String, val etag: String?)

    private class MediaFile(
        private val client: OkHttpClient,
        private val source: Request,
        private val meta: Meta,
    ) : OffsetFile {
        override val length = meta.length
        override val etag = meta.etag ?: "\"rex-${meta.length.toString(16)}\""
        private var response: Response? = null
        private var input: InputStream? = null
        private var offset = -1L

        override fun read(buffer: ByteArray, offset: Long, limit: Int): Int {
            if (this.offset != offset) connect(offset)
            val bytes = input?.read(buffer, 0, limit) ?: -1
            if (bytes > 0) this.offset += bytes
            return bytes
        }

        private fun connect(start: Long) {
            close()
            val next = client.newCall(source.newBuilder().apply {
                if (start > 0) header("Range", "bytes=$start-")
                meta.etag?.let { header("If-Match", it) }
            }.build()).execute()
            response = next
            if (start > 0 && (next.code != 206 ||
                    next.header("Content-Range")?.startsWith("bytes $start-") != true) ||
                start == 0L && next.code != 200) throw IOException("Upstream media range was rejected")
            val type = next.header("Content-Type")?.substringBefore(';')?.trim()?.lowercase()
            if (type != null && type != meta.mime) throw IOException("Upstream media type changed")
            offset = start
            input = next.body?.byteStream() ?: throw IOException("Empty upstream response")
        }

        override fun close() {
            response?.close()
            response = null
            input = null
            offset = -1L
        }
    }
}
