package com.rex.android

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.provider.Settings
import androidx.core.content.FileProvider
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.rex.android.core.network.AppUpdateCheckResult
import com.rex.android.core.network.AppUpdateClient
import com.rex.android.core.network.AppUpdateErrorKind
import com.rex.android.core.network.AppUpdateException
import com.rex.android.core.network.UpdateEndpointConfig
import com.rex.android.feature.shared.AppUpdatePhase
import com.rex.android.feature.shared.AppUpdateUiState
import com.rex.android.feature.shared.AppUpdaterController
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

internal class AndroidAppUpdater(private val app: RexApplication) : ViewModel(), AppUpdaterController {
    private val preferences = app.getSharedPreferences("rex_updater", Context.MODE_PRIVATE)
    private val defaultChannel = if (BuildConfig.UPDATE_CHANNEL == "stable") "stable" else "beta"
    private val tokenConfigured = BuildConfig.UPDATE_TOKEN.isNotBlank()
    private val updatesDir = File(app.cacheDir, "updates")
    private val client = AppUpdateClient(UpdateEndpointConfig(
        owner = BuildConfig.UPDATE_OWNER,
        platform = BuildConfig.UPDATE_PLATFORM,
        currentVersion = BuildConfig.VERSION_NAME,
        token = BuildConfig.UPDATE_TOKEN,
    ))
    private val verifier = ApkUpdateVerifier(app)
    private val mutableState = MutableStateFlow(initialState(savedChannel() ?: defaultChannel))
    override val state = mutableState.asStateFlow()
    private val channelWrites = MutableStateFlow<String?>(null)
    private var available: AppUpdateCheckResult.Available? = null
    private var verifiedApk: File? = null

    private val loadChannel = viewModelScope.launch {
        val mirrored = savedChannel()
        if (mirrored != null) {
            channelWrites.value = mirrored
            return@launch
        }
        val stored = bestEffortCore {
            // A revision of zero is a synthesized core default rather than a saved preference.
            app.core.settings().firstOrNull { it.key == CHANNEL_SETTING && it.rev > 0 }
                ?.let { (it.value as? JsonPrimitive)?.contentOrNull }?.takeIf(::isChannel)
        }
        if (stored != null && savedChannel() == null) {
            mirrorChannel(stored)
            mutableState.update { it.copy(channel = stored) }
        }
    }

    init {
        viewModelScope.launch {
            channelWrites.filterNotNull().collect { bestEffortCore { app.core.setSetting(CHANNEL_SETTING, JsonPrimitive(it)) } }
        }
    }

    override fun setChannel(channel: String) {
        if (!isChannel(channel) || state.value.busy) return
        if (channel == state.value.channel && channel == savedChannel()) return
        mirrorChannel(channel)
        channelWrites.value = channel
        if (channel == state.value.channel) return
        available = null
        verifiedApk = null
        mutableState.value = initialState(channel)
    }

    override fun checkForUpdates() {
        if (state.value.busy || !tokenConfigured) return
        available = null
        verifiedApk = null
        mutableState.value = initialState(state.value.channel).copy(phase = AppUpdatePhase.Checking)
        viewModelScope.launch {
            loadChannel.join()
            when (val result = client.checkForUpdate(state.value.channel)) {
                AppUpdateCheckResult.Unconfigured -> mutableState.update { it.copy(phase = AppUpdatePhase.Idle) }
                is AppUpdateCheckResult.UpToDate -> mutableState.update {
                    it.copy(phase = AppUpdatePhase.UpToDate, noReleaseInChannel = result.noReleaseInChannel)
                }
                is AppUpdateCheckResult.Available -> {
                    available = result
                    mutableState.update {
                        it.copy(phase = AppUpdatePhase.Available, availableVersion = result.version,
                            changelog = result.changelog, critical = result.critical)
                    }
                }
                is AppUpdateCheckResult.Failed -> fail(result.kind, result.message)
            }
        }
    }

    override fun downloadAndInstall() {
        val update = available ?: return
        if (state.value.phase != AppUpdatePhase.Available) return
        mutableState.update { it.copy(phase = AppUpdatePhase.Downloading) }
        viewModelScope.launch {
            try {
                val destination = withContext(Dispatchers.IO) {
                    if (!updatesDir.isDirectory && !updatesDir.mkdirs()) throw IOException("Could not create APK cache")
                    val staleBefore = System.currentTimeMillis() - APK_CACHE_TTL_MS
                    updatesDir.listFiles { file ->
                        file.lastModified() < staleBefore && (file.name.endsWith(".apk") || file.name.endsWith(".apk.part"))
                    }?.forEach { it.delete() }
                    File(updatesDir, "Rex-update-${UUID.randomUUID()}.apk")
                }
                var lastProgressAt = -PROGRESS_INTERVAL_MS
                val downloaded = client.downloadApk(update.downloadUrl, destination, update.expectedSha256) { bytes, total ->
                    val now = SystemClock.elapsedRealtime()
                    if (now - lastProgressAt >= PROGRESS_INTERVAL_MS || bytes == total) {
                        lastProgressAt = now
                        mutableState.update { it.copy(downloadedBytes = bytes, totalBytes = total) }
                    }
                }
                mutableState.update {
                    it.copy(phase = AppUpdatePhase.Verifying, downloadedBytes = downloaded.sizeBytes,
                        totalBytes = downloaded.sizeBytes)
                }
                withContext(Dispatchers.IO) {
                    try {
                        verifier.verify(downloaded.file, expectedVersionName = update.version)
                    } catch (error: Exception) {
                        downloaded.file.delete()
                        throw error
                    }
                }
                verifiedApk = downloaded.file
                mutableState.update { it.copy(phase = AppUpdatePhase.ReadyToInstall, downloadedSha256 = downloaded.sha256) }
                retryInstall()
            } catch (error: CancellationException) {
                throw error
            } catch (error: AppUpdateException) {
                fail(error.kind, error.message.orEmpty())
            } catch (_: IOException) {
                fail(AppUpdateErrorKind.NETWORK, "Rex could not save the downloaded APK.")
            } catch (_: Exception) {
                fail(AppUpdateErrorKind.INVALID_RESPONSE, "Android could not verify the downloaded APK.")
            }
        }
    }

    override fun openInstallPermissionSettings() {
        if (verifiedApk == null || state.value.phase != AppUpdatePhase.PermissionRequired) return
        val intent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.fromParts("package", app.packageName, null))
        try {
            app.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: ActivityNotFoundException) {
            installPermissionUnavailable()
        } catch (_: SecurityException) {
            installPermissionUnavailable()
        }
    }

    override fun retryInstall() {
        val apk = verifiedApk ?: return
        if (state.value.busy) return
        if (!apk.isFile) {
            verifiedApk = null
            mutableState.update { it.copy(downloadedSha256 = null) }
            fail(AppUpdateErrorKind.NETWORK, "The cached APK is no longer available.")
            return
        }
        try {
            if (!app.packageManager.canRequestPackageInstalls()) {
                mutableState.update { it.copy(phase = AppUpdatePhase.PermissionRequired, errorKind = null, errorMessage = null) }
                return
            }
            val uri = FileProvider.getUriForFile(app, "${app.packageName}.fileprovider", apk)
            val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            app.startActivity(intent)
            mutableState.update { it.copy(phase = AppUpdatePhase.Installing, errorKind = null, errorMessage = null) }
        } catch (_: ActivityNotFoundException) {
            installerUnavailable()
        } catch (_: SecurityException) {
            installerUnavailable()
        } catch (_: IllegalArgumentException) {
            installerUnavailable()
        }
    }

    fun onResume() {
        when (state.value.phase) {
            AppUpdatePhase.Installing -> mutableState.update { it.copy(phase = AppUpdatePhase.ReadyToInstall) }
            AppUpdatePhase.PermissionRequired -> if (canInstallPackages()) {
                mutableState.update { it.copy(phase = AppUpdatePhase.ReadyToInstall) }
            }
            else -> Unit
        }
    }

    override fun resetError() {
        if (state.value.phase != AppUpdatePhase.Error) return
        if (verifiedApk != null) {
            mutableState.update { it.copy(phase = AppUpdatePhase.ReadyToInstall, errorKind = null, errorMessage = null) }
        } else {
            mutableState.value = initialState(state.value.channel)
        }
    }

    private fun savedChannel() = preferences.getString("channel", null)?.takeIf(::isChannel)

    private fun canInstallPackages(): Boolean = try {
        app.packageManager.canRequestPackageInstalls()
    } catch (_: SecurityException) {
        false
    }

    private fun mirrorChannel(channel: String) = preferences.edit().putString("channel", channel).apply()

    private fun initialState(channel: String) = AppUpdateUiState(
        channel = channel, defaultChannel = defaultChannel, tokenConfigured = tokenConfigured,
    )

    private fun fail(kind: AppUpdateErrorKind, message: String) {
        mutableState.update { it.copy(phase = AppUpdatePhase.Error, errorKind = kind, errorMessage = message) }
    }

    private fun installPermissionUnavailable() =
        fail(AppUpdateErrorKind.INSTALL_PERMISSION_UNAVAILABLE, "This device does not offer an app install permission screen.")

    private fun installerUnavailable() =
        fail(AppUpdateErrorKind.INSTALLER_UNAVAILABLE, "This device could not open the package installer.")

    private suspend fun <T> bestEffortCore(action: suspend () -> T): T? = try {
        action()
    } catch (error: CancellationException) {
        throw error
    } catch (_: Exception) {
        null
    }

    private companion object {
        const val CHANNEL_SETTING = "updates.channel"
        const val PROGRESS_INTERVAL_MS = 150L
        // Another Activity or Android's installer may still be using a recent APK.
        const val APK_CACHE_TTL_MS = 24 * 60 * 60 * 1000L
        fun isChannel(channel: String) = channel == "beta" || channel == "stable"
    }
}
