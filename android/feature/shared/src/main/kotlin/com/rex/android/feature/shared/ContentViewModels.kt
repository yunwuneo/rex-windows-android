package com.rex.android.feature.shared

import androidx.lifecycle.viewModelScope
import com.rex.android.core.model.*
import com.rex.android.core.nativebridge.RexCoreRepository
import com.rex.android.core.network.AndroidSmbDirectoryBrowser
import com.rex.android.core.network.SmbDirectoryEntry
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

data class ModuleCatalogState(val modules: List<RexModule>, val tmdbReady: Boolean, val params: List<JsonObject> = emptyList())

class ModuleCatalogViewModel(private val core: RexCoreRepository) : RexLoadViewModel<ModuleCatalogState>() {
    fun refresh(selected: String? = null) = load {
        val modules = core.modules()
        val tmdb = attempt { core.tmdbConfig() }.data?.flag("apiKeyIsSet") == true
        val params = selected?.let { core.moduleParams(it).objects() }.orEmpty()
        ModuleCatalogState(modules, tmdb, params)
    }
    fun import(url: String, index: Boolean) = write({
        if (index) core.importModuleSource(url) else core.importModuleUrl(url)
    }, { refresh() })
    fun importFile(name: String, content: String) = write({
        core.importModuleFile(buildJsonObject { put("fileName", name); put("content", content) })
    }, { refresh() })
    fun enable(module: RexModule, value: Boolean) = mutate(module.installId) {
        core.enableModule(buildJsonObject {
            put("installId", module.installId); put("expectedRev", module.rev); put("enabled", value)
        })
    }
    fun params(id: String, changes: Map<String, String>) = mutate(id) {
        core.setModuleParams(buildJsonObject {
            put("installId", id)
            put("items", buildJsonArray {
                changes.forEach { (name, value) -> addJsonObject {
                    put("name", name); put("action", if (value.isEmpty()) "clear" else "set")
                    if (value.isNotEmpty()) put("value", value)
                } }
            })
        })
    }
    fun update(id: String) = mutate(id) { core.updateModule(id) }
    fun rollback(id: String) = mutate(id) { core.rollbackModule(id) }
    fun uninstall(id: String) = mutate(null) { core.removeModule(id) }
    fun reorder(ids: List<String>) = mutate(null) { core.orderModules(ids) }
    private fun mutate(id: String?, action: suspend () -> Unit) = write(action) { refresh(id) }
}

data class CatalogDetail(
    val item: MediaItem,
    val seasons: List<MediaItem> = emptyList(),
    val episodes: List<MediaItem> = emptyList(),
    val season: String? = null,
    val sources: List<MediaSource> = emptyList(),
    val related: List<MediaItem> = emptyList(),
    val sourceError: UiState<PlaybackInfo> = UiState(),
)

enum class UserMediaFlag { WATCHLIST, FAVORITE, PLAYED }

class CatalogDetailViewModel(private val core: RexCoreRepository) : RexLoadViewModel<CatalogDetail>() {
    fun detail(catalog: String, id: String, season: String? = null) = load {
        val item = core.item(catalog, id)
        coroutineScope {
            val seasons = async {
                if (item.itemType.equals("Series", true)) attempt { core.seasons(catalog, item.id).items }.data.orEmpty()
                else emptyList()
            }
            val sources = async {
                if (item.isFolder) UiState() else attempt { core.playbackInfo(catalog, id) }
            }
            val related = async { attempt { core.similar(catalog, id).items }.data.orEmpty() }
            val seasonItems = seasons.await()
            val selected = season ?: seasonItems.firstOrNull()?.id
            val episodes = if (item.itemType.equals("Series", true)) {
                attempt {
                    core.episodes(catalog, id, buildJsonObject {
                        selected?.let { put("seasonId", it) }
                    }).items
                }.data.orEmpty()
            } else emptyList()
            val sourceResult = sources.await()
            CatalogDetail(item, seasonItems, episodes, selected,
                sourceResult.data?.mediaSources?.ifEmpty { item.mediaSources } ?: item.mediaSources,
                related.await(), sourceResult)
        }
    }
    suspend fun toggle(item: MediaItem, flag: UserMediaFlag, value: Boolean) = when (flag) {
        UserMediaFlag.WATCHLIST -> core.watchlisted(item, value)
        UserMediaFlag.FAVORITE -> core.favorite(item, value)
        UserMediaFlag.PLAYED -> core.played(item, value)
    }
    fun subscribe(environment: String, card: FeedCard, onSaved: () -> Unit = {}) = write({
        core.saveSubscription(buildJsonObject {
            put("environmentId", environment)
            put("sourceKind", if (card.item != null) "drivemby" else "rexscript")
            card.item?.let { put("catalogId", it.catalogId) }
            card.script?.let { put("installId", it.installId) }
            put("externalId", card.id); put("mediaType", "tv"); put("title", card.title)
            card.poster?.let { put("posterUrl", it) }
            put("notifyEnabled", true)
        })
    }, onSaved)
    fun unsubscribe(id: String, onRemoved: () -> Unit) = write({ core.deleteSubscription(id) }, onRemoved)

    fun remind(item: MediaItem, kind: String, onSaved: () -> Unit = {}) = write({
        core.saveReminder(buildJsonObject {
            put("catalogId", item.catalogId); put("itemId", item.id); put("seriesTitle", item.seriesName ?: item.name)
            put("triggerKind", kind); put("remindOffsetMin", 15)
        })
    }, onSaved)

    fun dismissReminders(ids: List<String>, refresh: () -> Unit) = write({
        try {
            ids.forEach { core.dismissReminder(it) }
        } finally {
            refresh()
        }
    }, {})
}

class ScriptDetailViewModel(private val core: RexCoreRepository) : RexLoadViewModel<ScriptMedia>() {
    fun detail(item: ScriptMedia, locale: String) = load {
        val args = buildJsonObject {
            val link = item.value.string("link")
            if (link != null) { put("abi", "link"); put("link", link) }
            else {
                put("abi", "parameters")
                put("params", buildJsonObject { put("id", item.id); put("type", item.type) })
            }
        }
        val result = attempt {
            core.moduleDetail(buildJsonObject { put("installId", item.installId); put("args", args); put("locale", locale) })
        }
        result.data?.let { ScriptMedia(item.installId, it.asObject()) } ?: item
    }
    suspend fun streams(item: ScriptMedia, locale: String) = core.scriptStreams(item, locale)
}

internal suspend fun RexCoreRepository.scriptStreams(item: ScriptMedia, locale: String) =
    moduleStream(buildJsonObject {
        put("installId", item.installId); put("locale", locale)
        put("params", buildJsonObject {
            put("id", item.id); put("title", item.title); put("type", item.type)
            item.value.string("link")?.let { put("url", it); put("link", it) }
            item.value.string("videoUrl")?.let { put("videoUrl", it); if (item.value.string("link") == null) put("url", it) }
            item.value.string("season")?.let { put("season", it) }
            item.value.string("episode")?.let { put("episode", it) }
        })
    }).objects()

data class PersonDetail(val person: JsonObject, val credits: List<MediaItem>)
class PersonViewModel(private val core: RexCoreRepository) : RexLoadViewModel<PersonDetail>() {
    fun detail(catalog: String, id: String) = load {
        coroutineScope {
            val credits = async { attempt { core.personItems(catalog, id).items }.data.orEmpty() }
            PersonDetail(core.person(catalog, id), credits.await())
        }
    }
}

enum class WatchingPage { RESUME, CALENDAR, WATCHLIST, FAVORITES, SUBSCRIPTIONS, DOWNLOADS }
data class WatchFeed(
    val cards: List<FeedCard> = emptyList(),
    val subscriptions: List<Subscription> = emptyList(),
    val downloads: List<Download> = emptyList(),
    val reminders: List<EpisodeReminder> = emptyList(),
    val errors: List<RexAppErrorWithSource> = emptyList(),
    val fromCache: Boolean = false,
    val environment: String? = null,
    val page: WatchingPage? = null,
)
data class RexAppErrorWithSource(val source: String, val message: String)

class WatchFeedViewModel(private val core: RexCoreRepository) : RexLoadViewModel<WatchFeed>() {
    private var selection: Pair<String, WatchingPage>? = null

    init {
        viewModelScope.launch {
            core.events.collect { event ->
                if (event.isCatalogChange()) selection?.let { (environment, page) ->
                    if (page != WatchingPage.SUBSCRIPTIONS && page != WatchingPage.DOWNLOADS) refresh(environment, page)
                }
            }
        }
    }

    fun refresh(environment: String, page: WatchingPage) {
        selection = environment to page
        loadFeed(environment, page)
    }

    private fun loadFeed(environment: String, page: WatchingPage) = load {
        val feed = when (page) {
            WatchingPage.SUBSCRIPTIONS -> WatchFeed(subscriptions = core.subscriptions(environment))
            WatchingPage.DOWNLOADS -> WatchFeed(downloads = core.downloads(environment))
            else -> coroutineScope {
                val catalogs = core.catalogList().filter { it.isConnected }
                val results = catalogs.map { catalog -> async {
                    catalog.name to attempt {
                        when (page) {
                            WatchingPage.RESUME -> core.resume(catalog.id)
                            WatchingPage.CALENDAR -> core.upcoming(catalog.id)
                            WatchingPage.WATCHLIST -> core.watchlist(catalog.id, catalogQuery(null))
                            WatchingPage.FAVORITES -> core.items(catalog.id, buildJsonObject {
                                put("recursive", true); put("isFavorite", true); put("limit", 100)
                            })
                        }
                    }
                } }.awaitAll()
                WatchFeed(
                    cards = results.flatMap { it.second.data?.items.orEmpty().map { media -> media.toCard() } },
                    reminders = if (page == WatchingPage.CALENDAR) attempt { core.reminders() }.data.orEmpty() else emptyList(),
                    errors = results.mapNotNull { (source, result) -> result.error?.let { RexAppErrorWithSource(source, it.message) } },
                    fromCache = results.any { it.second.data?.fromCache == true },
                )
            }
        }
        feed.copy(environment = environment, page = page)
    }
    fun removeSubscription(environment: String, id: String) =
        write({ core.deleteSubscription(id) }, { refresh(environment, WatchingPage.SUBSCRIPTIONS) })
    fun removeDownload(environment: String, id: String) =
        write({ core.deleteDownload(id) }, { refresh(environment, WatchingPage.DOWNLOADS) })
    fun dismissReminder(environment: String, id: String) =
        write({ core.dismissReminder(id) }, { refresh(environment, WatchingPage.CALENDAR) })
}

class LibraryContentViewModel(private val core: RexCoreRepository) : RexLoadViewModel<MediaList>() {
    fun items(catalog: String, parent: String?, sort: String, type: String?, term: String?, descending: Boolean = false,
              offset: Int = 0) = load {
        if (parent == null && term.isNullOrBlank() && type == null) MediaList(core.views(catalog))
        else core.items(catalog, buildJsonObject {
            parent?.let { put("parentId", it) }
            term?.takeIf { it.isNotBlank() }?.let { put("searchTerm", it) }
            type?.let { put("includeItemTypes", JsonArray(listOf(JsonPrimitive(it)))) }
            put("startIndex", offset); put("limit", 100)
            put("sortBy", JsonArray(listOf(JsonPrimitive(sort))))
            put("sortOrder", if (descending) "Descending" else "Ascending")
        })
    }
}

data class RawDirectory(val shareId: String, val path: List<String>, val entries: List<SmbDirectoryEntry>, val totalCount: Int)

class RawFilesViewModel(core: RexCoreRepository) : RexLoadViewModel<RawDirectory>() {
    private val browser = AndroidSmbDirectoryBrowser(core)
    fun files(share: SmbShare, path: List<String>, sort: String, filter: String?, offset: Int = 0) = load {
        val entries = browser.list(share, path).filter { entry -> when (filter) {
            "video" -> entry.playable
            "directory" -> entry.directory
            else -> true
        } }
        val comparator = when (sort) {
            "modified" -> compareByDescending<SmbDirectoryEntry> { it.modifiedAt }
            "size" -> compareByDescending { it.size }
            else -> compareBy(String.CASE_INSENSITIVE_ORDER) { it.name }
        }
        val sorted = entries.sortedWith(compareByDescending<SmbDirectoryEntry> { it.directory }.then(comparator)
            .thenComparing(compareBy { it.name }))
        RawDirectory(share.id, path, sorted.drop(offset).take(100), sorted.size)
    }

    suspend fun test(share: SmbShare) { browser.list(share, emptyList()) }
    override fun onCleared() { browser.close() }
}
