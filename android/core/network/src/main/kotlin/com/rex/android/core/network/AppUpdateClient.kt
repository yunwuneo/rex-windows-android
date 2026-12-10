package com.rex.android.core.network

import java.io.File
import java.io.IOException
import java.net.URLDecoder
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import java.nio.file.StandardOpenOption.CREATE_NEW
import java.nio.file.StandardOpenOption.WRITE
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Request
import okhttp3.Response

private const val UPDATE_ORIGIN = "https://updates.neo7.cn"
private const val MAX_APK_BYTES = 512L * 1024 * 1024
private const val MAX_CHECK_BYTES = 1024L * 1024
private const val NETWORK_MESSAGE = "Rex could not reach the update service or save the APK."
private const val INVALID_RESPONSE_MESSAGE = "The update service returned an invalid response."
private const val UNAUTHORIZED_MESSAGE = "The update service rejected this build's update token."

class UpdateEndpointConfig(
    val baseUrl: String = UPDATE_ORIGIN,
    val appName: String = "Rex",
    val owner: String = "admin",
    val platform: String,
    val arch: String = "arm64",
    val currentVersion: String,
    val token: String,
)

enum class AppUpdateErrorKind {
    UNAUTHORIZED, APK_DOWNLOAD_FORBIDDEN, NETWORK, INVALID_RESPONSE, HASH_MISMATCH,
    SIGNATURE_MISMATCH, DOWNGRADE_OR_WRONG_PACKAGE, INSTALL_PERMISSION_UNAVAILABLE, INSTALLER_UNAVAILABLE,
}

sealed interface AppUpdateCheckResult {
    data object Unconfigured : AppUpdateCheckResult
    data class UpToDate(val channel: String, val noReleaseInChannel: Boolean = false) : AppUpdateCheckResult
    data class Available(
        val channel: String,
        val version: String?,
        val changelog: String,
        val critical: Boolean,
        val downloadUrl: String,
        val expectedSha256: String?,
    ) : AppUpdateCheckResult {
        override fun toString() = "Available(channel=$channel, version=$version, critical=$critical)"
    }
    data class Failed(val kind: AppUpdateErrorKind, val message: String) : AppUpdateCheckResult
}

data class DownloadedApk(val file: File, val sha256: String, val sizeBytes: Long)

class AppUpdateException(val kind: AppUpdateErrorKind, message: String) : IOException(message)

class AppUpdateClient internal constructor(
    private val config: UpdateEndpointConfig,
    private val callFactory: Call.Factory?,
) {
    constructor(config: UpdateEndpointConfig) : this(config, null)

    private val origin = UPDATE_ORIGIN.toHttpUrl()
    private val base = requireNotNull(config.baseUrl.asUpdateUrl()?.takeIf(::isUpdateOrigin)) {
        "Invalid Rex update endpoint"
    }

    private fun newCallFactory(): Call.Factory = callFactory ?: SafeRedirectInterceptor.client(
        base, allowHttp = false, allowLoopback = false, allowPrivateSource = false,
    )

    suspend fun checkForUpdate(channel: String): AppUpdateCheckResult {
        if (config.token.isBlank()) return AppUpdateCheckResult.Unconfigured
        val url = base.newBuilder().encodedPath("/checkVersion")
            .query(null)
            .addQueryParameter("app_name", config.appName)
            .addQueryParameter("version", config.currentVersion)
            .addQueryParameter("channel", channel)
            .addQueryParameter("platform", config.platform)
            .addQueryParameter("arch", config.arch)
            .addQueryParameter("updater", "manual")
            .addQueryParameter("owner", config.owner)
            .build()
        return try {
            execute(url) { response, _ ->
                val body = if (response.code == 200 || response.code == 400) {
                    response.peekBody(MAX_CHECK_BYTES + 1).use {
                        if (it.contentLength() > MAX_CHECK_BYTES) return@execute invalidCheckResponse()
                        it.string()
                    }
                } else ""
                val result = parseManualCheckResponse(response.code, body, channel, config.currentVersion)
                if (result is AppUpdateCheckResult.Available) {
                    if (!isUpdateOrigin(result.downloadUrl.toHttpUrl())) return@execute invalidCheckResponse()
                    return@execute result.copy(changelog = redactSensitiveUrl(result.changelog.replace(config.token, "[redacted]")))
                }
                result
            }
        } catch (error: AppUpdateException) {
            AppUpdateCheckResult.Failed(error.kind, error.message.orEmpty())
        }
    }

    suspend fun downloadApk(
        downloadUrl: String,
        destinationFile: File,
        expectedSha256: String?,
        onProgress: (downloadedBytes: Long, totalBytes: Long?) -> Unit,
    ): DownloadedApk {
        if (config.token.isBlank()) throw AppUpdateException(AppUpdateErrorKind.UNAUTHORIZED, UNAUTHORIZED_MESSAGE)
        val url = downloadUrl.asUpdateUrl()?.takeIf(::isUpdateOrigin)
            ?: throw AppUpdateException(AppUpdateErrorKind.INVALID_RESPONSE, INVALID_RESPONSE_MESSAGE)
        val expected = expectedSha256?.trim()?.takeIf(String::isNotEmpty)
        if (expected != null && !SHA256.matches(expected)) {
            throw AppUpdateException(AppUpdateErrorKind.INVALID_RESPONSE, INVALID_RESPONSE_MESSAGE)
        }
        return execute(url) { response, ensureActive ->
            if (response.code != 200) throw downloadFailure(response)
            val body = response.body
                ?: throw AppUpdateException(AppUpdateErrorKind.INVALID_RESPONSE, INVALID_RESPONSE_MESSAGE)
            val total = body.contentLength().takeIf { it >= 0 }
            if (total != null && total > MAX_APK_BYTES) throw oversizedApk()
            val partial = File(destinationFile.path + ".part").toPath()
            val digest = MessageDigest.getInstance("SHA-256")
            var downloaded = 0L
            var ownsPartial = false
            try {
                ensureActive()
                Files.newOutputStream(partial, CREATE_NEW, WRITE).use { output ->
                    ownsPartial = true
                    val input = body.byteStream()
                    val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                    while (true) {
                        ensureActive()
                        val count = input.read(buffer)
                        if (count == -1) break
                        downloaded += count
                        if (downloaded > MAX_APK_BYTES) throw oversizedApk()
                        output.write(buffer, 0, count)
                        digest.update(buffer, 0, count)
                        onProgress(downloaded, total)
                    }
                }
                if (downloaded == 0L || total != null && downloaded != total) {
                    throw AppUpdateException(AppUpdateErrorKind.INVALID_RESPONSE, INVALID_RESPONSE_MESSAGE)
                }
                val sha256 = digest.digest().joinToString("") { "%02x".format(it) }
                if (expected != null && !sha256.equals(expected, ignoreCase = true)) {
                    throw AppUpdateException(AppUpdateErrorKind.HASH_MISMATCH, "The downloaded APK has the wrong SHA-256 hash.")
                }
                ensureActive()
                val targetPath = destinationFile.toPath()
                try {
                    Files.move(partial, targetPath, ATOMIC_MOVE, REPLACE_EXISTING)
                } catch (_: AtomicMoveNotSupportedException) {
                    Files.move(partial, targetPath, REPLACE_EXISTING)
                }
                DownloadedApk(destinationFile, sha256, downloaded)
            } finally {
                if (ownsPartial) Files.deleteIfExists(partial)
            }
        }
    }

    private fun isUpdateOrigin(url: HttpUrl) =
        url.scheme == origin.scheme && url.host == origin.host && url.port == origin.port

    private suspend fun <T> execute(url: HttpUrl, read: (Response, ensureActive: () -> Unit) -> T): T =
        suspendCancellableCoroutine { continuation ->
            val request = try {
                Request.Builder().url(url).header("X-Update-Token", config.token).build()
            } catch (_: IllegalArgumentException) {
                continuation.resumeWith(Result.failure(AppUpdateException(AppUpdateErrorKind.UNAUTHORIZED, UNAUTHORIZED_MESSAGE)))
                return@suspendCancellableCoroutine
            }
            val call = newCallFactory().newCall(request)
            continuation.invokeOnCancellation { call.cancel() }
            call.enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) {
                    continuation.resumeWith(Result.failure(AppUpdateException(AppUpdateErrorKind.NETWORK, NETWORK_MESSAGE)))
                }

                override fun onResponse(call: Call, response: Response) {
                    val result = runCatching {
                        response.use {
                            val ensureActive = {
                                if (!continuation.isActive) throw CancellationException()
                            }
                            ensureActive()
                            read(it, ensureActive)
                        }
                    }.recoverCatching { error ->
                        when (error) {
                            is AppUpdateException, is CancellationException -> throw error
                            is IOException, is SecurityException ->
                                throw AppUpdateException(AppUpdateErrorKind.NETWORK, NETWORK_MESSAGE)
                            else -> throw error
                        }
                    }
                    continuation.resumeWith(result)
                }
            })
        }

    private fun downloadFailure(response: Response): AppUpdateException = when {
        response.code == 400 && response.peekBody(16 * 1024L).use { "ApkDownloadForbidden" in it.string() } ->
            AppUpdateException(AppUpdateErrorKind.APK_DOWNLOAD_FORBIDDEN,
                "The APK storage server needs a custom CNAME domain to permit APK downloads.")
        response.code == 401 -> AppUpdateException(AppUpdateErrorKind.UNAUTHORIZED, UNAUTHORIZED_MESSAGE)
        else -> AppUpdateException(AppUpdateErrorKind.NETWORK, "The update service could not deliver the APK (HTTP ${response.code}).")
    }

    private fun oversizedApk() =
        AppUpdateException(AppUpdateErrorKind.INVALID_RESPONSE, "The APK exceeds the 512 MiB download limit.")
}

private val SHA256 = Regex("[a-fA-F0-9]{64}")

fun parseManualCheckResponse(
    statusCode: Int, body: String, channel: String, currentVersion: String,
): AppUpdateCheckResult {
    when (statusCode) {
        204 -> return AppUpdateCheckResult.UpToDate(channel)
        401 -> return AppUpdateCheckResult.Failed(AppUpdateErrorKind.UNAUTHORIZED, UNAUTHORIZED_MESSAGE)
        200, 400 -> Unit
        else -> return AppUpdateCheckResult.Failed(AppUpdateErrorKind.NETWORK, "The update service returned HTTP $statusCode.")
    }
    val data = try {
        Json.parseToJsonElement(body) as? JsonObject
    } catch (_: IllegalArgumentException) {
        null
    } ?: return invalidCheckResponse()

    if (statusCode == 400) {
        return if (data.string("error")?.contains("no matching documents found", ignoreCase = true) == true) {
            AppUpdateCheckResult.UpToDate(channel, noReleaseInChannel = true)
        } else invalidCheckResponse()
    }
    val available = (data["update_available"] as? JsonPrimitive)?.takeUnless { it.isString }?.booleanOrNull
        ?: return invalidCheckResponse()
    if (!available) return AppUpdateCheckResult.UpToDate(channel)
    if (currentVersion.isBlank()) return invalidCheckResponse()
    val url = data.string("update_url_apk")?.asUpdateUrl() ?: return invalidCheckResponse()
    val filename = url.pathSegments.last()
    val version = data.string("version")?.trim()?.takeIf(String::isNotEmpty)
        ?: filename.takeIf { it.startsWith("Rex-") && it.endsWith(".apk") }?.removePrefix("Rex-")?.removeSuffix(".apk")
    // Android's installed version code and the archive metadata determine upgrade eligibility;
    // still skip strictly older announced SemVer builds before wasting bandwidth.
    if (version != null) {
        val cmp = compareSemVer(version, currentVersion) ?: return invalidCheckResponse()
        if (cmp < 0) return AppUpdateCheckResult.UpToDate(channel)
    }
    val hashes = listOfNotNull(data["sha256"], (data["hashes"] as? JsonObject)?.get("sha256"))
        .filterNot { it == JsonNull }
        .map { value ->
            (value as? JsonPrimitive)?.takeIf { it.isString }?.content?.trim()?.lowercase()
                ?: return invalidCheckResponse()
        }
        .filter(String::isNotEmpty)
        .distinct()
    val sha256 = hashes.firstOrNull()
    if (hashes.size > 1 || sha256 != null && !SHA256.matches(sha256)) return invalidCheckResponse()
    return AppUpdateCheckResult.Available(
        channel, version, data.string("changelog").orEmpty(),
        (data["critical"] as? JsonPrimitive)?.takeUnless { it.isString }?.booleanOrNull == true, url.toString(), sha256,
    )
}

private fun JsonObject.string(key: String) = (get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content

private fun invalidCheckResponse() =
    AppUpdateCheckResult.Failed(AppUpdateErrorKind.INVALID_RESPONSE, INVALID_RESPONSE_MESSAGE)

private fun String.asUpdateUrl() = toHttpUrlOrNull()?.takeIf {
    it.isHttps && it.username.isEmpty() && it.password.isEmpty()
}

private val SENSITIVE_QUERY_NAMES = setOf(
    "sig", "signature", "token", "x-amz-signature", "ossaccesskeyid",
    "x-amz-security-token", "x-oss-signature", "x-oss-security-token", "x-oss-credential", "security-token",
)
private val QUERY_PAIR = Regex("""(\?|&(?:amp;)?)([^?&#=\s]+)=([^&#\s]*)""")

fun redactSensitiveUrl(raw: String): String = QUERY_PAIR.replace(raw) { match ->
    val name = runCatching { URLDecoder.decode(match.groupValues[2], "UTF-8") }.getOrDefault(match.groupValues[2])
    if (name.lowercase() in SENSITIVE_QUERY_NAMES) "${match.groupValues[1]}${match.groupValues[2]}=[redacted]"
    else match.value
}

private val SEMVER = Regex("""(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?""")

private data class SemVer(val release: List<String>, val prerelease: List<String>)

private fun parseSemVer(version: String): SemVer? {
    val match = SEMVER.matchEntire(version) ?: return null
    val prerelease = match.groupValues[4].takeIf(String::isNotEmpty)?.split('.').orEmpty()
    if (prerelease.any { it.length > 1 && it.startsWith('0') && it.all(Char::isDigit) }) return null
    return SemVer(match.groupValues.subList(1, 4), prerelease)
}

/** Returns null if either input is invalid. Build metadata has no effect on precedence. */
fun compareSemVer(a: String, b: String): Int? {
    val left = parseSemVer(a) ?: return null
    val right = parseSemVer(b) ?: return null
    for ((x, y) in left.release.zip(right.release)) {
        val comparison = compareVersionNumber(x, y)
        if (comparison != 0) return comparison
    }
    if (left.prerelease.isEmpty() || right.prerelease.isEmpty()) {
        return left.prerelease.isEmpty().compareTo(right.prerelease.isEmpty())
    }
    for ((x, y) in left.prerelease.zip(right.prerelease)) {
        val xNumeric = x.all(Char::isDigit)
        val yNumeric = y.all(Char::isDigit)
        val comparison = when {
            xNumeric && yNumeric -> compareVersionNumber(x, y)
            xNumeric != yNumeric -> yNumeric.compareTo(xNumeric)
            else -> x.compareTo(y)
        }
        if (comparison != 0) return comparison
    }
    return left.prerelease.size.compareTo(right.prerelease.size)
}

private fun compareVersionNumber(a: String, b: String) =
    if (a.length == b.length) a.compareTo(b) else a.length.compareTo(b.length)
