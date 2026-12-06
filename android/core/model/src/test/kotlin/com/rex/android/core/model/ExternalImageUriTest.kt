package com.rex.android.core.model

import java.net.URI
import java.net.URLDecoder
import org.junit.Assert.*
import org.junit.Test

class ExternalImageUriTest {
    @Test fun rejectsLocalAndExecutableSchemes() {
        listOf("http://127.0.0.1/test.jpg", "file:///etc/passwd", "javascript:alert(1)",
            "content://media/images/42", "ftp://images.example/image.jpg", "//images.example/image.jpg",
            "https://user:password@images.example/image.jpg", "https:///image.jpg").forEach {
            assertNull(it, normalizeExternalImageUri(it))
        }
    }

    @Test fun wrapsHttpsAndPreservesExistingRexRoutes() {
        val https = "https://images.example/poster%20art.jpg?key=a%2Bb&another=c"
        val result = URI(requireNotNull(normalizeExternalImageUri(https)))
        assertEquals("rex-img://localhost/ext", "${result.scheme}://${result.host}${result.path}")
        assertEquals("url=$https", URLDecoder.decode(result.rawQuery, "UTF-8"))
        assertEquals(result.toString(), normalizeExternalImageUri(result.toString()))
        assertEquals("rex-img://localhost/avatar/a", normalizeExternalImageUri("rex-img://localhost/avatar/a"))
    }
}
