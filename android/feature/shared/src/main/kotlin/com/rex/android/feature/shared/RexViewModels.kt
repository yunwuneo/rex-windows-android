package com.rex.android.feature.shared

import java.util.UUID
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.rex.android.core.model.*
import com.rex.android.core.nativebridge.RexAppError
import com.rex.android.core.nativebridge.RexCoreEvent
import com.rex.android.core.nativebridge.RexCoreRepository
import com.rex.android.core.player.AndroidPlaybackCoordinator
import com.rex.android.core.player.PlaybackMediaRequest
import com.rex.android.core.player.PlaybackSyncTarget
import com.rex.android.core.player.PlayerEngineKind
import com.rex.android.core.player.*
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.*

data class UiState<T>(val data: T? = null, val loading: Boolean = false, val error: RexAppError? = null)

abstract class RexLoadViewModel<T> : ViewModel() {
    private val updates = MutableStateFlow(UiState<T>())
    val state = updates.asStateFlow()
    private var pending: Job? = null
    private var revision = 0L
    private val writes = Mutex()

    protected fun load(block: suspend () -> T) {
        pending?.cancel()
        val request = ++revision
        updates.value = updates.value.copy(loading = true, error = null)
        pending = viewModelScope.launch {
            val result = try {
                UiState(data = block())
            } catch (error: CancellationException) {
                throw error
            } catch (error: RexAppError) {
                updates.value.copy(loading = false, error = error)
            } catch (_: Exception) {
                updates.value.copy(loading = false, error = RexAppError("core.unavailable", "The request could not be completed"))
            }
            ensureActive()
            if (request == revision) updates.value = result
        }
    }

    fun cancel() {
        revision++
        pending?.cancel()
        updates.value = updates.value.copy(loading = false)
    }

    protected fun write(block: suspend () -> Unit, refresh: () -> Unit) = viewModelScope.launch {
        writes.withLock {
            try {
                block()
                refresh()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                updates.value = updates.value.copy(error = error.asRexError(), loading = false)
            }
        }
    }
}

data class AppSessionState(val environments: List<ViewingEnvironment>, val active: ViewingEnvironment?)
class AppSessionViewModel(private val core: RexCoreRepository) : RexLoadViewModel<AppSessionState>() {
    init {
        refresh()
        viewModelScope.launch {
            core.events.collect { event ->
                if (event.name.startsWith("environment:") && !event.payloadJson.contains("\"route\"")) refresh()
            }
        }
    }
    fun refresh() = load {
        val environments = core.environments()
        AppSessionState(environments, core.activeEnvironment() ?: environments.firstOrNull())
    }
    fun select(id: String) = write({ core.selectEnvironment(id) }, ::refresh)
    fun create(name: String, avatar: String) = write({
        val environment = core.createEnvironment(buildJsonObject { put("name", name); put("avatarId", avatar) })
        core.selectEnvironment(environment.id)
    }, ::refresh)
    fun edit(environment: ViewingEnvironment, name: String, avatar: String) = write({
        core.updateEnvironment(buildJsonObject {
            put("id", environment.id); put("expectedRev", environment.rev)
            put("name", name); put("avatarId", avatar)
        })
    }, ::refresh)
    fun reorder(ids: List<String>) = write({ core.orderEnvironments(ids) }, ::refresh)
    fun rememberRoute(id: String, route: String, watching: String) = write({
        val previous = core.environment(id).lastRouteJson
        val fields = runCatching { rexUiJson.parseToJsonElement(previous).asObject() }.getOrNull().orEmpty()
        core.rememberRoute(id, buildJsonObject {
            fields.forEach { (key, value) -> put(key, value) }
            put("mobile", route)
            put("mobileWatching", watching)
        })
    }, {})
    fun activateBoard(environment: ViewingEnvironment, boardId: String) = write({
        core.updateEnvironment(buildJsonObject {
            put("id", environment.id); put("expectedRev", environment.rev); put("activeBoardId", boardId)
        })
    }, ::refresh)
}

data class HomeState(val environmentId: String, val boards: List<HomeBoard>)
class HomeViewModel(private val core: RexCoreRepository) : RexLoadViewModel<HomeState>() {
    fun loadEnvironment(id: String) = load { HomeState(id, core.boards(id)) }
}

data class DiscoverState(val modules: List<RexModule>, val page: JsonElement? = null)
class DiscoverViewModel(private val core: RexCoreRepository) : RexLoadViewModel<DiscoverState>() {
    fun refresh() = load { DiscoverState(core.modules()) }
    fun invoke(request: JsonObject) = load { DiscoverState(core.modules(), core.moduleList(request)) }
}

data class SearchState(val query: String, val catalogs: Map<String, MediaList>, val modules: JsonElement? = null)
class SearchViewModel(private val core: RexCoreRepository) : RexLoadViewModel<SearchState>() {
    fun search(query: String, catalogIds: List<String>, module: JsonObject? = null) = load {
        val term = query.trim()
        if (term.isEmpty()) return@load SearchState(term, emptyMap())
        val params = buildJsonObject { put("searchTerm", term); put("limit", 50); put("recursive", true) }
        val catalogs = catalogIds.associateWith { core.items(it, params) }
        SearchState(term, catalogs, module?.let { core.moduleSearch(it) })
    }
}

data class MediaDetailState(val item: MediaItem, val playback: PlaybackInfo? = null)
class MediaDetailViewModel(private val core: RexCoreRepository) : RexLoadViewModel<MediaDetailState>() {
    fun detail(catalogId: String, itemId: String) = load { MediaDetailState(core.item(catalogId, itemId)) }
    fun prepare(catalogId: String, itemId: String, mediaSourceId: String? = null) = load {
        MediaDetailState(core.item(catalogId, itemId), core.playbackInfo(catalogId, itemId, mediaSourceId))
    }
}

data class LibrariesState(val catalogs: List<CatalogView>, val shares: List<SmbShare>, val views: List<MediaItem> = emptyList())
internal fun RexCoreEvent.isCatalogChange(): Boolean = when (name) {
    "drivemby://auth-state" -> true
    "library://sources-changed" -> runCatching {
        rexUiJson.parseToJsonElement(payloadJson).asObject().string("kind") == "catalog"
    }.getOrDefault(false)
    else -> false
}

class LibrariesViewModel(private val core: RexCoreRepository) : RexLoadViewModel<LibrariesState>() {
    init {
        viewModelScope.launch {
            core.events.collect { if (it.isCatalogChange()) refresh() }
        }
    }

    fun refresh(catalogId: String? = null) = load {
        LibrariesState(core.catalogList(), core.smbShares(), catalogId?.let { core.views(it) }.orEmpty())
    }
    suspend fun login(request: JsonObject) = core.login(request).also { refresh() }
    suspend fun probe(request: JsonObject) = core.probe(request)
    suspend fun edit(request: JsonObject) = core.editCatalog(request).also { refresh() }
    suspend fun saveShare(request: JsonObject) = core.saveShare(request).also { refresh() }
    fun logout(id: String) = write({ core.logout(id) }, { refresh() })
    fun removeShare(id: String) = write({ core.deleteShare(id) }, { refresh() })
}

data class WatchingState(
    val resume: List<MediaItem>, val subscriptions: List<Subscription>, val downloads: List<Download>,
)
class WatchingViewModel(private val core: RexCoreRepository) : RexLoadViewModel<WatchingState>() {
    fun refresh(environmentId: String, catalogId: String? = null) = load {
        WatchingState(catalogId?.let { core.resume(it).items }.orEmpty(),
            core.subscriptions(environmentId), core.downloads(environmentId))
    }
}

data class SettingsState(val settings: List<SettingRecord>, val services: List<ServiceConfig>)
class SettingsViewModel(private val core: RexCoreRepository) : RexLoadViewModel<SettingsState>() {
    fun refresh() = load { SettingsState(core.settings(), core.services()) }
    fun set(key: String, value: JsonElement) = write({ core.setSetting(key, value) }, ::refresh)
    suspend fun cacheStats() = core.cacheStats()
    suspend fun clearCache(category: String, playing: Boolean) = core.clearCache(category, playing)
    suspend fun about() = core.about()
    suspend fun export() = core.exportBackup().toString()
    fun import(text: String) = write({ core.importBackup(text) }, ::refresh)
    fun service(request: JsonObject) = write({ core.saveService(request) }, ::refresh)
    suspend fun saveService(request: JsonObject): ServiceConfig = core.saveService(request).also { refresh() }
    suspend fun testService(id: String) = core.testService(id)
}

/** Picks the active external proxy first, then the platform-scoped ID, then any saved proxy. */
fun selectReverseProxyConfig(services: List<ServiceConfig>, preferredServiceId: String): ServiceConfig? =
    services.firstOrNull { it.serviceKind == "reverse_proxy" && it.config.asObject().flag("applyToExternal") }
        ?: services.firstOrNull { it.serviceId == preferredServiceId }
        ?: services.firstOrNull { it.serviceKind == "reverse_proxy" }

/** Builds a `serviceConfigUpsert` payload while preserving unmanaged config keys and omitting blank fields. */
fun buildServiceSaveRequest(
    serviceId: String,
    serviceKind: String,
    existing: ServiceConfig?,
    addressKey: String?,
    address: String,
    userKey: String?,
    username: String,
    secret: String,
    enabled: Boolean,
    applyToExternal: Boolean = false,
): JsonObject = buildJsonObject {
    val priorConfig = existing?.config.asObject()
    put("serviceId", serviceId)
    put("serviceKind", serviceKind)
    existing?.let { put("expectedRev", it.rev) }
    put("config", buildJsonObject {
        priorConfig.forEach { (key, value) ->
            if (key != addressKey && key != userKey) put(key, value)
        }
        addressKey?.let { key ->
            address.trim().takeIf { it.isNotEmpty() }?.let { put(key, it) }
        }
        userKey?.let { key ->
            username.trim().takeIf { it.isNotEmpty() }?.let { put(key, it) }
        }
        put(if (serviceKind == "pro_license") "active" else "enabled", enabled)
        if (serviceKind == "reverse_proxy") put("applyToExternal", applyToExternal)
    })
    put("secretAction", if (secret.isBlank()) "keep" else "set")
    if (secret.isNotBlank()) put("secretValue", secret)
}

data class PlaybackPresentation(
    val title: String = "",
    val item: MediaItem? = null,
    val episodes: List<MediaItem> = emptyList(),
    val sourceId: String? = null,
    val request: PlaybackMediaRequest? = null,
    val script: ScriptPlaybackSelection? = null,
)

data class ScriptPlaybackSelection(
    val item: ScriptMedia,
    val options: List<JsonObject>,
    val candidate: String,
    val episodes: List<ScriptMedia>,
    val locale: String,
)

class PlayerViewModel(val coordinator: AndroidPlaybackCoordinator, private val core: RexCoreRepository) : ViewModel() {
    val snapshot = coordinator.snapshot
    val tick = coordinator.tick
    private val errors = MutableStateFlow<RexAppError?>(null)
    val error = errors.asStateFlow()
    private val presentationState = MutableStateFlow(PlaybackPresentation())
    val presentation = presentationState.asStateFlow()
    private val settingsState = MutableStateFlow<Map<String, JsonElement>>(emptyMap())
    val settings = settingsState.asStateFlow()
    private val commentsState = MutableStateFlow<List<DanmuComment>>(emptyList())
    val comments = commentsState.asStateFlow()
    private var moduleScope = nextModuleScope()

    fun open(request: PlaybackMediaRequest, engine: PlayerEngineKind = PlayerEngineKind.AUTO, title: String = "") =
        play {
            resetPresentation(PlaybackPresentation(title = title, request = request))
            openWithSettings(request, engine)
        }

    fun openScript(selection: ScriptPlaybackSelection, replaceSource: Boolean = false) = play {
        playScript(selection, replaceSource)
    }

    private suspend fun playScript(selection: ScriptPlaybackSelection, replaceSource: Boolean) {
        val item = selection.item
        val request = PlaybackMediaRequest("", "script:${item.installId}:${item.id}", pluginCandidateId = selection.candidate,
            skipQuery = buildJsonObject {
                put("context", buildJsonObject {
                    put("mediaKey", mediaKey(item.installId, item.id)); put("itemType", item.type)
                    item.value.string("season")?.toIntOrNull()?.let { put("seasonNumber", it) }
                    item.value.string("episode")?.toIntOrNull()?.let { put("episodeNumber", it) }
                })
            })
        val presentation = PlaybackPresentation(item.title, request = request, script = selection)
        if (replaceSource) {
            coordinator.replaceSource(request)
            presentationState.value = presentation
        } else {
            resetPresentation(presentation)
            openWithSettings(request, PlayerEngineKind.AUTO)
        }
    }

    fun openScriptEpisode(item: ScriptMedia) = play {
        val previous = presentationState.value.script ?: return@play
        val options = core.scriptStreams(item, previous.locale)
        val candidate = options.firstNotNullOfOrNull { it.string("candidateId") }
            ?: throw RexAppError("module.noStream", "No playback sources are available for this episode")
        playScript(previous.copy(item = item, options = options, candidate = candidate), false)
    }

    fun openCatalog(item: MediaItem, mediaSourceId: String? = null, replaceSource: Boolean = false,
                    startOver: Boolean = false, episodes: List<MediaItem> = emptyList()) = play {
        if (!replaceSource) resetPresentation(PlaybackPresentation(item.name, item, episodes, mediaSourceId))
        val target = try {
            core.resolveCatalogPlayback(item.catalogId, item.id, mediaSourceId)
        } catch (error: RexAppError) {
            if (error.code.contains("link_expired") || error.code.contains("linkExpired")) {
                core.resolveCatalogPlayback(item.catalogId, item.id, mediaSourceId)
            } else throw error
        }
        val request = PlaybackMediaRequest(
            uri = target.uri, mediaId = item.id, headers = target.headers,
            subtitleUris = target.subtitles, allowHttp = target.allowHttp, allowPrivateSource = target.allowPrivateSource, subtitleFailures = target.subtitleFailures,
            startPositionMs = if (startOver) 0 else item.userData?.playbackPositionTicks?.raw?.div(10_000) ?: 0,
            sync = PlaybackSyncTarget(item.catalogId, item.id, target.mediaSourceId,
                target.playSessionId ?: UUID.randomUUID().toString()),
            skipQuery = buildJsonObject {
                put("context", buildJsonObject {
                    put("mediaKey", "${item.catalogId}:${item.id}")
                    put("catalogId", item.catalogId)
                    put("itemId", item.id)
                    put("itemType", item.itemType)
                    item.seriesId?.let { put("seriesId", it) }
                    item.parentIndexNumber?.let { put("seasonNumber", it) }
                    item.indexNumber?.let { put("episodeNumber", it) }
                    item.providerIds.entries.firstOrNull { it.key.equals("Tmdb", true) }?.let { put("tmdbId", it.value) }
                    item.providerIds.entries.firstOrNull { it.key.equals("Imdb", true) }?.let { put("imdbId", it.value) }
                })
                put("chapters", buildJsonArray {
                    item.chapters.forEachIndexed { index, chapter ->
                        addJsonObject {
                            put("id", index.toString())
                            put("title", chapter.markerType ?: chapter.name.orEmpty())
                            put("start", chapter.startPositionTicks.raw / 10_000_000.0)
                        }
                    }
                })
            },
        )
        if (replaceSource) coordinator.replaceSource(request)
        else openWithSettings(request, PlayerEngineKind.AUTO)
        presentationState.value = presentationState.value.copy(sourceId = target.mediaSourceId, request = request)
    }

    private var opening: Job? = null

    private fun play(block: suspend () -> Unit): Job {
        opening?.cancel()
        return viewModelScope.launch {
            errors.value = null
            try {
                block()
            } catch (error: RexAppError) {
                errors.value = error
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                errors.value = error.asRexError()
            }
        }.also { opening = it }
    }

    private suspend fun openWithSettings(request: PlaybackMediaRequest, engine: PlayerEngineKind) {
        val values = try {
            core.settings().associate { it.key to it.value }
        } catch (_: RexAppError) {
            emptyMap()
        }
        settingsState.value = values
        val configured = when ((values["player.androidEngine"] as? JsonPrimitive)?.content) {
            "libmpv" -> PlayerEngineKind.LIBMPV
            "media3" -> PlayerEngineKind.MEDIA3
            else -> PlayerEngineKind.AUTO
        }
        val afr = when ((values["player.autoFrameRate"] as? JsonPrimitive)?.content) {
            "off" -> com.rex.android.core.player.AutoFrameRate.OFF
            "always" -> com.rex.android.core.player.AutoFrameRate.ALWAYS
            else -> request.afr
        }
        val passthrough = (values["audio.passthrough"] as? JsonPrimitive)?.booleanOrNull ?: request.passthrough
        fun number(key: String, default: Float) = (values[key] as? JsonPrimitive)?.floatOrNull ?: default
        fun text(key: String) = (values[key] as? JsonPrimitive)?.contentOrNull
        val videoFit = when (text("video.aspectMode")) {
            "fill" -> VideoFit.ZOOM
            "stretch" -> VideoFit.STRETCH
            "original" -> VideoFit.ORIGINAL
            else -> request.videoFit
        }
        val style = request.subtitleStyle.copy(
            size = number("subtitle.fontSize", request.subtitleStyle.size.toFloat()).toInt(),
            color = text("subtitle.color") ?: request.subtitleStyle.color,
            outline = number("subtitle.strokeWidth", request.subtitleStyle.outline.toFloat()).toInt(),
            position = number("subtitle.positionY", request.subtitleStyle.position.toFloat()).toInt(),
            overrideAss = (values["subtitle.useEmbeddedStyle"] as? JsonPrimitive)?.booleanOrNull == false,
            backgroundOpacity = number("subtitle.bgOpacity", request.subtitleStyle.backgroundOpacity),
            bitmapScale = number("subtitle.imageScale", request.subtitleStyle.bitmapScale),
        )
        val shader = ShaderPreset.entries.firstOrNull { it.name.equals(text("video.enhancement"), true) } ?: request.shader
        coordinator.open(request.copy(afr = afr, passthrough = passthrough, subtitleStyle = style,
            hwdec = text("player.hwdec") ?: request.hwdec, audioEngine = text("audio.engine") ?: request.audioEngine,
            startPositionMs = if ((values["player.alwaysPlayFromStart"] as? JsonPrimitive)?.booleanOrNull == true) 0
            else request.startPositionMs,
            rate = number("controls.defaultRate", request.rate), videoFit = videoFit, shader = shader,
            audio = text("audio.preferredLang")?.takeIf { it.isNotBlank() }?.let { TrackPreference(language = it) } ?: request.audio,
            subtitle = text("subtitle.preferredLang")?.takeIf { it.isNotBlank() && it != "auto" }?.let { TrackPreference(language = it) } ?: request.subtitle,
            secondarySubtitle = text("subtitle.secondaryLang")?.takeIf { it.isNotBlank() }?.let { TrackPreference(language = it) }
                ?: request.secondarySubtitle), if (engine == PlayerEngineKind.AUTO) configured else engine)
    }

    fun switchEngine(kind: PlayerEngineKind) = viewModelScope.launch { coordinator.switchEngine(kind) }
    fun replaceSource(request: PlaybackMediaRequest) = viewModelScope.launch { coordinator.replaceSource(request) }
    fun stop() = viewModelScope.launch {
        opening?.cancel()
        coordinator.stop()
        resetPresentation(PlaybackPresentation())
    }

    fun toggle() = if (snapshot.value.paused) coordinator.play() else coordinator.pause()
    fun seek(offsetMs: Long) = seekTo(tick.value.positionMs + offsetMs)
    fun seekTo(positionMs: Long) = coordinator.seek(positionMs.coerceIn(0L, tick.value.durationMs.coerceAtLeast(0)))
    fun speed(rate: Float) = coordinator.setRate(rate)
    fun fit(fit: VideoFit) = coordinator.setVideoFit(fit)
    fun selectTracks(audio: String?, primary: String?, secondary: String?) = coordinator.selectTracks(audio, primary, secondary)
    fun delays(audio: Double, subtitle: Double) = coordinator.setDelays(audio, subtitle)
    fun subtitleStyle(style: SubtitleStyle) = coordinator.setSubtitleStyle(style)
    fun tuning(value: VideoTuning) = coordinator.setTuning(value)
    fun shader(value: ShaderPreset) = coordinator.setShader(value)
    fun addSubtitle(uri: String, fileName: String?) = viewModelScope.launch { coordinator.addExternalSubtitle(uri, fileName) }
    fun retry() {
        val current = presentationState.value
        if (current.script != null) {
            val old = current.script
            play {
                val name = old.options.firstOrNull { it.string("candidateId") == old.candidate }?.string("name")
                val options = core.scriptStreams(old.item, old.locale)
                val candidate = options.firstOrNull { it.string("name") == name }?.string("candidateId")
                    ?: options.firstNotNullOfOrNull { it.string("candidateId") }
                    ?: throw RexAppError("module.noStream", "No playback sources are available")
                playScript(old.copy(options = options, candidate = candidate), false)
            }
        } else if (current.item != null) openCatalog(current.item, current.sourceId, episodes = current.episodes)
        else current.request?.let { open(it, title = current.title) }
    }

    fun setComments(comments: List<DanmuComment>) { commentsState.value = comments }
    suspend fun setDefaults(values: Map<String, JsonElement>) {
        val updated = core.setSettings(values)
        settingsState.value = settingsState.value + updated.associate { it.key to it.value }
    }
    suspend fun modules() = core.modules().filterNot { it.isDisabled }
    suspend fun sources(item: MediaItem) = core.playbackInfo(item.catalogId, item.id).mediaSources
    suspend fun searchDanmu(id: String, query: String, locale: String) =
        core.danmuSearch(id, moduleScope, contextParams(query), locale).objects()
    suspend fun danmuEpisodes(id: String, ref: String, locale: String) =
        core.danmuDetail(id, moduleScope, ref, locale).asObject()["episodes"].objects()
    suspend fun loadDanmu(id: String, ref: String?, locale: String) {
        val scope = moduleScope
        val result = core.danmuComments(id, scope, ref, locale)
        if (scope == moduleScope) commentsState.value = result?.comments.orEmpty()
    }
    suspend fun searchSubtitles(id: String, query: String, locale: String) =
        core.onlineSubtitles(id, moduleScope, contextParams(query), locale).objects()
    suspend fun useSubtitle(id: String) {
        val scope = moduleScope
        val file = core.resolveOnlineSubtitle(id, scope)
        if (scope == moduleScope) coordinator.addExternalSubtitle(android.net.Uri.fromFile(java.io.File(file)).toString())
    }
    suspend fun saveSegment(kind: String, start: Long, end: Long, id: String? = null) {
        val current = presentationState.value
        val context = current.request?.skipQuery?.get("context") ?: return
        core.saveSegment(buildJsonObject {
            put("context", context); put("kind", kind); put("anchor", "absolute"); put("scope", "episode")
            put("startSec", start / 1000.0); put("endSec", end / 1000.0); put("duration", tick.value.durationMs / 1000.0)
            id?.let { put("id", it) }
        })
        coordinator.refreshSkipSegments()
    }
    suspend fun removeSegment(id: String) {
        val context = presentationState.value.request?.skipQuery?.get("context") as? JsonObject ?: return
        core.deleteSegment(context, id)
        coordinator.refreshSkipSegments()
    }
    private fun contextParams(query: String) = buildJsonObject {
        val current = presentationState.value
        put("keyword", query); put("title", current.title)
        current.item?.let { item ->
            item.seriesName?.let { put("seriesName", it) }
            item.parentIndexNumber?.let { put("season", it.toString()) }
            item.indexNumber?.let { put("episode", it.toString()) }
        }
    }
    private fun resetPresentation(presentation: PlaybackPresentation) {
        val previous = moduleScope
        moduleScope = nextModuleScope()
        presentationState.value = presentation
        commentsState.value = emptyList()
        viewModelScope.launch { runCatching { core.releasePluginGeneration(previous) } }
    }
    private companion object {
        val moduleScopes = AtomicLong(1)
        fun nextModuleScope() = moduleScopes.getAndIncrement().toULong()
        fun mediaKey(installId: String, itemId: String): String {
            val bytes = java.security.MessageDigest.getInstance("SHA-256").digest("$installId\u0000$itemId".encodeToByteArray())
            return "script:" + bytes.joinToString("") { "%02x".format(it.toInt() and 0xff) }
        }
    }
}
