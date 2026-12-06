package com.rex.android.core.nativebridge

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import java.security.InvalidAlgorithmParameterException
import java.security.KeyStore
import java.security.ProviderException
import java.security.UnrecoverableKeyException
import java.util.concurrent.locks.ReentrantLock
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import kotlin.concurrent.withLock
import uniffi.rex_ffi.AndroidSecretBridge

class AndroidKeystoreSecretBridge(context: Context) : AndroidSecretBridge {
    private val packageManager = context.applicationContext.packageManager

    override fun isAvailable(): Boolean = runCatching { keyStore() }.isSuccess

    private val envelope = SecretEnvelope(::newEncryptionCipher, ::existingKey)

    override fun encrypt(targetName: String, plaintext: ByteArray): ByteArray =
        envelope.encrypt(targetName, plaintext)

    override fun decrypt(targetName: String, ciphertext: ByteArray): ByteArray =
        envelope.decrypt(targetName, ciphertext)

    private fun newEncryptionCipher(): Cipher = keyLock.withLock {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        try {
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
        } catch (_: KeyPermanentlyInvalidatedException) {
            keyStore().deleteEntry(ALIAS)
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
        } catch (_: UnrecoverableKeyException) {
            keyStore().deleteEntry(ALIAS)
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
        }
        cipher
    }

    private fun getOrCreateKey(): SecretKey {
        existingKey()?.let { return it }
        return keyLock.withLock {
            existingKey()?.let { return@withLock it }
            preferStrongBox(
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
                    packageManager.hasSystemFeature(PackageManager.FEATURE_STRONGBOX_KEYSTORE),
                ::generateKey,
            )
        }
    }

    private fun generateKey(strongBox: Boolean): SecretKey {
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setRandomizedEncryptionRequired(true)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            spec.setIsStrongBoxBacked(strongBox)
        }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER).run {
            init(spec.build())
            generateKey()
        }
    }

    private fun keyStore(): KeyStore = KeyStore.getInstance(PROVIDER).apply { load(null) }

    private fun existingKey(): SecretKey? = keyStore().getKey(ALIAS, null) as? SecretKey

    private companion object {
        val keyLock = ReentrantLock()
        const val PROVIDER = "AndroidKeyStore"
        const val ALIAS = "com.rex.android.secret_master_key.v1"
    }
}

internal fun <T> preferStrongBox(available: Boolean, generate: (Boolean) -> T): T {
    if (available) {
        try {
            return generate(true)
        } catch (_: ProviderException) {
            // StrongBoxUnavailableException extends ProviderException.
        } catch (_: InvalidAlgorithmParameterException) {
            // Some devices cannot allocate an AES-256 StrongBox key.
        }
    }
    return generate(false)
}
