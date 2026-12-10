package com.rex.android

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.os.Build
import com.rex.android.core.network.AppUpdateErrorKind
import com.rex.android.core.network.AppUpdateException
import com.rex.android.core.network.compareSemVer
import java.io.File
import java.security.MessageDigest

internal fun verifyApkMetadata(
    installedPkg: String,
    installedVersionCode: Long,
    installedVersionName: String,
    installedCertDigests: Set<String>,
    archivePkg: String,
    archiveVersionCode: Long,
    archiveVersionName: String,
    archiveCertDigests: Set<String>,
    expectedVersionName: String? = null,
) {
    val semVerCmp = compareSemVer(archiveVersionName, installedVersionName)
    val versionMatchesAnnouncement = expectedVersionName == null ||
        compareSemVer(archiveVersionName, expectedVersionName) == 0
    if (archivePkg != installedPkg ||
        archiveVersionCode < installedVersionCode ||
        !versionMatchesAnnouncement ||
        (semVerCmp != null && semVerCmp < 0) ||
        (archiveVersionCode == installedVersionCode && (semVerCmp ?: 0) <= 0)
    ) {
        throw AppUpdateException(AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE,
            "The APK is for a different app, does not match the announced version, or is not newer than the installed version.")
    }
    if (installedCertDigests.isEmpty() || archiveCertDigests != installedCertDigests) {
        throw AppUpdateException(AppUpdateErrorKind.SIGNATURE_MISMATCH,
            "The APK signing certificates differ from the installed app's certificates.")
    }
}

internal class ApkUpdateVerifier(private val context: Context) {
    @Suppress("DEPRECATION")
    fun verify(apk: File, expectedVersionName: String? = null) {
        val pm = context.packageManager
        val flags = if (Build.VERSION.SDK_INT >= 28) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES
        val installed = pm.getPackageInfo(context.packageName, flags)
        val archive = pm.getPackageArchiveInfo(apk.absolutePath, flags)
            ?: throw AppUpdateException(AppUpdateErrorKind.INVALID_RESPONSE, "Android could not read the downloaded APK.")

        verifyApkMetadata(
            installed.packageName, installed.versionCodeCompat(), installed.versionName.orEmpty(), installed.signingDigests(),
            archive.packageName, archive.versionCodeCompat(), archive.versionName.orEmpty(), archive.signingDigests(),
            expectedVersionName = expectedVersionName,
        )
    }

    @Suppress("DEPRECATION")
    private fun PackageInfo.versionCodeCompat(): Long =
        if (Build.VERSION.SDK_INT >= 28) longVersionCode else versionCode.toLong()

    @Suppress("DEPRECATION")
    private fun PackageInfo.signingDigests(): Set<String> {
        val signatures = if (Build.VERSION.SDK_INT >= 28) {
            // The active APK signers must match exactly, including for packages with certificate history.
            signingInfo?.apkContentsSigners
        } else this.signatures
        val digest = MessageDigest.getInstance("SHA-256")
        return signatures.orEmpty().map { signature ->
            digest.digest(signature.toByteArray()).joinToString("") { "%02x".format(it) }
        }.toSet()
    }
}
