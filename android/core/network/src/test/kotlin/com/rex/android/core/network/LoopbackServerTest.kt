package com.rex.android.core.network

import java.net.Socket
import java.net.URI
import org.junit.Assert.*
import org.junit.Test

class LoopbackServerTest {
    @Test fun validatesHostTokenAndBrowserRequestBeforeOpeningFile() {
        SmbLoopbackServer().use { server ->
            var opens = 0
            val url = URI(server.lease("session", "sample 字幕.srt") { opens++; file() })
            assertEquals(43, url.path.split('/')[2].length)
            assertTrue(url.rawPath.matches(Regex("/rex-smb/[A-Za-z0-9_-]{43}/sample%20%[A-F0-9%]+[A-F0-9]\\.srt")))
            assertTrue(exchange(url, verb = "HEAD").contains("Content-Type: application/x-subrip\r\n"))
            opens = 0
            assertTrue(exchange(url, host = "localhost:${url.port}").startsWith("HTTP/1.1 400"))
            assertTrue(exchange(url, headers = "Origin: https://example.test\r\n").startsWith("HTTP/1.1 403"))
            assertTrue(exchange(url, headers = "Sec-Fetch-Site: cross-site\r\n").startsWith("HTTP/1.1 403"))
            assertTrue(exchange(url, target = "${url.rawPath}?x=1").startsWith("HTTP/1.1 400"))
            assertTrue(exchange(url, verb = "POST").startsWith("HTTP/1.1 405"))
            assertTrue(exchange(url, target = "/rex-smb/" + "A".repeat(43) + "/sample.srt").startsWith("HTTP/1.1 404"))
            assertEquals(0, opens)
            server.revoke("session")
            assertTrue(exchange(url).startsWith("HTTP/1.1 404"))
        }
    }

    @Test fun servesHeadRangesAndIfRange() {
        SmbLoopbackServer().use { server ->
            val url = URI(server.lease("session", "sample.mp4", open = ::file))
            val head = exchange(url, verb = "HEAD", headers = "Range: bytes=1-3\r\n")
            assertTrue(head.startsWith("HTTP/1.1 206"))
            assertTrue(head.contains("Content-Range: bytes 1-3/6\r\n"))
            assertTrue(head.contains("Content-Length: 3\r\n"))
            assertTrue(head.contains("Content-Type: video/mp4\r\n"))
            assertTrue(head.endsWith("\r\n\r\n"))
            assertFalse(head.contains("Access-Control-Allow-Origin"))
            assertTrue(exchange(url, headers = "Range: bytes=-2\r\n").endsWith("\r\n\r\nef"))
            assertTrue(exchange(url, headers = "Range: bytes=3-\r\n").endsWith("\r\n\r\ndef"))
            assertTrue(exchange(url, headers = "Range: bytes=6-\r\n").contains("Content-Range: bytes */6"))
            assertTrue(exchange(url, headers = "Range: bytes=1-2,4-5\r\n").startsWith("HTTP/1.1 416"))
            assertTrue(exchange(url, headers = "Range: bytes=1-3\r\nIf-Range: \"mismatch\"\r\n")
                .endsWith("\r\n\r\nabcdef"))
        }
    }

    @Test fun usesSubtitleAndVideoMimeTypesFromTheFilename() {
        assertEquals("text/x-ssa", smbContentType("episode.ASS"))
        assertEquals("text/x-ssa", smbContentType("episode.ssa"))
        assertEquals("text/vtt", smbContentType("episode.vtt"))
        assertEquals("video/x-matroska", smbContentType("episode.mkv"))
        assertEquals("application/octet-stream", smbContentType("episode"))
    }

    private fun file(): OffsetFile = object : OffsetFile {
        private val content = "abcdef".encodeToByteArray()
        override val length = content.size.toLong()
        override val etag = "\"123\""
        override fun read(buffer: ByteArray, offset: Long, limit: Int): Int =
            content.copyInto(buffer, 0, offset.toInt(), offset.toInt() + limit).let { limit }
        override fun close() = Unit
    }

    private fun exchange(url: URI, verb: String = "GET", host: String = url.authority,
        target: String = url.rawPath, headers: String = ""): String = Socket(url.host, url.port).use { socket ->
        socket.soTimeout = 3000
        socket.getOutputStream().write("$verb $target HTTP/1.1\r\nHost: $host\r\n${headers}\r\n".encodeToByteArray())
        socket.getInputStream().readBytes().decodeToString()
    }
}
