package com.rex.android.core.nativebridge

import java.io.File
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class RemediationTest {
    @get:Rule val temp = TemporaryFolder()

    @Test fun permitsOnlyFilesInsideTheTwoCanonicalImageDirectories() {
        val cache = temp.newFolder("cache")
        val files = temp.newFolder("files")
        val images = File(cache, "image-cache").apply { mkdir() }
        val avatars = File(files, "avatars").apply { mkdir() }
        val image = File(images, "a.jpg").apply { createNewFile() }
        val avatar = File(avatars, "a.png").apply { createNewFile() }
        assertEquals(image.canonicalFile, authorizedImageFile(image.path, cache, files))
        assertEquals(avatar.canonicalFile, authorizedImageFile(avatar.path, cache, files))
        assertNull(authorizedImageFile(avatars.path, cache, files))
        assertNull(authorizedImageFile(File(avatars, "../private.png").path, cache, files))
        assertNull(authorizedImageFile(File(files, "avatars-other/a.png").path, cache, files))
    }

    @Test fun remembersTheCredentialDegradationEventWithoutAnActiveSubscriber() {
        val queue = RexEventQueue()
        queue.onEvent("catalog://changed", "{}")
        assertFalse(queue.secretsDegraded.value)
        queue.onEvent("secrets://degraded", "{}")
        queue.onEvent("settings://changed", "{}")
        assertTrue(queue.secretsDegraded.value)
    }

    @Test fun requiresCompatibleNativeClientApi() {
        assertFalse(isMpvApiCompatible(2L shl 16 or 2))
        assertTrue(isMpvApiCompatible(2L shl 16 or 3))
        assertTrue(isMpvApiCompatible(2L shl 16 or 7))
        assertFalse(isMpvApiCompatible(3L shl 16))
    }
}
