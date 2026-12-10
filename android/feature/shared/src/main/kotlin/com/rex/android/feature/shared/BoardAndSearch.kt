package com.rex.android.feature.shared

import com.rex.android.core.model.normalizeExternalImageUri
import androidx.lifecycle.viewModelScope
import com.rex.android.core.model.*
import com.rex.android.core.nativebridge.RexAppError
import com.rex.android.core.nativebridge.RexCoreRepository
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

val rexUiJson = Json { ignoreUnknownKeys = true }
fun JsonElement?.asObject(): JsonObject = this as? JsonObject ?: JsonObject(emptyMap())
fun JsonElement?.objects(): List<JsonObject> = (this as? JsonArray)?.filterIsInstance<JsonObject>().orEmpty()
fun JsonObject.string(name: String): String? = (get(name) as? JsonPrimitive)?.contentOrNull
fun JsonObject.flag(name: String): Boolean = (get(name) as? JsonPrimitive)?.booleanOrNull == true
fun Exception.asRexError() = this as? RexAppError
    ?: RexAppError("request.failed", "The request could not be completed", retryable = true)

internal suspend fun <T> attempt(block: suspend () -> T): UiState<T> = try {
    UiState(data = block())
} catch (error: CancellationException) {
    throw error
} catch (error: Exception) {
    UiState(error = error.asRexError())
}

data class ScriptMedia(val installId: String, val value: JsonObject) {
    val id get() = value.string("id").orEmpty()
    val title get() = value.string("title") ?: id
    val type get() = value.string("mediaType") ?: value.string("type").orEmpty()
    val poster get() = artwork(value.string("coverUrl") ?: value.string("detailPoster") ?: value.string("posterPath"), "w500")
    val backdrop get() = artwork(value.string("backdropPath"), "w780") ?: poster
    val overview get() = value.string("description")
    val year get() = value.string("releaseDate")?.take(4)
    val rating get() = (value["rating"] as? JsonPrimitive)?.doubleOrNull
    val reason get() = value["extra"].asObject().string("reason") ?: value.string("reason")
    fun children(key: String) = value[key].objects().map { ScriptMedia(installId, it) }
    private fun artwork(value: String?, size: String): String? = when {
        value == null -> null
        value.matches(Regex("/[A-Za-z0-9_.-]{1,160}")) -> normalizeExternalImageUri("https://image.tmdb.org/t/p/$size$value")
        else -> normalizeExternalImageUri(value)
    }
}

data class ModuleEntry(val id: String, val title: String, val function: String?, val params: List<JsonObject>)
fun RexModule.entries(): List<ModuleEntry> = metadata["modules"].objects().mapNotNull { entry ->
    val id = entry.string("id") ?: return@mapNotNull null
    ModuleEntry(id, entry.string("title") ?: id, entry.string("functionName"), entry["params"].objects())
}
fun RexModule.canSearch() = capabilities.any { it.equals("search", true) } || metadata["search"] is JsonObject

data class FeedCard(
    val title: String,
    val poster: String? = null,
    val backdrop: String? = null,
    val subtitle: String? = null,
    val item: MediaItem? = null,
    val script: ScriptMedia? = null,
    val person: MediaPerson? = null,
    val personCatalog: String? = null,
) {
    val id get() = item?.id ?: script?.id ?: person?.id ?: title
    val rating get() = item?.communityRating ?: script?.rating
    val year get() = item?.productionYear?.toString() ?: script?.year
    val overview get() = item?.overview ?: script?.overview
}

fun MediaItem.toCard() = FeedCard(name, images.primaryUrl, images.backdropUrl, item = this)
fun ScriptMedia.toCard() = FeedCard(title, poster, backdrop, script = this)
fun MediaPerson.toCard(catalog: String?) = FeedCard(name, primaryUrl, subtitle = role, person = this, personCatalog = catalog)
fun JsonElement?.scriptCards(installId: String) = objects().map { ScriptMedia(installId, it).toCard() }

data class BoardFeed(val cards: List<FeedCard>, val fromCache: Boolean = false)
data class BoardDraft(val board: HomeBoard, val sections: List<BoardSection> = board.sections) {
    val changed get() = board.sections != sections
    fun add(section: BoardSection) = if (sections.size >= 64) this else copy(sections = sections + section)
    fun remove(id: String) = copy(sections = sections.filterNot { it.sectionId == id })
    fun duplicate(id: String, newId: String = UUID.randomUUID().toString()): BoardDraft {
        val index = sections.indexOfFirst { it.sectionId == id }
        if (index < 0 || sections.size >= 64 || sections.any { it.sectionId == newId }) return this
        return copy(sections = sections.toMutableList().apply { add(index + 1, sections[index].copy(sectionId = newId)) })
    }
    fun change(id: String, edit: (BoardSection) -> BoardSection) =
        copy(sections = sections.map { if (it.sectionId == id) edit(it) else it })
    fun move(id: String, offset: Int): BoardDraft {
        val from = sections.indexOfFirst { it.sectionId == id }
        val to = from + offset
        if (from !in sections.indices || to !in sections.indices) return this
        return copy(sections = sections.toMutableList().apply { add(to, removeAt(from)) })
    }
}

data class BoardCatalogs(val defaultId: String?, val connectedIds: List<String>)

fun List<CatalogView>.boardCatalogs(preferredId: String?): BoardCatalogs {
    val connectedIds = filter { it.isConnected }.map { it.id }
    return BoardCatalogs(preferredId?.takeIf { it in connectedIds } ?: connectedIds.firstOrNull(), connectedIds)
}

internal class BoardData(private val core: RexCoreRepository) {
    suspend fun fetch(section: BoardSection, environment: String, catalogs: BoardCatalogs, locale: String): BoardFeed {
        val source = section.source
        val limit = (section.maxItems ?: 30).coerceIn(1, 100)
        val id = source.string("catalogId") ?: catalogs.defaultId
        val parent = source.string("viewId") ?: source.string("parentId")
        val kind = source.string("kind")
        val preset = source.string("preset") ?: kind?.removePrefix("drivemby_")
        val media = when (kind) {
            "rexscript", "rexscript_module" -> {
                val modules = core.modules().filterNot { it.isDisabled }
                val module = modules.firstOrNull { it.installId == source.string("installId") }
                    ?: modules.firstOrNull { it.widgetId == source.string("widgetId") }
                    ?: throw RexAppError("module.missing", "The configured module is unavailable")
                val request = buildJsonObject {
                    put("installId", module.installId)
                    put("moduleId", source.string("moduleId").orEmpty())
                    put("params", source["params"].asObject())
                    put("locale", locale)
                }
                return BoardFeed(forStyle(section.style, core.moduleList(request).scriptCards(module.installId)).take(limit))
            }
            "local_subscriptions" -> {
                val cards = core.subscriptions(environment).filter {
                    source.string("status") == null || it.status == source.string("status")
                }.map { FeedCard(it.title, it.posterUrl, subtitle = it.status) }
                return BoardFeed(cards.take(limit))
            }
            "savedFilter" -> {
                val query = source["query"].asObject()
                val ids = (query["sourceIds"] as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.contentOrNull }
                val selected = catalogs.connectedIds.filter { ids.isNullOrEmpty() || it in ids }
                val result = selected.map { core.items(it, catalogQuery(query.string("keyword"), query, limit)) }
                MediaList(result.flatMap { it.items }, fromCache = result.any { it.fromCache })
            }
            else -> {
                if (id == null || id !in catalogs.connectedIds) return BoardFeed(emptyList())
                val args = buildJsonObject {
                    put("limit", limit); put("recursive", true)
                    parent?.let { put("parentId", it) }
                    listOf("genres", "sortBy", "sortOrder").forEach { key -> source[key]?.let { put(key, it) } }
                    when (preset) {
                        "movies" -> put("includeItemTypes", JsonArray(listOf(JsonPrimitive("Movie"))))
                        "tvshows" -> put("includeItemTypes", JsonArray(listOf(JsonPrimitive("Series"))))
                        "boxsets" -> put("includeItemTypes", JsonArray(listOf(JsonPrimitive("BoxSet"))))
                        "favorites" -> put("isFavorite", true)
                    }
                }
                when (preset) {
                    "resume" -> core.resume(id)
                    "nextUp", "next_up" -> core.nextUp(id, limit.toUInt())
                    "latest" -> MediaList(core.latest(id, parent, limit.toUInt()))
                    "watchlist" -> core.watchlist(id, args)
                    else -> core.items(id, args)
                }
            }
        }
        return BoardFeed(forStyle(section.style, media.items.map { it.toCard() }).take(limit), media.fromCache)
    }

    private fun forStyle(style: BoardWidgetStyle, cards: List<FeedCard>): List<FeedCard> {
        if (style != BoardWidgetStyle.PERSON_RAIL) return cards
        return cards.flatMap { card ->
            card.item?.let { item -> item.people.map { it.toCard(item.catalogId) } }
                ?: card.script?.let { script ->
                    if (script.type.equals("person", true)) listOf(card)
                    else script.children("peoples").map { it.toCard().copy(poster = normalizeExternalImageUri(it.value.string("avatar")) ?: it.poster) }
                }.orEmpty()
        }.distinctBy { it.personCatalog to it.id }
    }
}

class BoardViewModel(private val core: RexCoreRepository) : RexLoadViewModel<HomeState>() {
    private val data = BoardData(core)
    private val sections = MutableStateFlow<Map<String, UiState<BoardFeed>>>(emptyMap())
    val feeds = sections.asStateFlow()
    private val drafts = MutableStateFlow<BoardDraft?>(null)
    val draft = drafts.asStateFlow()
    private val commits = MutableStateFlow(false)
    val saving = commits.asStateFlow()
    private var feedVersion = 0L

    fun refresh(environmentId: String) = load { HomeState(environmentId, core.boards(environmentId)) }
    fun selectBoard(board: HomeBoard, catalogs: BoardCatalogs, locale: String) {
        sections.value = emptyMap()
        loadFeeds(board, catalogs, locale)
    }

    private var loadingFeeds: kotlinx.coroutines.Job? = null
    private fun loadFeeds(board: HomeBoard, catalogs: BoardCatalogs, locale: String) {
        loadingFeeds?.cancel()
        val version = ++feedVersion
        loadingFeeds = viewModelScope.launch {
            board.sections.filter { it.visible }.map { section ->
                async { fetchSection(section, board.environmentId, catalogs, locale, version) }
            }.awaitAll()
        }
    }

    private suspend fun fetchSection(section: BoardSection, environmentId: String, catalogs: BoardCatalogs, locale: String, version: Long) {
        val id = section.sectionId
        sections.value = sections.value + (id to UiState(data = sections.value[id]?.data, loading = true))
        val result = attempt { data.fetch(section, environmentId, catalogs, locale) }
        kotlin.coroutines.coroutineContext.ensureActive()
        if (version == feedVersion) sections.value = sections.value + (id to result)
    }
    fun retry(section: BoardSection, board: HomeBoard, catalogs: BoardCatalogs, locale: String) =
        viewModelScope.launch { fetchSection(section, board.environmentId, catalogs, locale, feedVersion) }

    fun begin(board: HomeBoard) { if (!board.locked && !commits.value) drafts.value = BoardDraft(board) }
    fun discard() { if (!commits.value) drafts.value = null }
    fun edit(change: (BoardDraft) -> BoardDraft) { if (!commits.value) drafts.value = drafts.value?.let(change) }
    fun commit() {
        val draft = drafts.value ?: return
        if (commits.value) return
        if (!draft.changed) { discard(); return }
        commits.value = true
        write({
            try {
                core.updateBoard(buildJsonObject {
                    put("boardId", draft.board.id)
                    put("expectedRev", draft.board.rev)
                    put("sections", rexUiJson.encodeToJsonElement(draft.sections))
                })
                drafts.value = null
            } finally {
                commits.value = false
            }
        }, { refresh(draft.board.environmentId) })
    }

    fun create(environment: String, name: String) = mutate(environment) {
        core.createBoard(buildJsonObject { put("environmentId", environment); put("name", name); put("sections", JsonArray(emptyList())) })
    }
    fun append(board: HomeBoard, section: BoardSection) = mutate(board.environmentId) {
        core.updateBoard(buildJsonObject {
            put("boardId", board.id); put("expectedRev", board.rev)
            put("sections", rexUiJson.encodeToJsonElement(board.sections + section))
        })
    }
    fun duplicate(board: HomeBoard) = mutate(board.environmentId) { core.duplicateBoard(board.id, board.environmentId) }
    fun import(environment: String, text: String) = mutate(environment) { core.importBoard(environment, text) }
    suspend fun export(board: HomeBoard) = core.exportBoard(board.id).toString()
    fun subscribe(environment: String, url: String) = mutate(environment) { core.subscribeBoard(environment, url) }
    fun sync(board: HomeBoard) = mutate(board.environmentId) { core.syncBoard(board.id) }
    fun detach(board: HomeBoard) = mutate(board.environmentId) { core.detachBoard(board.id, board.rev) }
    fun reorder(environment: String, ids: List<String>) = mutate(environment) { core.orderBoards(environment, ids) }
    private fun mutate(environment: String, action: suspend () -> Unit) = write(action) { refresh(environment) }
}

fun catalogQuery(term: String?, filters: JsonObject = JsonObject(emptyMap()), limit: Int = 50): JsonObject = buildJsonObject {
    put("limit", limit); put("recursive", true)
    term?.takeIf { it.isNotBlank() }?.let { put("searchTerm", it) }
    val itemType = when (filters.string("mediaType")?.lowercase()) {
        "movie" -> "Movie"
        "tv", "series" -> "Series"
        "episode" -> "Episode"
        else -> null
    }
    itemType?.let { put("includeItemTypes", buildJsonArray { add(it) }) }
    val fromYear = filters.string("yearFrom")?.toIntOrNull()?.coerceIn(1900, 2100)
    val toYear = filters.string("yearTo")?.toIntOrNull()?.coerceIn(1900, 2100)
    val years = when {
        fromYear != null && toYear != null && fromYear <= toYear -> (fromYear..toYear).toList()
        fromYear != null -> listOf(fromYear)
        toYear != null -> (1900..toYear).toList()
        else -> filters.string("yearPreset")?.toIntOrNull()?.let(::listOf).orEmpty()
    }
    if (years.isNotEmpty()) put("years", buildJsonArray { years.forEach { add(it) } })
    filters.string("sortBy")?.takeIf(String::isNotBlank)?.let { value ->
        val sort = when (value) {
            "rating" -> "CommunityRating"
            "releaseDate" -> "PremiereDate"
            "popularity" -> "DateCreated"
            else -> value
        }
        put("sortBy", buildJsonArray { add(sort) })
    }
    listOf("genres", "sortOrder").forEach { key -> filters[key]?.let { put(key, it) } }
    filters.string("studio")?.takeIf(String::isNotBlank)?.let { put("studios", buildJsonArray { add(it) }) }
    filters.string("customId")?.takeIf { it.isNotBlank() }?.let { put("anyProviderIdEquals", JsonArray(listOf(JsonPrimitive(it)))) }
}

data class SearchSelection(val sources: Set<String>? = null, val filters: JsonObject = JsonObject(emptyMap()))
data class SearchDraft(val committed: SearchSelection, val value: SearchSelection = committed) {
    fun reset() = copy(value = SearchSelection())
    fun apply() = value
    fun cancel() = committed
}
data class SearchGroup(val id: String, val name: String, val result: UiState<BoardFeed>)
data class UnifiedSearchState(val term: String, val groups: List<SearchGroup>, val ai: Boolean)

class UnifiedSearchViewModel(private val core: RexCoreRepository) : RexLoadViewModel<UnifiedSearchState>() {
    private val historyState = MutableStateFlow(UiState<List<JsonObject>>())
    val history = historyState.asStateFlow()

    private var historyJob: kotlinx.coroutines.Job? = null
    fun history(environment: String) {
        historyJob?.cancel()
        historyJob = viewModelScope.launch {
            val result = attempt { core.searchHistory(environment).objects() }
            ensureActive()
            historyState.value = result
        }
    }
    fun forget(environment: String, id: String? = null) = write({
        if (id == null) core.clearSearch(environment) else core.deleteSearch(id)
    }, { history(environment) })
    fun restoreHistory(environment: String, entries: List<JsonObject>) = write({
        entries.asReversed().forEach { entry ->
            entry.string("query")?.let { core.addSearch(environment, it, entry.string("sourceScope")) }
        }
    }, { history(environment) })

    fun search(environment: String, term: String, ai: Boolean, selection: SearchSelection,
               catalogs: List<CatalogView>, modules: List<RexModule>, locale: String) {
        val query = term.trim()
        load {
            if (query.isBlank()) return@load UnifiedSearchState(query, emptyList(), ai)
            val groups = if (ai) {
                val module = modules.firstOrNull { it.widgetId == "rex.nlsearch" && !it.isDisabled }
                    ?: throw RexAppError("ai.moduleMissing", "Enable the rex.nlsearch module to use AI search")
                listOf(SearchGroup(module.installId, module.title, attempt {
                    val params = buildJsonObject {
                        put("language", locale); put("userId", catalogs.firstOrNull()?.userId ?: "local")
                    }
                    BoardFeed(core.moduleSearch(searchRequest(module.installId, query, params, locale)).scriptCards(module.installId))
                }))
            } else coroutineScope {
                val selectedCatalogs = catalogs.filter { selection.sources == null || it.id in selection.sources }
                val selectedModules = modules.filter {
                    !it.isDisabled && it.widgetId != "rex.nlsearch" && it.canSearch() &&
                        (selection.sources == null || it.installId in selection.sources)
                }
                val catalogJobs = selectedCatalogs.map { catalog -> async {
                    SearchGroup(catalog.id, catalog.name, attempt {
                        val media = core.items(catalog.id, catalogQuery(query, selection.filters))
                        BoardFeed(media.items.map { it.toCard() }, media.fromCache)
                    })
                } }
                val moduleJobs = selectedModules.map { module -> async {
                    SearchGroup(module.installId, module.title, attempt {
                        val params = JsonObject(selection.filters.filterValues { it is JsonPrimitive }
                            .mapValues { JsonPrimitive((it.value as JsonPrimitive).content) })
                        BoardFeed(core.moduleSearch(searchRequest(module.installId, query, params, locale)).scriptCards(module.installId))
                    })
                } }
                (catalogJobs + moduleJobs).awaitAll()
            }
            attempt { core.addSearch(environment, query, if (ai) "ai" else null) }
            history(environment)
            UnifiedSearchState(query, groups, ai)
        }
    }
}

private fun searchRequest(id: String, query: String, params: JsonObject, locale: String) = buildJsonObject {
    put("installId", id); put("keyword", query); put("params", params); put("locale", locale)
}
