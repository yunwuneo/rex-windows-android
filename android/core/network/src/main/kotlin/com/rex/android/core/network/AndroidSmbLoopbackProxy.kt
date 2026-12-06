package com.rex.android.core.network

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import com.hierynomus.msfscc.FileAttributes
import com.hierynomus.msdtyp.AccessMask
import com.hierynomus.mssmb2.SMB2CreateDisposition
import com.hierynomus.mssmb2.SMB2CreateOptions
import com.hierynomus.mssmb2.SMB2Dialect
import com.hierynomus.mssmb2.SMB2ShareAccess
import com.hierynomus.protocol.transport.TransportException
import com.hierynomus.smbj.SMBClient
import com.hierynomus.smbj.SmbConfig
import com.hierynomus.smbj.auth.AuthenticationContext
import com.hierynomus.smbj.auth.NtlmAuthenticator
import com.hierynomus.smbj.share.DiskEntry
import com.hierynomus.smbj.share.DiskShare
import com.rex.android.core.nativebridge.RexAppError
import com.rex.android.core.nativebridge.RexCoreRepository
import com.rex.android.core.model.SmbShare
import java.io.Closeable
import java.io.IOException
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import uniffi.rex_ffi.SmbResolvedUrl

fun SmbShare.documentUri(relative: List<String>): String {
    val address = if (':' in host && !host.startsWith('[')) "[$host]" else host
    val builder = Uri.Builder().scheme("smb").encodedAuthority("$address:$port").appendPath(share)
    rootPath.split('/', '\\').filter(String::isNotEmpty).forEach(builder::appendPath)
    relative.forEach(builder::appendPath)
    return builder.build().toString()
}

data class SmbDirectoryEntry(val name: String, val directory: Boolean, val size: Long, val modifiedAt: Long) {
    val playable get() = !directory && name.substringAfterLast('.', "").lowercase() in
        setOf("mp4", "mkv", "avi", "mov", "m4v", "ts", "m2ts", "webm", "flv", "wmv", "mpg", "mpeg", "rmvb", "vob", "3gp", "iso")
}

class AndroidSmbDirectoryBrowser(private val repository: RexCoreRepository) : Closeable {
    private val pool = SmbConnectionPool()

    suspend fun list(share: SmbShare, relative: List<String>): List<SmbDirectoryEntry> = withContext(Dispatchers.IO) {
        val target = repository.resolveSmb(share.documentUri(relative))
        if (target.shareId != share.id || target.pathSegments != target.rootSegments + relative) {
            target.password?.fill(0)
            throw RexAppError("smb.shareChanged", "The directory belongs to a different SMB share")
        }
        try {
            pool.list(target)
        } catch (error: RexAppError) {
            throw error
        } catch (_: Exception) {
            throw RexAppError("smb.listFailed", "The SMB directory could not be opened", retryable = true)
        }
    }

    override fun close() = pool.close()
}

class AndroidSmbLoopbackProxy(context: Context, private val repository: RexCoreRepository) : Closeable {
    private val network = context.getSystemService(ConnectivityManager::class.java)
    private val server = SmbLoopbackServer()
    private val pool = SmbConnectionPool()
    private val sessions = mutableMapOf<String, String>()
    private val callback = object : ConnectivityManager.NetworkCallback() {
        override fun onLost(network: Network) = pool.invalidate()
    }

    init {
        network.registerDefaultNetworkCallback(callback)
    }

    suspend fun openVideo(session: String, uri: String): String = withContext(Dispatchers.IO) {
        val authorized = repository.resolveSmb(uri)
        val share = authorized.shareId
        pool.open(authorized).close()
        synchronized(sessions) {
            check(session !in sessions)
            server.lease(session, authorized.pathSegments.last()) {
                val target = runBlocking { repository.resolveSmb(uri) }
                pool.open(requireShare(target, share))
            }.also { sessions[session] = uri }
        }
    }

    suspend fun openSubtitle(session: String, uri: String): String = withContext(Dispatchers.IO) {
        val video = synchronized(sessions) { sessions[session] } ?: throw IOException("SMB video lease is closed")
        val first = repository.resolveSmbSubtitle(video, uri)
        val share = first.shareId
        pool.open(first).use(::validateSubtitleSize)
        synchronized(sessions) {
            if (sessions[session] != video) throw IOException("SMB video lease is closed")
            server.lease(session, first.pathSegments.last()) {
                val target = runBlocking { repository.resolveSmbSubtitle(video, uri) }
                val file = pool.open(requireShare(target, share))
                try {
                    validateSubtitleSize(file)
                    file
                } catch (error: Exception) {
                    file.close()
                    throw error
                }
            }
        }
    }

    fun revokeSession(session: String) = synchronized(sessions) {
        sessions.remove(session)
        server.revoke(session)
    }

    override fun close() {
        network.unregisterNetworkCallback(callback)
        synchronized(sessions) {
            sessions.clear()
            server.close()
        }
        pool.close()
    }

    private fun validateSubtitleSize(file: OffsetFile) {
        if (file.length > 20 * 1024 * 1024L) throw RexAppError("smb.subtitleTooLarge", "SMB subtitle exceeds 20 MiB")
    }

    private fun requireShare(target: SmbResolvedUrl, share: String): SmbResolvedUrl {
        if (target.shareId == share) return target
        target.password?.fill(0)
        throw RexAppError("smb.shareChanged", "SMB lease share changed")
    }
}

private class SmbConnectionPool : Closeable {
    private val config = SmbConfig.builder()
        .withTimeout(15, TimeUnit.SECONDS)
        .withSoTimeout(20, TimeUnit.SECONDS)
        .withMultiProtocolNegotiate(false)
        .withDialects(SMB2Dialect.SMB_3_1_1, SMB2Dialect.SMB_3_0_2, SMB2Dialect.SMB_3_0,
            SMB2Dialect.SMB_2_1, SMB2Dialect.SMB_2_0_2)
        .withDfsEnabled(false)
        .withAuthenticators(listOf(NtlmAuthenticator.Factory()))
        .build()
    private val entries = mutableMapOf<Key, Entry>()
    private val randomSalt = ByteArray(32).also(SecureRandom()::nextBytes)
    private val maintenance = Executors.newSingleThreadScheduledExecutor()
    private var closed = false

    private data class Key(val host: String, val port: Int, val share: String, val fingerprint: String)
    private class Entry(val client: SMBClient, val share: DiskShare) {
        var users = 0
        var lastUse = System.nanoTime()
    }

    init {
        maintenance.scheduleWithFixedDelay(::reap, 5, 5, TimeUnit.SECONDS)
    }

    fun open(target: SmbResolvedUrl): OffsetFile {
        val key = key(target)
        val entry = try { acquire(key, target) } finally { target.password?.fill(0) }
        val ancestors = mutableListOf<DiskEntry>()
        var file: com.hierynomus.smbj.share.File? = null
        try {
            if (target.pathSegments.isEmpty() || target.share.equals("IPC$", true)) throw IOException("Invalid SMB file")
            for (count in 1 until target.pathSegments.size) {
                val path = target.pathSegments.take(count).joinToString("\\")
                // Hold each directory open without FILE_SHARE_DELETE during validation and file use.
                val parent = entry.share.openDirectory(path, READ_ATTRIBUTES, null, READ_SHARE,
                    SMB2CreateDisposition.FILE_OPEN, NO_REPARSE)
                ancestors.add(parent)
                rejectReparse(parent)
            }
            file = entry.share.openFile(target.pathSegments.joinToString("\\"), READ_FILE, null, READ_SHARE,
                SMB2CreateDisposition.FILE_OPEN, NO_REPARSE)
            rejectReparse(file)
            val handle = file
            val info = handle.fileInformation
            return object : OffsetFile {
                override val length = info.standardInformation.endOfFile.also { require(it >= 0) }
                override val etag = "\"${length.toString(16)}-${info.basicInformation.lastWriteTime.toEpochMillis().toString(16)}\""
                override fun read(buffer: ByteArray, offset: Long, limit: Int): Int {
                    try {
                        return handle.read(buffer, offset, 0, limit)
                    } catch (error: Exception) {
                        evictOnTransport(key, entry, error)
                        throw IOException("SMB read failed")
                    }
                }

                override fun close() {
                    closeFiles(handle, ancestors)
                    release(entry)
                }
            }
        } catch (error: Exception) {
            evictOnTransport(key, entry, error)
            closeFiles(file, ancestors)
            release(entry)
            throw error
        }
    }

    fun list(target: SmbResolvedUrl): List<SmbDirectoryEntry> {
        val key = key(target)
        val entry = try { acquire(key, target) } finally { target.password?.fill(0) }
        val ancestors = mutableListOf<DiskEntry>()
        try {
            if (target.share.equals("IPC$", true)) throw IOException("Invalid SMB directory")
            val segments = target.pathSegments
            for (count in 1 until segments.size) {
                val parent = entry.share.openDirectory(segments.take(count).joinToString("\\"), READ_ATTRIBUTES, null,
                    READ_SHARE, SMB2CreateDisposition.FILE_OPEN, NO_REPARSE)
                ancestors.add(parent)
                rejectReparse(parent)
            }
            return entry.share.openDirectory(segments.joinToString("\\"), READ_DIRECTORY, null, READ_SHARE,
                SMB2CreateDisposition.FILE_OPEN, NO_REPARSE).use { directory ->
                rejectReparse(directory)
                directory.iterator().asSequence().take(20_000).mapNotNull { child ->
                    val name = child.fileName
                    val attributes = child.fileAttributes
                    if (name == "." || name == ".." || name.any { it == '/' || it == '\\' || it.isISOControl() } ||
                        attributes and FileAttributes.FILE_ATTRIBUTE_REPARSE_POINT.value != 0L) return@mapNotNull null
                    SmbDirectoryEntry(name, attributes and FileAttributes.FILE_ATTRIBUTE_DIRECTORY.value != 0L,
                        child.endOfFile.coerceAtLeast(0), child.lastWriteTime.toEpochMillis())
                }.toList()
            }
        } catch (error: Exception) {
            evictOnTransport(key, entry, error)
            throw error
        } finally {
            closeFiles(null, ancestors)
            release(entry)
        }
    }

    @Synchronized
    private fun acquire(key: Key, target: SmbResolvedUrl): Entry {
        check(!closed)
        entries[key]?.let { it.users++; return it }
        if (entries.size >= 64) throw IOException("SMB connection capacity exceeded")
        val client = SMBClient(config)
        try {
            val connection = client.connect(target.host, target.port.toInt())
            val decoded = target.password?.let { Charsets.UTF_8.decode(ByteBuffer.wrap(it)) }
            val password = decoded?.let { chars -> CharArray(chars.remaining()).also(chars::get) }
            if (decoded?.hasArray() == true) decoded.array().fill('\u0000')
            val auth = when (target.authMode) {
                "password" -> AuthenticationContext(target.userName, requireNotNull(password), target.domain)
                "guest" -> AuthenticationContext.guest()
                else -> throw RexAppError("smb.credentialsRequired", "Choose guest access or enter SMB credentials on Android")
            }
            val session = try { connection.authenticate(auth) } finally {
                password?.fill('\u0000')
                auth.password?.fill('\u0000')
            }
            val share = session.connectShare(target.share) as? DiskShare ?: throw IOException("SMB disk share required")
            return Entry(client, share).also { it.users = 1; entries[key] = it }
        } catch (error: Exception) {
            runCatching { client.close() }
            throw error
        }
    }

    @Synchronized
    private fun release(entry: Entry) {
        entry.users--
        entry.lastUse = System.nanoTime()
    }

    private fun key(target: SmbResolvedUrl): Key {
        val hash = MessageDigest.getInstance("SHA-256")
        hash.update(randomSalt)
        listOf(target.authMode, target.userName.orEmpty(), target.domain.orEmpty()).forEach {
            hash.update(it.encodeToByteArray())
            hash.update(0)
        }
        target.password?.let(hash::update)
        return Key(target.host.lowercase(), target.port.toInt(), target.share.lowercase(),
            Base64.getEncoder().encodeToString(hash.digest()))
    }

    private fun evictOnTransport(key: Key, entry: Entry, error: Exception) {
        if (generateSequence<Throwable>(error) { it.cause }.any { it is TransportException }) {
            synchronized(this) { entries.remove(key, entry) }
            runCatching { entry.client.close() }
        }
    }

    private fun rejectReparse(entry: DiskEntry) {
        val attrs = entry.fileInformation.basicInformation.fileAttributes
        if (attrs and FileAttributes.FILE_ATTRIBUTE_REPARSE_POINT.value != 0L) {
            throw RexAppError("smb.reparsePointRejected", "SMB reparse points are blocked")
        }
    }

    private fun closeFiles(file: DiskEntry?, ancestors: List<DiskEntry>) {
        runCatching { file?.close() }
        ancestors.asReversed().forEach { runCatching { it.close() } }
    }

    private fun reap() {
        val cutoff = System.nanoTime() - TimeUnit.SECONDS.toNanos(60)
        val expired = synchronized(this) {
            entries.filterValues { it.users == 0 && it.lastUse < cutoff }.values.toList().also {
                entries.values.removeAll(it.toSet())
            }
        }
        expired.forEach { runCatching { it.client.close() } }
    }

    fun invalidate() {
        val retired = synchronized(this) { entries.values.toList().also { entries.clear() } }
        retired.forEach { runCatching { it.client.close() } }
    }

    override fun close() {
        synchronized(this) { closed = true }
        maintenance.shutdownNow()
        invalidate()
    }

    private companion object {
        val READ_ATTRIBUTES = setOf(AccessMask.FILE_READ_ATTRIBUTES)
        val READ_FILE = setOf(AccessMask.GENERIC_READ)
        val READ_DIRECTORY = setOf(AccessMask.FILE_READ_ATTRIBUTES, AccessMask.FILE_LIST_DIRECTORY)
        val READ_SHARE = setOf(SMB2ShareAccess.FILE_SHARE_READ)
        val NO_REPARSE = setOf(SMB2CreateOptions.FILE_OPEN_REPARSE_POINT)
    }
}
