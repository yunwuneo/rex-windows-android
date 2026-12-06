package com.rex.android.core.network

import java.io.IOException
import java.net.InetAddress
import okhttp3.Dns
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.*
import org.junit.Test

class SafeRedirectInterceptorTest {
    private val initial = "https://media.example.test/start".toHttpUrl()

    @Test fun preservesSameOriginAndStripsCrossOriginHeaders() {
        val requests = mutableListOf<Request>()
        val replies = listOf("/same", "https://cdn.example.test/video")
        val client = client(requests, replies)
        client.newCall(Request.Builder().url(initial)
            .header("Authorization", "Bearer placeholder")
            .header("Cookie", "catalog=placeholder")
            .header("X-Emby-Token", "placeholder")
            .header("X-MediaBrowser-Token", "placeholder")
            .header("Proxy-Authorization", "placeholder")
            .header("X-Custom", "placeholder")
            .header("Range", "bytes=2-")
            .build()).execute().close()
        assertEquals(3, requests.size)
        assertEquals("Bearer placeholder", requests[1].header("Authorization"))
        assertEquals(setOf("Range"), requests[2].headers.names())
        assertEquals("bytes=2-", requests[2].header("Range"))
    }

    @Test fun validatesEveryRedirectTargetAndHopLimit() {
        listOf("https://private.example.test/video", "http://media.example.test/video").forEach { target ->
            val seen = mutableListOf<Request>()
            val client = client(seen, listOf(target))
            assertThrows(IOException::class.java) {
                client.newCall(Request.Builder().url(initial).header("Authorization", "placeholder").build()).execute()
            }
            assertEquals(1, seen.size)
        }
        val seen = mutableListOf<Request>()
        assertThrows(IOException::class.java) {
            client(seen, List(6) { "/hop-$it" }).newCall(Request.Builder().url(initial).build()).execute()
        }
        assertEquals(6, seen.size)
    }

    @Test fun allowsAuthorizedPrivateSameOriginRedirectAndPinsHopZeroDns() {
        val lan = "http://emby.example.test:8096/start".toHttpUrl()
        val privateIp = InetAddress.getByName("192.168.0.8")
        val reboundIp = InetAddress.getByName("127.0.0.2")
        var lookups = 0
        val dns = resolver { listOf(if (++lookups == 1) privateIp else reboundIp) }
        val seen = mutableListOf<Request>()
        client(seen, listOf("/video.mp4"), lan, allowHttp = true, allowPrivateSource = true, dns = dns)
            .newCall(Request.Builder().url(lan).header("X-Emby-Token", "fixture").build()).execute().close()
        assertEquals(1, lookups)
        assertEquals(2, seen.size)
        assertEquals("fixture", seen[1].header("X-Emby-Token"))
        assertEquals("/video.mp4", seen[1].url.encodedPath)
    }

    @Test fun blocksCrossOriginPrivateRedirectEvenWhenTheHostnameMatches() {
        val lan = "https://emby.example.test/start".toHttpUrl()
        val seen = mutableListOf<Request>()
        val dns = resolver { listOf(InetAddress.getByName("192.168.0.8")) }
        assertThrows(IOException::class.java) {
            client(seen, listOf("https://emby.example.test:8443/video"), lan, allowHttp = false, allowPrivateSource = true, dns = dns)
                .newCall(Request.Builder().url(lan).header("X-Emby-Token", "fixture").build()).execute()
        }
        assertEquals(1, seen.size)
    }

    @Test fun blocksUnauthorizedPrivateSourceAndBounceBackAfterCrossOriginRedirect() {
        val privateSource = "https://192.168.0.8/video.mp4".toHttpUrl()
        val privateDns = resolver { hostname ->
            listOf(InetAddress.getByName(if (hostname == "cdn.example.test") "8.8.8.8" else "192.168.0.8"))
        }
        assertThrows(IOException::class.java) {
            client(mutableListOf(), emptyList(), privateSource, allowHttp = false, allowPrivateSource = false, dns = privateDns)
                .newCall(Request.Builder().url(privateSource).build()).execute()
        }
        val lan = "http://emby.example.test:8096/start".toHttpUrl()
        val seen = mutableListOf<Request>()
        assertThrows(IOException::class.java) {
            client(seen, listOf("https://cdn.example.test/hop", "http://emby.example.test:8096/bounce"),
                lan, allowHttp = true, allowPrivateSource = true, dns = privateDns)
                .newCall(Request.Builder().url(lan).build()).execute()
        }
        assertEquals(2, seen.size)
    }

    private fun resolver(resolve: (String) -> List<InetAddress>): Dns = object : Dns {
        override fun lookup(hostname: String): List<InetAddress> = resolve(hostname)
    }

    private fun client(
        seen: MutableList<Request>, redirects: List<String>, source: okhttp3.HttpUrl = initial,
        allowHttp: Boolean = false, allowPrivateSource: Boolean = false, dns: Dns = resolver { hostname ->
            listOf(InetAddress.getByName(if (hostname.startsWith("private.")) "192.168.0.8" else "8.8.8.8"))
        },
    ): OkHttpClient {
        return OkHttpClient.Builder().followRedirects(false).followSslRedirects(false)
            .addInterceptor(SafeRedirectInterceptor(source, allowHttp, allowLoopback = false, allowPrivateSource = allowPrivateSource, dns = dns))
            .addInterceptor { chain ->
                val location = redirects.getOrNull(seen.size)
                seen.add(chain.request())
                Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1)
                    .code(if (location == null) 200 else 302).message("Test")
                    .apply { if (location != null) header("Location", location) }
                    .body("".toResponseBody()).build()
            }.build()
    }
}
