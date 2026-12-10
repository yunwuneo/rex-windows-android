package com.rex.android.core.network

import java.io.IOException
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.Proxy
import java.util.concurrent.ConcurrentHashMap
import okhttp3.Authenticator
import okhttp3.CookieJar
import okhttp3.Dns
import okhttp3.HttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response

class SafeRedirectInterceptor internal constructor(
    private val source: HttpUrl,
    private val allowHttp: Boolean,
    private val allowLoopback: Boolean,
    private val allowPrivateSource: Boolean = false,
    dns: Dns = Dns.SYSTEM,
    private val localAddresses: () -> Set<InetAddress> = ::networkInterfaceAddresses,
) : Interceptor {
    private val dns = if (dns is PinnedDns) dns else PinnedDns(dns)

    override fun intercept(chain: Interceptor.Chain): Response {
        var request = chain.request()
        val credentialed = request.headers.names().any { it.lowercase() !in SAFE_HEADERS }
        var crossedOrigin = !request.url.sameOrigin(source)
        if (crossedOrigin) request = request.withOnlySafeHeaders()
        val original = request.url
        var route: RoutePin? = null
        for (hop in 0..5) {
            val addresses = validate(request.url, crossedOrigin)
            if (route?.origin?.sameOrigin(request.url) != true) route = RoutePin(request.url, addresses)
            request = request.newBuilder().tag(RoutePin::class.java, route).build()
            val response = chain.proceed(request)
            if (response.code !in REDIRECTS) return response
            val location = response.header("Location") ?: return response
            response.close()
            if (hop == 5) throw IOException("Media redirect limit exceeded")
            val target = request.url.resolve(location) ?: throw IOException("Invalid media redirect URL")
            if (credentialed && (original.isHttps || request.url.isHttps) && !target.isHttps) {
                throw IOException("Credentialed media cannot redirect to cleartext")
            }
            crossedOrigin = crossedOrigin || !request.url.sameOrigin(target)
            request = (if (!crossedOrigin && request.url.sameOrigin(target)) request else request.withOnlySafeHeaders())
                .newBuilder().url(target).build()
        }
        error("Unreachable redirect state")
    }

    private fun validate(url: HttpUrl, crossedOrigin: Boolean): List<InetAddress> {
        if (url.username.isNotEmpty() || url.password.isNotEmpty()) throw IOException("Media URL contains user info")
        val directSource = !crossedOrigin && url.sameOrigin(source)
        val trustedLoopback = allowLoopback && url.host == "127.0.0.1" && directSource
        if (!url.isHttps && !trustedLoopback && !(allowHttp && directSource)) {
            throw IOException("Cleartext media URL is outside the authorized origin")
        }
        val host = url.host.trimEnd('.').lowercase()
        val literal = ':' in host || IPV4_LITERAL.matches(host)
        val allowPrivate = trustedLoopback || allowPrivateSource && directSource
        if (!allowPrivate && (host == "localhost" || host.endsWith(".localhost") ||
                host.endsWith(".local") || host.endsWith(".internal"))) {
            throw IOException("Media URL has a local hostname")
        }
        val addresses = dns.lookup(url.host)
        if (addresses.isEmpty()) throw IOException("Media DNS returned no addresses")
        if (!allowPrivate) {
            requirePublic(addresses, allowFakeIp = !literal)
            val assigned = try {
                localAddresses()
            } catch (error: Exception) {
                throw IOException("Could not check local network addresses", error)
            }
            if (addresses.any { it in assigned }) {
                throw IOException("Media address belongs to a local network interface")
            }
        } else if (literal && addresses.any(::isFakeIp)) {
            throw IOException("Media redirect address is not public")
        }
        return addresses
    }

    private fun Request.withOnlySafeHeaders(): Request = newBuilder().apply {
        headers.names().filter { it.lowercase() !in SAFE_HEADERS }.forEach(::removeHeader)
    }.build()

    private class PinnedDns(private val delegate: Dns) : Dns {
        private val addresses = ConcurrentHashMap<String, List<InetAddress>>()
        override fun lookup(hostname: String): List<InetAddress> =
            addresses.computeIfAbsent(hostname) { delegate.lookup(it).toList() }
    }

    private class RoutePin(val origin: HttpUrl, private val addresses: List<InetAddress>) {
        private var peer: InetAddress? = null

        @Synchronized
        fun check(address: InetAddress?) {
            if (address == null || address !in addresses || peer?.let { it != address } == true) {
                throw IOException("Media connection did not match the pinned address")
            }
            peer = address
        }
    }

    companion object {
        private val IPV4_LITERAL = Regex("(?:[0-9]+|0x[0-9a-f]+)(?:\\.(?:[0-9]+|0x[0-9a-f]+)){0,3}")
        private val REDIRECTS = setOf(301, 302, 303, 307, 308)
        private val SAFE_HEADERS = setOf(
            "accept", "accept-encoding", "accept-language", "range", "user-agent", "referer",
            "origin", "if-range", "if-modified-since", "if-none-match", "content-type",
        )

        fun client(
            source: HttpUrl,
            allowHttp: Boolean = false,
            allowLoopback: Boolean = false,
            allowPrivateSource: Boolean = false,
        ): OkHttpClient {
            val dns = PinnedDns(Dns.SYSTEM)
            return OkHttpClient.Builder()
                .followRedirects(false)
                .followSslRedirects(false)
                .proxy(Proxy.NO_PROXY)
                .cookieJar(CookieJar.NO_COOKIES)
                .authenticator(Authenticator.NONE)
                .proxyAuthenticator(Authenticator.NONE)
                .dns(dns)
                .addInterceptor(SafeRedirectInterceptor(source, allowHttp, allowLoopback, allowPrivateSource, dns))
                .addNetworkInterceptor { chain ->
                    val request = chain.request()
                    val address = chain.connection()?.route()?.socketAddress?.address
                    val route = request.tag(RoutePin::class.java) ?: throw IOException("Missing media DNS pin")
                    route.check(address)
                    chain.proceed(request)
                }
                .build()
        }

        private fun HttpUrl.sameOrigin(other: HttpUrl) =
            scheme == other.scheme && host == other.host && port == other.port

        private fun networkInterfaceAddresses(): Set<InetAddress> = buildSet {
            NetworkInterface.getNetworkInterfaces()?.asSequence()?.forEach { network ->
                addAll(network.inetAddresses.asSequence())
            }
        }

        private fun requirePublic(addresses: List<InetAddress>, allowFakeIp: Boolean) {
            if (addresses.any { if (isFakeIp(it)) !allowFakeIp else isNonPublic(it) }) {
                throw IOException("Media redirect address is not public")
            }
        }

        // TUN proxies use these benchmarking ranges as synthetic DNS answers for named hosts.
        private fun isFakeIp(ip: InetAddress): Boolean {
            val bytes = ip.address
            return if (bytes.size == 4) {
                (bytes[0].toInt() and 255) == 198 && bytes[1].toInt() in 18..19
            } else {
                bytes[0] == 0x20.toByte() && bytes[1] == 1.toByte() && bytes[2] == 0.toByte() &&
                    bytes[3] == 2.toByte() && bytes[4] == 0.toByte() && bytes[5] == 0.toByte()
            }
        }

        private fun isNonPublic(ip: InetAddress): Boolean {
            if (ip.isAnyLocalAddress || ip.isLoopbackAddress || ip.isLinkLocalAddress ||
                ip.isSiteLocalAddress || ip.isMulticastAddress) return true
            val octets = ip.address.map { it.toInt() and 255 }
            val (first, second) = octets
            return if (octets.size == 4) {
                first == 0 || first >= 224 || first == 100 && second in 64..127 ||
                    first == 192 && second == 0
            } else {
                first !in 0x20..0x3f || first == 0x20 && second == 0x02 ||
                    first == 0x20 && second == 0x01 && octets[2] == 0
            }
        }
    }
}
