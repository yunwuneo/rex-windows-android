package com.rex.android.core.nativebridge

import android.content.Context
import android.os.Build
import com.rex.android.core.model.*
import java.io.File
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.*
import uniffi.rex_ffi.RexCoreHandle
import uniffi.rex_ffi.RexFfiException
import uniffi.rex_ffi.RexImgFileResult
import uniffi.rex_ffi.SmbResolvedUrl

class RexAppError(
    val code: String,
    override val message: String,
    val retryable: Boolean = false,
    val details: JsonElement? = null,
) : Exception(message)

class RexCoreRepository(context: Context, private val platform: String) {
    private val app = context.applicationContext
    private val eventQueue = RexEventQueue()
    private val lifecycle = Mutex()
    private var handle: RexCoreHandle? = null
    private var closed = false
    val events = eventQueue.events
    val secretsDegraded = eventQueue.secretsDegraded

    private suspend fun currentHandle() = lifecycle.withLock {
        if (closed) throw RexAppError("core.closed", "Rex Core is shut down")
        handle ?: openHandle().also { handle = it }
    }

    private fun openHandle(): RexCoreHandle {
        val prefs = app.getSharedPreferences("rex_device", Context.MODE_PRIVATE)
        val deviceId = prefs.getString("id", null) ?: UUID.randomUUID().toString().also {
            check(prefs.edit().putString("id", it).commit())
        }
        return RexCoreHandle(
            app.filesDir.absolutePath, app.cacheDir.absolutePath,
            deviceId, Build.MODEL, platform, AndroidKeystoreSecretBridge(app), eventQueue,
        )
    }

    private suspend fun <T> invoke(block: suspend RexCoreHandle.() -> T): T =
        withContext(Dispatchers.Default) {
            try {
                currentHandle().block()
            } catch (error: RexFfiException.App) {
                val details = error.detailsJson?.let { runCatching { json.parseToJsonElement(it) }.getOrNull() }
                throw RexAppError(error.code, error.message, error.retryable, details)
            } catch (_: LinkageError) {
                throw RexAppError("core.unavailable", "The Rex native library is unavailable on this device")
            } catch (_: kotlinx.serialization.SerializationException) {
                throw RexAppError("core.invalidPayload", "Rex Core returned an invalid response")
            }
        }

    private suspend inline fun <reified T> read(crossinline call: suspend RexCoreHandle.() -> String): T =
        invoke { json.decodeFromString<T>(call()) }

    suspend fun catalogList(): List<CatalogView> = read { drivembyCatalogList() }
    suspend fun views(catalogId: String): List<MediaItem> = read<MediaList> { drivembyGetViews(catalogId) }.items
    suspend fun items(catalogId: String, query: JsonObject): MediaList =
        read { drivembyGetItems(catalogId, json.encodeToString(query)) }
    suspend fun item(catalogId: String, id: String): MediaItem = read { drivembyGetItem(catalogId, id) }
    suspend fun resume(catalogId: String): MediaList = read { drivembyGetResume(catalogId, null, null) }
    suspend fun playbackInfo(catalogId: String, id: String, mediaSourceId: String? = null): PlaybackInfo =
        read { drivembyGetPlaybackInfo(catalogId, id, mediaSourceId) }
    suspend fun resolveCatalogPlayback(catalogId: String, id: String, mediaSourceId: String? = null): PlaybackTarget =
        read { drivembyResolvePlayback(catalogId, id, mediaSourceId) }
    suspend fun openCatalogPlaybackProxy(catalogId: String, id: String, sourceId: String?, generation: ULong): PlaybackTarget =
        read { drivembyOpenPlaybackProxy(catalogId, id, sourceId, generation) }
    suspend fun releaseCatalogPlaybackProxy(generation: ULong) =
        invoke { drivembyReleasePlaybackProxy(generation) }
    suspend fun preflightSmbSource(catalogId: String, id: String, sourceId: String) {
        val target = resolveCatalogPlayback(catalogId, id, sourceId)
        if (target.uri.startsWith("smb://", true)) resolveSmb(target.uri).password?.fill(0)
    }
    suspend fun environments(): List<ViewingEnvironment> = read { environmentList() }
    suspend fun activeEnvironment(): ViewingEnvironment? = read { environmentGetActive() }
    suspend fun environment(id: String): ViewingEnvironment = read { environmentGet(id) }
    suspend fun selectEnvironment(id: String) = invoke { environmentSetActive(id); Unit }
    suspend fun boards(id: String): List<HomeBoard> = read { boardList(id) }
    suspend fun modules(): List<RexModule> = read { rexscriptListModules() }
    suspend fun moduleList(request: JsonObject): JsonElement = read { rexscriptList(json.encodeToString(request)) }
    suspend fun moduleSearch(request: JsonObject): JsonElement = read { rexscriptSearch(json.encodeToString(request)) }
    suspend fun settings(): List<SettingRecord> = read { settingsGetAll() }
    suspend fun setSetting(key: String, value: JsonElement) = invoke {
        settingsSet(json.encodeToString(buildJsonObject { put("key", key); put("value", value) }))
        Unit
    }
    suspend fun setSettings(values: Map<String, JsonElement>): List<SettingRecord> = read {
        settingsSetBatch(buildJsonArray {
            values.forEach { (key, value) -> addJsonObject { put("key", key); put("value", value) } }
        }.toString())
    }
    suspend fun services(): List<ServiceConfig> = read { serviceConfigList(null) }
    suspend fun smbShares(): List<SmbShare> = read { smbShareList() }
    suspend fun subscriptions(environmentId: String): List<Subscription> = read { subscriptionList(environmentId, null) }
    suspend fun downloads(environmentId: String?): List<Download> = read { downloadList(environmentId) }
    suspend fun reportPlayback(report: PlaybackReport) =
        invoke { drivembyReportPlaybackEvent(json.encodeToString(report)); Unit }
    suspend fun skipSegments(request: JsonObject): List<SkipSegment> =
        read<SkipSegments> { skipListSegments(json.encodeToString(request)) }.segments
    suspend fun openPluginStream(candidateId: String, generation: ULong): String =
        invoke { rexscriptOpenStream(candidateId, generation) }
    suspend fun releasePluginGeneration(generation: ULong) = invoke { rexscriptReleaseGeneration(generation) }

    suspend fun nextUp(id: String, limit: UInt? = null): MediaList =
        read { drivembyGetNextUp(id, null, limit) }
    suspend fun latest(id: String, parent: String?, limit: UInt?): List<MediaItem> =
        read { drivembyGetLatest(id, parent, limit) }
    suspend fun watchlist(id: String, request: JsonObject): MediaList =
        read { drivembyGetWatchlist(id, request.toString()) }
    suspend fun upcoming(id: String): MediaList =
        read { drivembyGetUpcoming(id, null, 60u) }
    suspend fun seasons(id: String, series: String): MediaList =
        read { drivembyGetSeasons(id, series) }
    suspend fun episodes(id: String, series: String, request: JsonObject): MediaList =
        read { drivembyGetEpisodes(id, series, request.toString()) }
    suspend fun similar(id: String, item: String): MediaList =
        read { drivembyGetSimilar(id, item, 20u) }
    suspend fun person(id: String, person: String): JsonObject =
        read { drivembyGetPersonDetail(id, person) }
    suspend fun personItems(id: String, person: String): MediaList =
        read { drivembyGetPersonItems(id, person, null.toString()) }
    suspend fun watchlisted(item: MediaItem, value: Boolean): JsonElement =
        read { drivembySetWatchlist(item.catalogId, item.id, value) }
    suspend fun favorite(item: MediaItem, value: Boolean): JsonElement =
        read { drivembySetFavorite(item.catalogId, item.id, value) }
    suspend fun played(item: MediaItem, value: Boolean): JsonElement =
        read { drivembySetPlayed(item.catalogId, item.id, value) }
    suspend fun hideResume(item: MediaItem, hide: Boolean): JsonElement =
        read { drivembyHideFromResume(item.catalogId, item.id, hide) }
    suspend fun createEnvironment(request: JsonObject): ViewingEnvironment =
        read { environmentCreate(request.toString()) }
    suspend fun updateEnvironment(request: JsonObject): ViewingEnvironment =
        read { environmentUpdate(request.toString()) }
    suspend fun orderEnvironments(ids: List<String>): JsonElement =
        read { environmentReorder(ids) }
    suspend fun rememberRoute(id: String, route: JsonObject): JsonElement =
        read { environmentSaveRoute(buildJsonObject { put("environmentId", id); put("route", route) }.toString()) }
    suspend fun createBoard(request: JsonObject): HomeBoard =
        read { boardCreate(request.toString()) }
    suspend fun updateBoard(request: JsonObject): HomeBoard =
        read { boardUpdate(request.toString()) }
    suspend fun duplicateBoard(id: String, environment: String): HomeBoard =
        read { boardDuplicate(id, environment) }
    suspend fun orderBoards(id: String, ids: List<String>): JsonElement =
        read { boardReorder(id, ids) }
    suspend fun deleteBoard(id: String): JsonElement =
        read { boardDelete(id) }
    suspend fun exportBoard(id: String): JsonElement =
        read { boardExport(id) }
    suspend fun importBoard(id: String, text: String): HomeBoard =
        read { boardImportJson(id, text) }
    suspend fun subscribeBoard(id: String, url: String): HomeBoard =
        read { boardSubscribeUrl(id, url, null) }
    suspend fun syncBoard(id: String): JsonElement =
        read { boardSyncSubscribed(id) }
    suspend fun detachBoard(id: String, rev: Long): HomeBoard =
        read { boardDetachSubscription(id, rev) }
    suspend fun importModuleUrl(url: String): JsonElement =
        read { rexscriptImportUrl(url) }
    suspend fun importModuleSource(url: String): JsonElement =
        read { rexscriptImportSource(url) }
    suspend fun importModuleFile(request: JsonObject): JsonElement =
        read { rexscriptImportLocalSourceText(request.toString()) }
    suspend fun orderModules(ids: List<String>): JsonElement =
        read { rexscriptReorderModules(ids) }
    suspend fun enableModule(request: JsonObject): JsonElement =
        read { rexscriptSetModuleEnabled(request.toString()) }
    suspend fun moduleParams(id: String): JsonArray =
        read { rexscriptGetModuleParams(id) }
    suspend fun setModuleParams(request: JsonObject): JsonElement =
        read { rexscriptSetModuleParams(request.toString()) }
    suspend fun updateModule(id: String): JsonElement =
        read { rexscriptUpdateModule(id) }
    suspend fun rollbackModule(id: String): JsonElement =
        read { rexscriptRollbackModule(id) }
    suspend fun removeModule(id: String): JsonElement =
        read { rexscriptUninstallModule(id) }
    suspend fun moduleDetail(request: JsonObject): JsonElement =
        read { rexscriptDetail(request.toString()) }
    suspend fun moduleStream(request: JsonObject): JsonElement =
        read { rexscriptResolveStream(request.toString()) }
    suspend fun tmdbConfig(): JsonObject =
        read { rexscriptGetTmdbConfig() }
    suspend fun configureTmdb(request: JsonObject): JsonElement =
        read { rexscriptSetTmdbConfig(request.toString()) }
    suspend fun searchHistory(id: String): JsonArray =
        read { searchHistoryList(id, 20u) }
    suspend fun addSearch(id: String, query: String, scope: String?): JsonElement =
        read { searchHistoryAdd(id, query, scope) }
    suspend fun deleteSearch(id: String): JsonElement =
        read { searchHistoryDelete(id) }
    suspend fun clearSearch(id: String): JsonElement =
        read { searchHistoryClear(id) }
    suspend fun login(request: JsonObject): CatalogView =
        read { drivembyLogin(request.toString()) }
    suspend fun probe(request: JsonObject): JsonObject =
        read { drivembyProbe(request.toString()) }
    suspend fun editCatalog(request: JsonObject): CatalogView =
        read { drivembyUpdateCatalogMeta(request.toString()) }
    suspend fun logout(id: String): JsonElement =
        read { drivembyLogout(id) }
    suspend fun saveShare(request: JsonObject): SmbShare =
        read { smbShareUpsert(request.toString()) }
    suspend fun deleteShare(id: String): JsonElement =
        read { smbShareDelete(id) }
    suspend fun rawFiles(request: JsonObject): JsonObject =
        read { rawFilesList(request.toString()) }
    suspend fun localFolders(): JsonArray =
        read { localFolderList() }
    suspend fun saveSubscription(request: JsonObject): Subscription =
        read { subscriptionUpsert(request.toString()) }
    suspend fun deleteSubscription(id: String): JsonElement =
        read { subscriptionDelete(id) }
    suspend fun reminders(): List<EpisodeReminder> =
        read { reminderList(null) }
    suspend fun saveReminder(request: JsonObject): EpisodeReminder =
        read { reminderUpsert(request.toString()) }
    suspend fun dismissReminder(id: String): JsonElement =
        read { reminderDismiss(id) }
    suspend fun deleteDownload(id: String): JsonElement =
        read { downloadDelete(id, false) }
    suspend fun cacheStats(): JsonObject =
        read { cacheGetStats() }
    suspend fun clearCache(category: String, playing: Boolean): JsonElement =
        read { cacheClearCategory(category, playing) }
    suspend fun about(): JsonObject =
        read { aboutInfo() }
    suspend fun exportBackup(): JsonElement =
        read { configBackupExport() }
    suspend fun importBackup(text: String): JsonElement =
        read { configBackupImport(text) }
    suspend fun saveService(request: JsonObject): ServiceConfig =
        read { serviceConfigUpsert(request.toString()) }
    suspend fun testService(id: String): JsonElement =
        read { serviceConfigTest(id, null) }
    suspend fun feedback(): JsonArray = read { feedbackList() }
    suspend fun saveFeedback(title: String, text: String): JsonElement =
        read { feedbackCreate("other", title, text, null, false) }
    suspend fun danmuSearch(id: String, generation: ULong, request: JsonObject, locale: String): JsonElement =
        read { rexscriptSearchDanmu(id, generation, request.toString(), locale) }
    suspend fun danmuDetail(id: String, generation: ULong, ref: String, locale: String): JsonElement =
        read { rexscriptGetDanmuDetail(id, generation, ref, "{}", locale) }
    suspend fun danmuComments(id: String, generation: ULong, ref: String?, locale: String): DanmuComments? =
        read { rexscriptGetDanmuComments(id, generation, ref, "{}", locale) }
    suspend fun onlineSubtitles(id: String, generation: ULong, request: JsonObject, locale: String): JsonElement =
        read { rexscriptListSubtitles(id, generation, request.toString(), locale) }
    suspend fun saveSegment(request: JsonObject): JsonElement =
        read { skipUpsertManual(request.toString()) }
    suspend fun deleteSegment(context: JsonObject, id: String): JsonElement =
        read { skipDeleteManual(context.toString(), id) }

    suspend fun resolveOnlineSubtitle(id: String, generation: ULong): String =
        invoke { rexscriptResolveSubtitleFile(id, generation, "{}").filePath }

    suspend fun resolveSmb(uri: String): SmbResolvedUrl = invoke { smbResolveUrl(uri) }
    suspend fun resolveSmbSubtitle(videoUri: String, subtitleUri: String): SmbResolvedUrl =
        invoke { smbResolveSubtitleUrl(videoUri, subtitleUri) }

    suspend fun fetchRexImgFile(uri: String): RexImgFileResult = invoke {
        val result = fetchRexImgFile(uri)
        val image = authorizedImageFile(result.filePath, app.cacheDir, app.filesDir)
        if (image == null || !result.contentType.startsWith("image/")) {
            throw RexAppError("image.invalidPath", "Rex Core returned an invalid image cache entry")
        }
        result.copy(filePath = image.path)
    }

    suspend fun shutdown() = withContext(NonCancellable + Dispatchers.Default) {
        lifecycle.withLock {
            if (closed) return@withLock
            closed = true
            val core = handle
            handle = null
            if (core != null) {
                try {
                    core.shutdown()
                } finally {
                    core.close()
                }
            }
        }
    }

    private companion object {
        val json = Json { ignoreUnknownKeys = true }
    }
}

internal fun authorizedImageFile(path: String, cacheDir: File, filesDir: File): File? = runCatching {
    val image = File(path).canonicalFile
    image.takeIf {
        listOf(File(cacheDir, "image-cache"), File(filesDir, "avatars")).any { directory ->
            val root = directory.canonicalFile
            root == directory.parentFile?.canonicalFile?.resolve(directory.name) && image != root && image.toPath().startsWith(root.toPath())
        }
    }
}.getOrNull()
