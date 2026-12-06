package com.rex.android.core.nativebridge

import android.security.keystore.KeyPermanentlyInvalidatedException
import java.security.UnrecoverableKeyException
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.rex_ffi.AndroidSecretException

internal const val TRANSFORMATION = "AES/GCM/NoPadding"

internal class SecretEnvelope(
    private val encryptionCipher: () -> Cipher,
    private val decryptionKey: () -> SecretKey?,
) {
    fun encrypt(targetName: String, plaintext: ByteArray): ByteArray {
        try {
            val cipher = encryptionCipher()
            cipher.updateAAD(aad(targetName))
            val iv = cipher.iv
            check(iv.size == IV_BYTES)
            return byteArrayOf(VERSION, IV_BYTES.toByte()) + iv + cipher.doFinal(plaintext)
        } catch (_: Exception) {
            throw AndroidSecretException.Unavailable()
        } finally {
            plaintext.fill(0)
        }
    }

    fun decrypt(targetName: String, ciphertext: ByteArray): ByteArray {
        val prefixSize = 2 + IV_BYTES
        if (ciphertext.size < prefixSize + TAG_BITS / 8 ||
            ciphertext[0] != VERSION || ciphertext[1].toInt() != IV_BYTES) {
            throw AndroidSecretException.Corrupt()
        }
        try {
            val key = decryptionKey() ?: throw AndroidSecretException.Corrupt()
            return Cipher.getInstance(TRANSFORMATION).run {
                init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, ciphertext, 2, IV_BYTES))
                updateAAD(aad(targetName))
                doFinal(ciphertext, prefixSize, ciphertext.size - prefixSize)
            }
        } catch (_: AEADBadTagException) {
            throw AndroidSecretException.Corrupt()
        } catch (_: KeyPermanentlyInvalidatedException) {
            throw AndroidSecretException.Corrupt()
        } catch (_: UnrecoverableKeyException) {
            throw AndroidSecretException.Corrupt()
        } catch (error: AndroidSecretException) {
            throw error
        } catch (_: Exception) {
            throw AndroidSecretException.Unavailable()
        }
    }

    private fun aad(targetName: String) = ("RexAndroid/v1/secret_blob:v2:" + targetName).encodeToByteArray()

    private companion object {
        const val VERSION: Byte = 2
        const val IV_BYTES = 12
        const val TAG_BITS = 128
    }
}
