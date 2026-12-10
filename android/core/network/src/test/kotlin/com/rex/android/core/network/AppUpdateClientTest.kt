package com.rex.android.core.network

import java.net.InetAddress
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import okhttp3.Dns
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class AppUpdateClientTest {
    @get:Rule val folder = TemporaryFolder()
    private val origin = "https://updates.neo7.cn"
    private val downloadUrl = "$origin/artifacts/Rex-admin/beta/android/arm64/Rex-0.2.0.apk?exp=100&sig=sample"
    private val sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"

    @Test fun parsesNoUpdateResponses() {
        assertEquals(AppUpdateCheckResult.UpToDate("beta"), parse(204))
        assertEquals(AppUpdateCheckResult.UpToDate("stable", noReleaseInChannel = true),
            parse(400, """{"error":"no matching documents found"}""", "stable"))
        assertEquals(AppUpdateErrorKind.UNAUTHORIZED, (parse(401) as AppUpdateCheckResult.Failed).kind)
        assertEquals(AppUpdateCheckResult.UpToDate("beta"), parse(200, """{"update_available":false}"""))
    }

    @Test fun parsesArtifactVersionAndOptionalHashes() {
        val available = parse(200, """{"update_available":true,"update_url_apk":"$downloadUrl","changelog":"Notes","critical":true}""")
            as AppUpdateCheckResult.Available
        assertEquals("0.2.0", available.version)
        assertEquals("Notes", available.changelog)
        assertTrue(available.critical)
        assertNull(available.expectedSha256)
        assertFalse(available.toString().contains("sig="))

        val explicit = parse(200, """{"update_available":true,"update_url_apk":"$downloadUrl","version":"0.3.0-rc.1","sha256":"${sha256.uppercase()}"}""")
            as AppUpdateCheckResult.Available
        assertEquals("0.3.0-rc.1", explicit.version)
        assertEquals(sha256, explicit.expectedSha256)
        val nested = parse(200, """{"update_available":true,"update_url_apk":"$downloadUrl","hashes":{"sha256":"$sha256"}}""")
            as AppUpdateCheckResult.Available
        assertEquals(sha256, nested.expectedSha256)
    }

    @Test fun rejectsInvalidPayloads() {
        val cleartext = downloadUrl.replace("https://", "http://")
        val userInfo = downloadUrl.replace("https://", "https://name@")
        listOf(
            "invalid JSON",
            """{"update_available":true,"update_url_apk":"$cleartext"}""",
            """{"update_available":true,"update_url_apk":"$userInfo"}""",
            """{"update_available":true,"update_url_apk":"$downloadUrl","version":"01.2.0"}""",
            """{"update_available":true,"update_url_apk":"$downloadUrl","sha256":"invalid"}""",
            """{"update_available":true,"update_url_apk":"$downloadUrl","sha256":42}""",
        ).forEach { body ->
            assertEquals(AppUpdateErrorKind.INVALID_RESPONSE, (parse(200, body) as AppUpdateCheckResult.Failed).kind)
        }
    }

    @Test fun comparesSemVerWithPrereleasesAndIgnoresBuildMetadata() {
        val ordered = listOf("1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta",
            "1.0.0-beta.2", "1.0.0-beta.11", "1.0.0-rc.1", "1.0.0", "1.0.1", "1.10.0", "123456789012345678901234.0.0")
        ordered.zipWithNext().forEach { (older, newer) ->
            assertTrue(compareSemVer(older, newer)!! < 0)
            assertTrue(compareSemVer(newer, older)!! > 0)
        }
        assertEquals(0, compareSemVer("1.0.0+android", "1.0.0+tv"))
        listOf("1.0", "v1.0.0", "01.0.0", "1.0.0-beta.02", "1.0.0+").forEach {
            assertNull(compareSemVer(it, "1.0.0"))
        }
    }

    @Test fun redactsSensitiveQueryValues() {
        val raw = "$origin/a?sig=one&Signature=two&exp=100&token=three&X-Amz-Signature=four&OSSAccessKeyId=five#anchor"
        assertEquals(
            "$origin/a?sig=[redacted]&Signature=[redacted]&exp=100&token=[redacted]&X-Amz-Signature=[redacted]&OSSAccessKeyId=[redacted]#anchor",
            redactSensitiveUrl(raw),
        )
        assertEquals("$origin/a?%73ig=[redacted]", redactSensitiveUrl("$origin/a?%73ig=example"))
        assertEquals("$origin/a?exp=100&amp;Signature=[redacted]", redactSensitiveUrl("$origin/a?exp=100&amp;Signature=example"))
    }

    @Test fun checkSendsRequiredParametersAndUnconfiguredSkipsNetwork() = runBlocking {
        val seen = mutableListOf<Request>()
        val transport = transport { request -> seen += request; response(request, 204) }
        assertEquals(AppUpdateCheckResult.Unconfigured, AppUpdateClient(config(token = ""), transport).checkForUpdate("beta"))
        assertTrue(seen.isEmpty())
        val client = AppUpdateClient(config(platform = "android-tv"), transport)
        assertEquals(AppUpdateCheckResult.UpToDate("stable"), client.checkForUpdate("stable"))
        val request = seen.single()
        assertEquals("/checkVersion", request.url.encodedPath)
        assertEquals(mapOf("app_name" to "Rex", "version" to "0.1.0", "platform" to "android-tv", "channel" to "stable",
            "arch" to "arm64", "updater" to "manual", "owner" to "admin"),
            request.url.queryParameterNames.associateWith { request.url.queryParameter(it) })
        assertEquals("fixture", request.header("X-Update-Token"))
        assertNull(request.header("Authorization"))
    }

    @Test fun downloadStripsUpdateTokenOnRedirectAndMapsOssRestriction() = runBlocking {
        val seen = mutableListOf<Request>()
        val transport = transport { request ->
            seen += request
            if (request.url.host == "updates.neo7.cn") response(request, 302, location = "https://oss.example.test/file")
            else response(request, 400, "<Error><Code>ApkDownloadForbidden</Code></Error>")
        }
        val destination = folder.root.resolve("update.apk")
        val failure = runCatching { AppUpdateClient(config(), transport).downloadApk(downloadUrl, destination, null) { _, _ -> } }
            .exceptionOrNull() as AppUpdateException
        assertEquals(AppUpdateErrorKind.APK_DOWNLOAD_FORBIDDEN, failure.kind)
        assertTrue(failure.message.orEmpty().contains("custom CNAME"))
        assertFalse(failure.message.orEmpty().contains("<Error>"))
        assertEquals(2, seen.size)
        assertEquals("fixture", seen.first().header("X-Update-Token"))
        assertNull(seen.last().header("X-Update-Token"))
        assertFalse(destination.exists())
    }

    @Test fun hashesStreamingDownloadAndCleansUpMismatch() = runBlocking {
        val client = AppUpdateClient(config(), transport { response(it, 200, "abc") })
        val destination = folder.root.resolve("update.apk")
        val partial = folder.root.resolve("update.apk.part")
        val progress = mutableListOf<Pair<Long, Long?>>()
        destination.writeText("previous")
        val downloaded = client.downloadApk(downloadUrl, destination, sha256.uppercase()) { bytes, total -> progress += bytes to total }
        assertEquals(DownloadedApk(destination, sha256, 3), downloaded)
        assertEquals("abc", destination.readText())
        assertEquals(3L to 3L, progress.last())
        assertFalse(partial.exists())

        val failure = runCatching { client.downloadApk(downloadUrl, destination, "0".repeat(64)) { _, _ -> } }
            .exceptionOrNull() as AppUpdateException
        assertEquals(AppUpdateErrorKind.HASH_MISMATCH, failure.kind)
        assertEquals("abc", destination.readText())
        assertFalse(partial.exists())
    }

    @Test fun removesPartialDownloadWhenCanceled() = runBlocking {
        val client = AppUpdateClient(config(), transport { response(it, 200, "abc") })
        val destination = folder.root.resolve("update.apk")
        val partial = folder.root.resolve("update.apk.part")
        val writing = CountDownLatch(1)
        val release = CountDownLatch(1)
        val download = launch(start = CoroutineStart.UNDISPATCHED) {
            client.downloadApk(downloadUrl, destination, null) { _, _ ->
                writing.countDown()
                release.await(5, TimeUnit.SECONDS)
            }
        }
        try {
            assertTrue(withContext(Dispatchers.IO) { writing.await(5, TimeUnit.SECONDS) })
            assertTrue(partial.isFile)
            download.cancelAndJoin()
        } finally {
            release.countDown()
        }
        withTimeout(5_000) {
            while (partial.exists()) delay(10)
        }
        assertFalse(destination.exists())
    }

    @Test fun rejectsExternalInitialDownloadUrlBeforeSendingToken() = runBlocking {
        val client = AppUpdateClient(config(), transport { error("The external host must not be contacted") })
        val failure = runCatching {
            client.downloadApk("https://oss.example.test/file", folder.root.resolve("update.apk"), null) { _, _ -> }
        }.exceptionOrNull() as AppUpdateException
        assertEquals(AppUpdateErrorKind.INVALID_RESPONSE, failure.kind)
    }

    private fun parse(code: Int, body: String = "", channel: String = "beta") =
        parseManualCheckResponse(code, body, channel, "0.1.0")

    private fun config(token: String = "fixture", platform: String = "android") =
        UpdateEndpointConfig(platform = platform, currentVersion = "0.1.0", token = token)

    private fun transport(reply: (Request) -> Response): OkHttpClient {
        val dns = object : Dns {
            override fun lookup(hostname: String) = listOf(InetAddress.getByName("8.8.8.8"))
        }
        return OkHttpClient.Builder().followRedirects(false).followSslRedirects(false)
            .addInterceptor(SafeRedirectInterceptor(origin.toHttpUrl(), allowHttp = false,
                allowLoopback = false, allowPrivateSource = false, dns = dns, localAddresses = { emptySet() }))
            .addInterceptor { reply(it.request()) }
            .build()
    }

    private fun response(request: Request, code: Int, body: String = "", location: String? = null) =
        Response.Builder().request(request).protocol(Protocol.HTTP_1_1).code(code).message("Fixture")
            .apply { if (location != null) header("Location", location) }.body(body.toResponseBody()).build()
}
