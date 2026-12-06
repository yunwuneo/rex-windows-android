package com.rex.android.core.network

import java.io.BufferedInputStream
import java.io.Closeable
import java.io.IOException
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URLEncoder
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

internal interface OffsetFile : Closeable {
    val length: Long
    val etag: String
    fun read(buffer: ByteArray, offset: Long, limit: Int): Int
}

internal class SmbLoopbackServer : Closeable {
    private val server = ServerSocket(0, 64, InetAddress.getByName("127.0.0.1"))
    private val host = "127.0.0.1:${server.localPort}"
    private val clients = ConcurrentHashMap.newKeySet<Socket>()
    private val leases = ConcurrentHashMap<String, Lease>()
    private val workers = Executors.newFixedThreadPool(64)
    private val reaper = Executors.newSingleThreadScheduledExecutor()
    private val slots = Semaphore(64)
    private val reads = Semaphore(8, true)
    private val random = SecureRandom()

    private class Lease(val session: String, val mime: String, val open: () -> OffsetFile) {
        val sockets = ConcurrentHashMap.newKeySet<Socket>()
        val permits = Semaphore(8)
        @Volatile var lastAccess = System.nanoTime()
    }

    init {
        reaper.scheduleWithFixedDelay({
            synchronized(this) {
                val cutoff = System.nanoTime() - TimeUnit.MINUTES.toNanos(10)
                leases.entries.removeAll { it.value.sockets.isEmpty() && it.value.lastAccess < cutoff }
            }
        }, 15, 15, TimeUnit.SECONDS)
        thread(isDaemon = true, name = "rex-smb-loopback") {
            while (!server.isClosed) {
                val socket = try { server.accept() } catch (_: IOException) { break }
                synchronized(this) {
                    if (server.isClosed || !socket.inetAddress.isLoopbackAddress || !slots.tryAcquire()) {
                        socket.close()
                    } else {
                        clients.add(socket)
                        workers.execute {
                            try {
                                socket.use { serve(it) }
                            } catch (_: IOException) {
                                // Disconnects and upstream short reads terminate the response.
                            } finally {
                                clients.remove(socket)
                                slots.release()
                            }
                        }
                    }
                }
            }
        }
    }

    @Synchronized
    fun lease(
        session: String, fileName: String, mime: String = smbContentType(fileName), open: () -> OffsetFile,
    ): String {
        check(!server.isClosed)
        if (leases.size >= 64) throw IOException("SMB lease capacity exceeded")
        val token = Base64.getUrlEncoder().withoutPadding().encodeToString(ByteArray(32).also(random::nextBytes))
        leases[token] = Lease(session, mime, open)
        val encoded = URLEncoder.encode(fileName.ifBlank { "stream" }, Charsets.UTF_8.name()).replace("+", "%20")
        return "http://$host/rex-smb/$token/$encoded"
    }

    @Synchronized
    fun revoke(session: String) {
        leases.entries.filter { it.value.session == session }.forEach { (token, lease) ->
            leases.remove(token)
            lease.sockets.forEach { runCatching { it.close() } }
        }
    }

    @Synchronized
    override fun close() {
        runCatching { server.close() }
        clients.forEach { runCatching { it.close() } }
        leases.clear()
        workers.shutdownNow()
        reaper.shutdownNow()
    }

    private fun serve(socket: Socket) {
        socket.soTimeout = 10_000
        val stream = BufferedInputStream(socket.getInputStream())
        val output = socket.getOutputStream()
        val request = readRequest(stream) ?: return output.reply(400)
        val (method, path, headers) = request
        if (headers["host"] != host || headers.containsKey("transfer-encoding") ||
            headers["content-length"]?.let { it != "0" } == true) return output.reply(400)
        if ("origin" in headers || headers["sec-fetch-site"]?.let { it != "none" } == true) return output.reply(403)
        if (method != "GET" && method != "HEAD") return output.reply(405, mapOf("Allow" to "GET, HEAD"))
        val token = TOKEN.matchEntire(path)?.groupValues?.get(1)
        val lease = synchronized(this) {
            val target = token?.let(leases::get) ?: return output.reply(404)
            if (!target.permits.tryAcquire()) return output.reply(503)
            target.sockets.add(socket)
            target.lastAccess = System.nanoTime()
            target
        }
        try {
            val file = try { lease.open() } catch (_: Exception) { return output.reply(502) }
            file.use {
                val range = headers["range"]?.takeIf { headers["if-range"] == null || headers["if-range"] == file.etag }
                val window = if (range != null) parseRange(range, file.length) else null
                if (range != null && window == null) {
                    return output.reply(416, mapOf("Content-Range" to "bytes */${file.length}"))
                }
                val length = window?.let { it.last - it.first + 1 } ?: file.length
                val response = mutableMapOf(
                    "Accept-Ranges" to "bytes", "ETag" to file.etag, "Content-Type" to lease.mime,
                    "Content-Length" to length.toString(),
                )
                if (window != null) response["Content-Range"] = "bytes ${window.first}-${window.last}/${file.length}"
                output.reply(if (window == null) 200 else 206, response)
                if (method == "HEAD" || length == 0L) return
                if (!reads.tryAcquire(15, TimeUnit.SECONDS)) return
                try {
                    val buffer = ByteArray(512 * 1024)
                    var offset = window?.first ?: 0
                    var remaining = length
                    while (remaining > 0 && !socket.isClosed) {
                        val want = minOf(buffer.size.toLong(), remaining).toInt()
                        val count = file.read(buffer, offset, want)
                        if (count <= 0 || count > want) return
                        output.write(buffer, 0, count)
                        remaining -= count
                        offset += count
                    }
                } finally {
                    reads.release()
                }
            }
        } finally {
            lease.lastAccess = System.nanoTime()
            lease.sockets.remove(socket)
            lease.permits.release()
        }
    }

    private fun readRequest(stream: BufferedInputStream): HttpRequest? {
        val bytes = ByteArray(8192)
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(10)
        for (index in bytes.indices) {
            if (System.nanoTime() >= deadline) return null
            val value = stream.read()
            if (value !in 1..127) return null
            bytes[index] = value.toByte()
            if (index < 3 || value != 10 || bytes[index - 1] != 13.toByte() ||
                bytes[index - 2] != 10.toByte() || bytes[index - 3] != 13.toByte()) continue
            val lines = String(bytes, 0, index - 3, Charsets.US_ASCII).split("\r\n")
            val parts = lines.first().split(' ')
            if (parts.size != 3 || parts[2] != "HTTP/1.1" || !parts[1].startsWith("/") ||
                parts[1].startsWith("//") || parts[1].any { it <= ' ' || it in "?#" }) return null
            val headers = mutableMapOf<String, String>()
            for (line in lines.drop(1)) {
                val name = line.substringBefore(':').lowercase()
                if (!HEADER_NAME.matches(name) || ':' !in line) return null
                val raw = line.substringAfter(':')
                if (raw.any { it < ' ' && it != '\t' || it == '\u007f' }) return null
                if (headers.put(name, raw.trim(' ', '\t')) != null) return null
            }
            return HttpRequest(parts[0], parts[1], headers)
        }
        return null
    }

    private data class HttpRequest(val method: String, val path: String, val headers: Map<String, String>)

    private fun OutputStream.reply(code: Int, headers: Map<String, String> = emptyMap()) {
        val reason = when (code) {
            200 -> "OK"
            206 -> "Partial Content"
            400 -> "Bad Request"
            403 -> "Forbidden"
            404 -> "Not Found"
            405 -> "Method Not Allowed"
            416 -> "Range Not Satisfiable"
            502 -> "Bad Gateway"
            else -> "Service Unavailable"
        }
        val response = buildString {
            append("HTTP/1.1 $code $reason\r\n")
            append("Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n")
            if ("Content-Length" !in headers) append("Content-Length: 0\r\n")
            headers.forEach { (name, value) -> append("$name: $value\r\n") }
            append("\r\n")
        }
        write(response.toByteArray(Charsets.US_ASCII))
    }

    companion object {
        private val TOKEN = Regex("/rex-smb/([A-Za-z0-9_-]{43})/[^/]+")
        private val HEADER_NAME = Regex("[a-z0-9!#$%&'*+.^_`|~-]+")
        private val BYTE_RANGE = Regex("(?i)bytes=([0-9]*)-([0-9]*)")

        internal fun parseRange(header: String, size: Long): LongRange? {
            if (size <= 0) return null
            val (left, right) = BYTE_RANGE.matchEntire(header)?.destructured ?: return null
            if (left.isEmpty()) {
                val suffix = right.toULongOrNull()?.takeIf { it > 0u } ?: return null
                return (size - minOf(suffix, size.toULong()).toLong()) until size
            }
            val start = left.toLongOrNull()?.takeIf { it < size } ?: return null
            val end = if (right.isEmpty()) size - 1 else
                minOf(right.toULongOrNull() ?: return null, (size - 1).toULong()).toLong()
            return (start..end).takeIf { end >= start }
        }
    }
}

internal fun smbContentType(fileName: String): String = when (fileName.substringAfterLast('.', "").lowercase()) {
    "mp4", "m4v" -> "video/mp4"
    "mkv" -> "video/x-matroska"
    "webm" -> "video/webm"
    "mov" -> "video/quicktime"
    "avi" -> "video/x-msvideo"
    "ts", "m2ts" -> "video/mp2t"
    "srt" -> "application/x-subrip"
    "ass" -> "text/x-ssa"
    "ssa" -> "text/x-ssa"
    "vtt" -> "text/vtt"
    else -> "application/octet-stream"
}
