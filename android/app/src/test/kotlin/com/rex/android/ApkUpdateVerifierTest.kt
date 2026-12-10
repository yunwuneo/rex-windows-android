package com.rex.android

import com.rex.android.core.network.AppUpdateErrorKind
import com.rex.android.core.network.AppUpdateException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class ApkUpdateVerifierTest {
    private val certificate = setOf("a".repeat(64))

    @Test fun acceptsHigherVersionCode() {
        verify(archiveCode = 11)
    }

    @Test fun acceptsNewerSemVerWithSameVersionCode() {
        verify(archiveCode = 10, archiveVersion = "1.1.0")
    }

    @Test fun rejectsDowngradeOrSameVersion() {
        rejects(AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE) { verify(archiveCode = 9, archiveVersion = "2.0.0") }
        rejects(AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE) { verify(archiveCode = 11, archiveVersion = "0.9.0") }
        rejects(AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE) { verify(archiveCode = 10, archiveVersion = "1.0.0-rc.1") }
        rejects(AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE) { verify(archiveCode = 10, archiveVersion = "1.0.0+build") }
        rejects(AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE) { verify(archiveCode = 10, archiveVersion = "invalid") }
    }

    @Test fun rejectsVersionMismatchAgainstAnnouncement() {
        verify(archiveCode = 11, archiveVersion = "1.2.0", expectedVersion = "1.2.0")
        rejects(AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE) {
            verify(archiveCode = 11, archiveVersion = "1.1.0", expectedVersion = "1.2.0")
        }
    }

    @Test fun rejectsDifferentPackage() {
        rejects(AppUpdateErrorKind.DOWNGRADE_OR_WRONG_PACKAGE) { verify(archivePkg = "com.rex.android.tv") }
    }

    @Test fun rejectsDifferentCertificateSet() {
        rejects(AppUpdateErrorKind.SIGNATURE_MISMATCH) { verify(archiveCert = setOf("b".repeat(64))) }
        rejects(AppUpdateErrorKind.SIGNATURE_MISMATCH) { verify(archiveCert = certificate + "b".repeat(64)) }
    }

    @Test fun rejectsEmptyCertificateSets() {
        rejects(AppUpdateErrorKind.SIGNATURE_MISMATCH) { verify(archiveCert = emptySet()) }
        rejects(AppUpdateErrorKind.SIGNATURE_MISMATCH) { verify(installedCert = emptySet()) }
        rejects(AppUpdateErrorKind.SIGNATURE_MISMATCH) { verify(installedCert = emptySet(), archiveCert = emptySet()) }
    }

    private fun verify(
        archiveCode: Long = 11,
        archiveVersion: String = "1.0.0",
        archivePkg: String = "com.rex.android",
        archiveCert: Set<String> = certificate,
        installedCert: Set<String> = certificate,
        expectedVersion: String? = null,
    ) = verifyApkMetadata(
        "com.rex.android", 10, "1.0.0", installedCert,
        archivePkg, archiveCode, archiveVersion, archiveCert,
        expectedVersionName = expectedVersion,
    )

    private fun rejects(kind: AppUpdateErrorKind, action: () -> Unit) {
        assertEquals(kind, assertThrows(AppUpdateException::class.java) { action() }.kind)
    }
}
