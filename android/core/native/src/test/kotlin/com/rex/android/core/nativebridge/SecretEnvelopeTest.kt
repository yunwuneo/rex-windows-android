package com.rex.android.core.nativebridge

import java.security.ProviderException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import org.junit.Assert.*
import org.junit.Test
import uniffi.rex_ffi.AndroidSecretException

class SecretEnvelopeTest {
    @Test fun authenticatesTargetAndRejectsCorruption() {
        val key = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        val envelope = SecretEnvelope({ Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key) } }, { key })
        val raw = "credential".encodeToByteArray()
        val sealed = envelope.encrypt("catalog:a", raw)
        assertArrayEquals(ByteArray(raw.size), raw)
        assertArrayEquals(byteArrayOf(2, 12), sealed.copyOfRange(0, 2))
        assertEquals("credential", envelope.decrypt("catalog:a", sealed).decodeToString())
        assertThrows(AndroidSecretException.Corrupt::class.java) { envelope.decrypt("catalog:b", sealed) }
        sealed[sealed.lastIndex] = (sealed.last().toInt() xor 1).toByte()
        assertThrows(AndroidSecretException.Corrupt::class.java) { envelope.decrypt("catalog:a", sealed) }
        assertArrayEquals(ByteArray(0), envelope.decrypt("empty", envelope.encrypt("empty", ByteArray(0))))
    }

    @Test fun strongBoxFailureRetriesSystemKeystoreAndMissingKeyFailsClosed() {
        val calls = mutableListOf<Boolean>()
        val provider = preferStrongBox(true) { strongBox ->
            calls.add(strongBox)
            if (strongBox) throw ProviderException("StrongBox unavailable")
            "system"
        }
        assertEquals(listOf(true, false), calls)
        assertEquals("system", provider)
        val raw = "credential".encodeToByteArray()
        val unavailable = SecretEnvelope({ throw ProviderException("Provider unavailable") }, { null })
        assertThrows(AndroidSecretException.Unavailable::class.java) { unavailable.encrypt("catalog:a", raw) }
        assertArrayEquals(ByteArray(raw.size), raw)
    }
}
