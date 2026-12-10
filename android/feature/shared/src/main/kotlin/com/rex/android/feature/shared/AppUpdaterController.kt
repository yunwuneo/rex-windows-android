package com.rex.android.feature.shared

import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.res.stringResource
import com.rex.android.core.network.AppUpdateErrorKind
import kotlinx.coroutines.flow.StateFlow
import kotlin.math.roundToInt

enum class AppUpdatePhase {
    Idle, Checking, UpToDate, Available, Downloading, Verifying, PermissionRequired, ReadyToInstall, Installing, Error,
}

data class AppUpdateUiState(
    val channel: String = "beta",
    val defaultChannel: String = "beta",
    val tokenConfigured: Boolean = false,
    val phase: AppUpdatePhase = AppUpdatePhase.Idle,
    val noReleaseInChannel: Boolean = false,
    val availableVersion: String? = null,
    val changelog: String = "",
    val critical: Boolean = false,
    val downloadedBytes: Long = 0,
    val totalBytes: Long? = null,
    val downloadedSha256: String? = null,
    val errorKind: AppUpdateErrorKind? = null,
    val errorMessage: String? = null,
    val portalUrl: String = "https://updates.neo7.cn/",
) {
    val busy: Boolean
        get() = when (phase) {
            AppUpdatePhase.Checking, AppUpdatePhase.Downloading, AppUpdatePhase.Verifying, AppUpdatePhase.Installing -> true
            else -> false
        }

    val downloadFraction: Float?
        get() = totalBytes?.takeIf { it > 0 }?.let { (downloadedBytes.toFloat() / it).coerceIn(0f, 1f) }
}

interface AppUpdaterController {
    val state: StateFlow<AppUpdateUiState>
    fun setChannel(channel: String)
    fun checkForUpdates()
    fun downloadAndInstall()
    fun openInstallPermissionSettings()
    fun retryInstall()
    fun resetError()
}

val LocalAppUpdater = staticCompositionLocalOf<AppUpdaterController?> { null }

@Composable
fun appUpdateChannels() = listOf("beta" to stringResource(R.string.update_beta), "stable" to stringResource(R.string.update_stable))

@Composable
fun appUpdateStatus(state: AppUpdateUiState): String? {
    if (!state.tokenConfigured) return stringResource(R.string.update_unconfigured)
    return when (state.phase) {
        AppUpdatePhase.Idle -> null
        AppUpdatePhase.Checking -> stringResource(R.string.update_checking)
        AppUpdatePhase.UpToDate -> stringResource(
            if (state.noReleaseInChannel) R.string.update_no_release else R.string.update_up_to_date,
        )
        AppUpdatePhase.Available -> state.availableVersion?.let { stringResource(R.string.update_available_version, it) }
            ?: stringResource(R.string.update_available)
        AppUpdatePhase.Downloading -> {
            val downloaded = state.downloadedBytes / 1_048_576.0
            val fraction = state.downloadFraction
            val total = state.totalBytes
            if (fraction == null || total == null) stringResource(R.string.update_downloading, downloaded)
            else stringResource(R.string.update_download_progress,
                downloaded, total / 1_048_576.0, (fraction * 100).roundToInt())
        }
        AppUpdatePhase.Verifying -> stringResource(R.string.update_verifying)
        AppUpdatePhase.PermissionRequired -> stringResource(R.string.update_permission_required)
        AppUpdatePhase.ReadyToInstall -> stringResource(R.string.update_ready)
        AppUpdatePhase.Installing -> stringResource(R.string.update_installing)
        AppUpdatePhase.Error -> when (state.errorKind) {
            AppUpdateErrorKind.UNAUTHORIZED -> stringResource(R.string.update_error_unauthorized)
            AppUpdateErrorKind.APK_DOWNLOAD_FORBIDDEN -> stringResource(R.string.update_error_apk_download_forbidden)
            AppUpdateErrorKind.NETWORK -> stringResource(R.string.update_error_network)
            AppUpdateErrorKind.INVALID_RESPONSE -> stringResource(R.string.update_error_invalid_response)
            AppUpdateErrorKind.HASH_MISMATCH -> stringResource(R.string.update_error_hash_mismatch)
            AppUpdateErrorKind.SIGNATURE_MISMATCH -> stringResource(R.string.update_error_signature_mismatch)
            AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE -> stringResource(R.string.update_error_package)
            AppUpdateErrorKind.INSTALL_PERMISSION_UNAVAILABLE -> stringResource(R.string.update_error_permission_unavailable)
            AppUpdateErrorKind.INSTALLER_UNAVAILABLE -> stringResource(R.string.update_error_installer_unavailable)
            null -> state.errorMessage
        }
    }
}
