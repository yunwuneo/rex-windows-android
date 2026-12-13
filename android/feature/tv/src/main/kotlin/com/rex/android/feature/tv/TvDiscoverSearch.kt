@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import android.app.Activity
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import com.rex.android.core.designsystem.LocalRexTypography
import com.rex.android.core.model.*
import com.rex.android.core.nativebridge.RexCoreRepository
import com.rex.android.feature.shared.*
import kotlinx.serialization.json.*

private enum class TvModuleCategory(val label: Int) {
    ALL(R.string.tv_all), OFFICIAL(R.string.tv_official), CUSTOM(R.string.tv_custom)
}

@Composable
internal fun TvDiscover() {
    val workspace = LocalTvWorkspace.current
    val vm = workspace.modules
    val state by vm.state.collectAsState()
    val modules = state.data?.modules.orEmpty()
    var filter by rememberSaveable { mutableStateOf(TvModuleCategory.ALL) }
    var managing by remember { mutableStateOf(false) }
    var import by remember { mutableStateOf<Boolean?>(null) }
    val targets = LocalTvFocus.current
    var restoreManage by remember { mutableStateOf(false) }
    fun refresh() = vm.refresh()
    LaunchedEffect(Unit) { refresh() }
    LaunchedEffect(restoreManage) {
        if (restoreManage) {
            withFrameNanos { }
            targets?.request("discover-manage")
            restoreManage = false
        }
    }
    val filtered = modules.filter { filter == TvModuleCategory.ALL || it.official == (filter == TvModuleCategory.OFFICIAL) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val columns = if (maxWidth >= 670.dp) 3 else 2
        TvPage {
            item("discover-header") {
                Column(Modifier.padding(8.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    TvTitle(stringResource(R.string.tv_discover), page = true)
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        TvModuleCategory.entries.forEachIndexed { index, category ->
                            TvButton(stringResource(category.label), { filter = category }, Modifier.tvEdges(index == 0),
                                "module-category:$category", selected = category == filter)
                        }
                        TvButton(stringResource(R.string.tv_browse_manage_modules), { managing = true },
                            Modifier.tvEdges(first = false, last = true), "discover-manage")
                    }
                }
            }
            if (filtered.isEmpty()) item("discover-empty") {
                when {
                    state.error != null -> TvNotice(state.error?.message.orEmpty(), stringResource(R.string.tv_retry),
                        ::refresh, "discover-retry")
                    state.loading || state.data == null -> TvCaption(stringResource(R.string.tv_loading), Modifier.padding(8.dp))
                    else -> TvCaption(stringResource(R.string.tv_browse_no_modules), Modifier.padding(8.dp))
                }
            }
            items(filtered.chunked(columns), key = { row -> "discover-row:${row.first().installId}" }) { row ->
                Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 3.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    row.forEachIndexed { index, module ->
                        TvModuleCard(module, "module:${module.installId}",
                            Modifier.weight(1f).tvEdges(index == 0, index == row.lastIndex)) {
                            workspace.push(TvRoute.Module(module.installId))
                        }
                    }
                    repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
            if (filtered.isNotEmpty() && state.error != null) item("discover-error") {
                TvNotice(state.error?.message.orEmpty(), stringResource(R.string.tv_retry), ::refresh, "discover-retry")
            }
        }
    }
    if (managing && import == null) {
        TvDialog(stringResource(R.string.tv_browse_manage_modules), { managing = false; restoreManage = true }) {
            TvButton(stringResource(R.string.tv_module_url), { import = false }, Modifier.fillMaxWidth(), "module-url")
            TvButton(stringResource(R.string.tv_index_url), { import = true }, Modifier.fillMaxWidth(), "module-index")
            TvButton(stringResource(R.string.tv_refresh), {
                refresh()
                managing = false
                restoreManage = true
            }, Modifier.fillMaxWidth(), "discover-refresh")
        }
    }
    import?.let { isIndex ->
        val title = stringResource(if (isIndex) R.string.tv_index_url else R.string.tv_module_url)
        TvValueDialog(title, stringResource(R.string.tv_url), "", { import = null }) { url ->
            managing = false
            restoreManage = true
            vm.import(url.trim(), isIndex)
        }
    }
}

private val RexModule.official get() = locationKind.equals("builtin", true) || locationKind.equals("bundled", true) ||
    locationKind.equals("official", true) || widgetId.startsWith("rex.") && originalFileName == null

@Composable
private fun TvModuleCard(module: RexModule, id: String, modifier: Modifier, open: () -> Unit) {
    TvTile(id, modifier.height(126.dp), onClick = open) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            TvText(module.title, style = LocalRexTypography.current.bodyStrong, lines = 1)
            TvCaption(listOf(module.version, stringResource(if (module.isDisabled) R.string.tv_off else R.string.tv_on))
                .joinToString(" · "), lines = 1)
            TvCaption(module.description ?: module.capabilities.joinToString(" · "), lines = 2)
        }
    }
}

private class TvModulePreviewState : ViewModel() {
    var entryId by mutableStateOf<String?>(null)
    var params by mutableStateOf<Map<String, String>?>(null)
}

@Composable
internal fun TvModule(id: String, environment: ViewingEnvironment?) {
    val workspace = LocalTvWorkspace.current
    val vm = workspace.modules
    val locale = LocalTvLocale.current
    val state by vm.state.collectAsState()
    val discovered by workspace.discover.state.collectAsState()
    val module = state.data?.modules?.firstOrNull { it.installId == id }
    val boards by workspace.board.state.collectAsState()
    val board = boards.data?.boards?.firstOrNull { it.id == environment?.activeBoardId }
        ?: boards.data?.boards?.firstOrNull()
    val previewState = remember { workspace.routeModel(TvModulePreviewState::class.java, ::TvModulePreviewState) }
    val pageHolder = rememberSaveableStateHolder()
    val targets = LocalTvFocus.current
    val routeToken = workspace.entry.token
    val entries = remember(module) { module?.entries().orEmpty().distinctBy { it.id } }
    var managing by remember { mutableStateOf(false) }
    var configuring by remember { mutableStateOf(false) }
    var restore by remember { mutableStateOf<String?>(null) }
    val preview = entries.firstOrNull { it.id == previewState.entryId }
    val params = previewState.params
    fun refresh() = vm.refresh(id)
    fun invoke(entry: ModuleEntry, values: Map<String, String>) {
        workspace.discover.invoke(buildJsonObject {
            put("installId", id)
            put("moduleId", entry.id)
            put("locale", locale)
            put("params", JsonObject(values.mapValues { JsonPrimitive(it.value) }))
        })
    }
    fun openPreview(entry: ModuleEntry, values: Map<String, String>) {
        previewState.params = values
        invoke(entry, values)
    }
    fun closePreview() {
        restore = "module-entry:${previewState.entryId}"
        previewState.entryId = null
        previewState.params = null
    }
    LaunchedEffect(id) { refresh() }
    LaunchedEffect(restore) {
        restore?.let {
            withFrameNanos { }
            targets?.request(it)
            restore = null
        }
    }
    if (preview != null && params != null) {
        BackHandler { closePreview() }
        val cards = if (discovered.loading || discovered.error != null) emptyList() else discovered.data?.page.scriptCards(id)
        pageHolder.SaveableStateProvider("preview:${preview.id}") {
            TvPage {
                item("module-preview-title") {
                    TvTitle(preview.title, page = true)
                    if (discovered.loading) TvCaption(stringResource(R.string.tv_loading), Modifier.padding(vertical = 8.dp))
                    discovered.error?.let {
                        TvNotice(it.message, stringResource(R.string.tv_retry), { invoke(preview, params) }, "module-preview-retry")
                    }
                    if (!discovered.loading && discovered.error == null && cards.isEmpty()) {
                        TvCaption(stringResource(R.string.tv_no_result), Modifier.padding(vertical = 8.dp))
                    }
                }
                if (cards.isNotEmpty()) item("module-preview-results") {
                    TvCardRail(cards, "module-preview", choose = workspace::open)
                }
                item("module-preview-actions") {
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        TvButton(stringResource(R.string.tv_back), ::closePreview, id = "module-preview-back")
                        if (board != null && !board.locked && module != null && !discovered.loading && discovered.error == null) {
                            TvButton(stringResource(R.string.tv_browse_add_to_home), {
                                val source = buildJsonObject {
                                    put("kind", "rexscript")
                                    put("installId", id)
                                    put("widgetId", module.widgetId)
                                    put("moduleId", preview.id)
                                    preview.function?.let { put("functionName", it) }
                                    put("params", JsonObject(params.mapValues { JsonPrimitive(it.value) }))
                                }
                                workspace.board.append(board, BoardSection(java.util.UUID.randomUUID().toString(),
                                    preview.title, style = BoardWidgetStyle.FULL_WIDTH_POSTER, source = source))
                                closePreview()
                            }, id = "module-preview-pin")
                        }
                    }
                }
            }
        }
        LaunchedEffect(cards.firstOrNull()?.focusId, discovered.loading) {
            val current = workspace.focus.target(routeToken)
            if (current == "module-entry:${preview.id}" || current == "module-preview-back") {
                withFrameNanos { }
                val target = cards.firstOrNull()?.let { "module-preview:${it.focusId}:0" }
                targets?.request(target ?: if (discovered.error != null) "module-preview-retry" else "module-preview-back")
            }
        }
    } else {
        pageHolder.SaveableStateProvider("module") {
            TvPage {
                item("module-header") {
                    TvTitle(module?.title ?: stringResource(R.string.tv_modules), page = true)
                    if (module != null) {
                        TvCaption(listOfNotNull(module.version, module.author).joinToString(" · "))
                        module.description?.let { TvText(it, Modifier.padding(vertical = 8.dp), lines = 3) }
                    }
                    if (state.loading && module == null) TvCaption(stringResource(R.string.tv_loading))
                }
                if (entries.isNotEmpty() && module?.isDisabled == false) item("module-entries") {
                    TvRail(entries.size, key = { entries[it].id }) { index, edge ->
                        val entry = entries[index]
                        TvButton(entry.title, {
                            previewState.entryId = entry.id
                            previewState.params = null
                            if (entry.params.isEmpty()) openPreview(entry, emptyMap())
                        }, edge.widthIn(max = 266.dp), "module-entry:${entry.id}")
                    }
                }
                if (module?.isDisabled == true || (module == null && !state.loading && state.error == null)) {
                    item("module-unavailable") { TvCaption(stringResource(R.string.tv_module_disabled)) }
                }
                if (state.error != null) item("module-error") {
                    TvNotice(state.error?.message.orEmpty(), stringResource(R.string.tv_retry), ::refresh, "module-retry")
                }
                item("module-actions") {
                    Row(Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        if (module != null) TvButton(stringResource(R.string.tv_browse_manage_modules),
                            { managing = true }, id = "module-manage")
                        TvButton(stringResource(R.string.tv_back), workspace::pop, id = "module-back")
                    }
                }
            }
        }
        if (preview != null) TvParameters(preview.params, ::closePreview) { openPreview(preview, it) }
    }
    if (module != null && managing && !configuring) {
        TvDialog(module.title, { managing = false; restore = "module-manage" },
            status = state.error?.message ?: stringResource(R.string.tv_loading).takeIf { state.loading }) {
            TvButton(stringResource(if (module.isDisabled) R.string.tv_enable else R.string.tv_disable),
                { vm.enable(module, module.isDisabled) }, Modifier.fillMaxWidth(), "module-enabled")
            TvButton(stringResource(R.string.tv_update), { vm.update(id) }, Modifier.fillMaxWidth(), "module-update")
            if (module.hasPreviousVersion) TvButton(stringResource(R.string.tv_rollback), { vm.rollback(id) },
                Modifier.fillMaxWidth(), "module-rollback")
            if (state.data?.params?.isNotEmpty() == true) {
                TvButton(stringResource(R.string.tv_configure), { configuring = true }, Modifier.fillMaxWidth(), "module-configure")
            }
        }
    }
    if (configuring) TvParameters(state.data?.params.orEmpty().map { value ->
        val declaration = module?.metadata?.get("globalParams").objects().firstOrNull { it.string("name") == value.string("name") }
        JsonObject(declaration.orEmpty() + value)
    }, { configuring = false }) {
        vm.params(id, it)
        configuring = false
    }
}

@Composable
private fun TvParameters(params: List<JsonObject>, close: () -> Unit, save: (Map<String, String>) -> Unit) {
    val changes = remember { mutableStateMapOf<String, String>() }
    val defaults = remember(params) { params.associateBy { it.string("name") } }
    fun value(name: String) = changes[name] ?: defaults[name]?.let { it.string("value") ?: it.string("defaultValue") }.orEmpty()
    TvDialog(stringResource(R.string.tv_module_params), close) {
        params.forEach { param ->
            val name = param.string("name") ?: return@forEach
            val type = param.string("paramType") ?: param.string("type")
            if (type in setOf("page", "offset", "constant", "userId", "configId", "timezone")) return@forEach
            val condition = param["belongTo"].asObject()
            val parent = condition.string("paramName")
            if (parent != null && (condition["value"] as? JsonArray).orEmpty().none { (it as? JsonPrimitive)?.content == value(parent) })
                return@forEach
            val sensitive = param.flag("isSensitive") || param.flag("sensitive")
            val label = param.string("title") ?: name
            val options = param["enumOptions"].objects().mapNotNull {
                val key = it.string("value") ?: return@mapNotNull null
                key to (it.string("title") ?: key)
            }
            if (options.isNotEmpty()) {
                TvPreferenceChoice(label, "module-param:$name", value(name), options) { changes[name] = it }
            } else {
                TvInput(label, if (sensitive) changes[name].orEmpty() else value(name), { changes[name] = it },
                    Modifier.fillMaxWidth(), password = sensitive)
            }
            param.string("description")?.let { TvCaption(it) }
        }
        TvButton(stringResource(R.string.tv_save), { save(changes.toMap()) })
    }
}

@Composable
internal fun TvValueDialog(title: String, label: String, initial: String, close: () -> Unit, allowBlank: Boolean = false,
                           save: (String) -> Unit) {
    var text by remember { mutableStateOf(initial) }
    val valid = allowBlank || text.isNotBlank()
    val submit = { if (valid) { save(text); close() } }
    TvDialog(title, close) {
        TvInput(label, text, { text = it }, Modifier.fillMaxWidth(), onDone = submit)
        TvButton(stringResource(R.string.tv_save), submit, enabled = valid)
    }
}

private enum class TvSearchKind(val label: Int) {
    MOVIES(R.string.tv_movies), SERIES(R.string.tv_series), PEOPLE(R.string.tv_people),
    OTHER(R.string.tv_browse_search_other)
}

private val FeedCard.searchKind: TvSearchKind
    get() = when {
        person != null -> TvSearchKind.PEOPLE
        else -> when ((item?.itemType ?: script?.type).orEmpty().lowercase()) {
            "movie" -> TvSearchKind.MOVIES
            "series", "tv", "episode" -> TvSearchKind.SERIES
            "person" -> TvSearchKind.PEOPLE
            else -> TvSearchKind.OTHER
        }
    }

private data class TvSearchRail(val kind: TvSearchKind, val source: SearchGroup, val cards: List<FeedCard>) {
    val id get() = "search:${source.id}:${kind.name}"
}

private data class TvHistoryEntry(val id: String?, val query: String, val ai: Boolean) {
    val focusId get() = id ?: "$ai:$query"
}

private class TvSearchTrendsModel(private val core: RexCoreRepository) : RexLoadViewModel<List<FeedCard>>() {
    private var requested: Pair<String, Boolean>? = null

    fun refresh(catalog: String, rated: Boolean, force: Boolean = false) {
        val key = catalog to rated
        if (requested == key && !force) return
        requested = key
        load {
            val items = if (!rated) core.latest(catalog, null, 20u)
            else core.items(catalog, buildJsonObject {
                put("recursive", true)
                put("limit", 20)
                put("sortOrder", "Descending")
                put("sortBy", JsonArray(listOf(JsonPrimitive("CommunityRating"))))
                put("includeItemTypes", JsonArray(listOf(JsonPrimitive("Movie"), JsonPrimitive("Series"))))
            }).items
            items.map { it.toCard() }
        }
    }
}

@Composable
internal fun TvSearch(environment: ViewingEnvironment?, catalogs: List<CatalogView>) {
    val workspace = LocalTvWorkspace.current
    val vm = workspace.search
    val locale = LocalTvLocale.current
    val context = LocalContext.current
    val state by vm.state.collectAsState()
    val history by vm.history.collectAsState()
    val catalogState by workspace.modules.state.collectAsState()
    val modules = catalogState.data?.modules.orEmpty()
    val aiReady = modules.any { it.widgetId == "rex.nlsearch" && !it.isDisabled }
    val options = remember(catalogs, modules) {
        (catalogs.map { it.id to it.name } + modules.filter {
            !it.isDisabled && it.widgetId != "rex.nlsearch" && it.canSearch()
        }.map { it.installId to it.title }).distinctBy { it.first }
    }
    val sourceKeys = remember(options) { options.mapTo(mutableSetOf()) { it.first } }
    val request = workspace.recentSearch
    val environmentId = environment?.id
    var text by rememberSaveable(environmentId) { mutableStateOf(request?.query.orEmpty()) }
    var ai by rememberSaveable(environmentId) { mutableStateOf(request?.ai ?: false) }
    var sourceIds by rememberSaveable(environmentId) {
        mutableStateOf(request?.selection?.sources?.let { ArrayList(it) })
    }
    var rated by rememberSaveable(environmentId) { mutableStateOf(false) }
    val selection = SearchSelection(sources = sourceIds?.toSet(), filters = request?.selection?.filters ?: JsonObject(emptyMap()))
    var filters by remember { mutableStateOf(false) }
    var historyOpen by remember { mutableStateOf(false) }
    var restore by remember { mutableStateOf<String?>(null) }
    val queryFocus = remember { FocusRequester() }
    val contentFocus = remember { FocusRequester() }
    val targets = LocalTvFocus.current
    val drawer = LocalTvDrawer.current
    val routeToken = workspace.entry.token
    val voiceMissing = stringResource(R.string.tv_voice_missing)
    val empty = stringResource(R.string.tv_no_result)
    val historyEntries = remember(history.data) {
        history.data.orEmpty().mapNotNull { entry ->
            entry.string("query")?.trim()?.takeIf { it.isNotEmpty() }?.let { query ->
                TvHistoryEntry(entry.string("id"), query, entry.string("sourceScope") == "ai")
            }
        }.distinctBy { it.focusId }.take(20)
    }
    fun submit(query: String = text, useAi: Boolean = ai, sources: SearchSelection = selection, updateDraft: Boolean = true) {
        val id = environmentId ?: return
        val term = query.trim()
        if (updateDraft) text = query
        ai = useAi
        if (term.isEmpty()) {
            vm.cancel()
            workspace.recentSearch = null
        } else {
            workspace.recentSearch = TvSearchRequest(term, useAi, sources)
            vm.search(id, term, useAi, sources, catalogs, modules, locale)
        }
    }
    fun cancel() {
        queryFocus.tryFocus()
        vm.cancel()
        workspace.recentSearch = null
    }
    fun historySearch(entry: TvHistoryEntry) {
        historyOpen = false
        restore = "search-input"
        submit(entry.query, entry.ai)
    }
    fun editSearch() { queryFocus.tryFocus() }
    val speech = remember(locale) { Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE, locale) }
    val supported = remember(context, speech) { speech.resolveActivity(context.packageManager) != null }
    val voice = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == Activity.RESULT_OK) {
            result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.let {
                restore = "search-input"
                submit(it)
            }
        }
    }
    LaunchedEffect(environmentId) { environmentId?.let(vm::history) }
    LaunchedEffect(restore) {
        restore?.let {
            withFrameNanos { }
            if (it == "search-input" || targets?.request(it) != true) queryFocus.tryFocus()
            restore = null
        }
    }
    val loading = request != null && state.loading
    val result = if (!loading && state.error == null) request?.let { current ->
        state.data?.takeIf { it.term == current.query && it.ai == current.ai }
    } else null
    val rails = remember(result) {
        result?.groups.orEmpty().flatMap { source ->
            source.result.data?.cards.orEmpty().groupBy { it.searchKind }.map { (kind, cards) ->
                TvSearchRail(kind, source, cards)
            }
        }.sortedBy { it.kind.ordinal }
    }
    val sourceErrors = result?.groups.orEmpty().filter { it.result.error != null }
    LaunchedEffect(loading) {
        if (!loading && workspace.focus.target(routeToken) == "search-cancel") {
            withFrameNanos { }
            contentFocus.tryFocus()
        }
    }
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, top = 8.dp, bottom = 2.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            TvTitle(stringResource(R.string.tv_search), page = true)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically) {
                TvInput(stringResource(if (ai) R.string.tv_browse_ai_query else R.string.tv_query), text, { text = it },
                    Modifier.weight(1f).heightIn(min = 52.dp).focusRequester(queryFocus).tvEdges(true)
                        .focusProperties { down = contentFocus },
                    ime = ImeAction.Search) { if (text.isNotBlank()) submit() }
                TvButton(stringResource(R.string.tv_search), { if (text.isNotBlank()) submit() },
                    Modifier.focusProperties { down = contentFocus }, "search-submit", enabled = environmentId != null)
                if (supported) {
                    TvButton(stringResource(R.string.tv_browse_search_voice_short), {
                        if (!launchTvOptionalActivity(speech.resolveActivity(context.packageManager) != null) {
                                voice.launch(speech)
                            }) workspace.notice = TvNoticeMessage(voiceMissing)
                    }, id = "voice", enabled = environmentId != null)
                }
                if (text.isNotEmpty() || request != null) {
                    TvButton(stringResource(R.string.tv_clear), {
                        queryFocus.tryFocus()
                        submit("")
                    }, id = "search-clear", enabled = environmentId != null)
                }
                TvButton(stringResource(R.string.tv_browse_search_options), { filters = true },
                    Modifier.tvEdges(first = false, last = true), "search-options")
            }
            val mode = stringResource(if (ai) R.string.tv_ai else R.string.tv_standard)
            val filtered = selection.sources
            val labels = listOfNotNull(mode,
                if (ai) null else stringResource(R.string.tv_source_count, filtered?.count { it in sourceKeys } ?: options.size),
                request?.query?.takeIf { it != text.trim() }?.let { stringResource(R.string.tv_browse_results_for, it) })
            TvCaption(labels.joinToString(" · "), lines = 1)
        }
        TvPage(Modifier.weight(1f).focusRequester(contentFocus)) {
            when {
                ai && !aiReady -> item("search-ai-unavailable") {
                    TvNotice(stringResource(R.string.tv_ai_missing), stringResource(R.string.tv_modules),
                        { workspace.landing(TvDestination.DISCOVER) }, "ai-unavailable")
                }
                request == null -> item("search-browse") {
                    TvSearchBrowse(
                        historyEntries, ai, catalogs.firstOrNull(), rated, { rated = it }, drawer,
                        showHistory = { historyOpen = true },
                        searchHistory = ::historySearch,
                        removeHistory = { entry ->
                            targets?.request("history-manage")
                            entry.id?.let { id -> environmentId?.let { vm.forget(it, id) } }
                        },
                        example = { restore = "search-input"; submit(it, true) },
                        choose = workspace::open,
                    )
                    if (!ai && options.isEmpty() && !catalogState.loading) {
                        TvNotice(stringResource(R.string.tv_browse_search_no_sources), stringResource(R.string.tv_libraries),
                            { workspace.landing(TvDestination.LIBRARY) }, "search-no-sources")
                    }
                }
                loading -> item("search-loading") {
                    TvNotice(stringResource(R.string.tv_loading), stringResource(R.string.tv_cancel), ::cancel, "search-cancel")
                }
                state.error != null -> item("search-error") {
                    TvNotice(state.error?.message.orEmpty(), stringResource(R.string.tv_retry),
                        { submit(request.query, request.ai, request.selection, updateDraft = false) }, "search-retry")
                }
                else -> {
                    items(rails, key = { it.id }) { rail ->
                        val label = stringResource(rail.kind.label)
                        val cached = stringResource(R.string.tv_cached).takeIf { rail.source.result.data?.fromCache == true }
                        TvTitle("$label · ${rail.source.name}")
                        cached?.let { TvCaption(it) }
                        TvCardRail(rail.cards, rail.id, person = rail.kind == TvSearchKind.PEOPLE, choose = workspace::open)
                    }
                    items(sourceErrors, key = { "search-error:${it.id}" }) { source ->
                        TvNotice("${source.name} · ${source.result.error?.message.orEmpty()}",
                            stringResource(R.string.tv_retry), {
                                submit(request.query, request.ai, request.selection, updateDraft = false)
                            }, "search:${source.id}:retry")
                    }
                    if (rails.isEmpty() && sourceErrors.isEmpty()) item("search-empty") {
                        val noSources = result?.groups?.isEmpty() == true && !ai
                        TvNotice(if (noSources) stringResource(R.string.tv_browse_search_no_sources) else empty,
                            stringResource(if (noSources) R.string.tv_libraries else R.string.tv_browse_search_edit),
                            { if (noSources) workspace.landing(TvDestination.LIBRARY) else editSearch() }, "search-empty")
                    }
                }
            }
        }
    }
    if (filters) {
        TvSearchOptions(ai, selection.sources, options, close = { filters = false; restore = "search-options" }) { useAi, selected ->
            val changed = useAi != ai || (!useAi && selected != selection.sources)
            ai = useAi
            sourceIds = selected?.let { ArrayList(it) }
            filters = false
            restore = "search-options"
            if (changed && request != null) submit(request.query, useAi, selection.copy(sources = selected), updateDraft = false)
        }
    }
    if (historyOpen) {
        TvSearchHistory(historyEntries, close = { historyOpen = false; restore = "history-manage" },
            search = ::historySearch,
            delete = { entry -> entry.id?.let { id -> environmentId?.let { vm.forget(it, id) } } },
            clear = { environmentId?.let { vm.forget(it) } })
    }
}

@Composable
private fun TvSearchBrowse(
    history: List<TvHistoryEntry>,
    ai: Boolean,
    catalog: CatalogView?,
    rated: Boolean,
    rate: (Boolean) -> Unit,
    drawer: FocusRequester?,
    showHistory: () -> Unit,
    searchHistory: (TvHistoryEntry) -> Unit,
    removeHistory: (TvHistoryEntry) -> Unit,
    example: (String) -> Unit,
    choose: (FeedCard) -> Unit,
) {
    val historyFocus = remember { FocusRequester() }
    val suggestionsFocus = remember { FocusRequester() }
    val hasSuggestions = ai || catalog != null
    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        if (history.isNotEmpty()) {
            val width = if (hasSuggestions) Modifier.width(216.dp) else Modifier.fillMaxWidth(.62f)
            Column(width.focusRequester(historyFocus).focusGroup(),
                verticalArrangement = Arrangement.spacedBy(8.dp)) {
                TvTitle(stringResource(R.string.tv_search_history))
                val edge = Modifier.fillMaxWidth().tvEdges(true).focusProperties {
                    if (hasSuggestions) right = suggestionsFocus
                }
                history.take(3).forEach { entry ->
                    TvButton(entry.query, { searchHistory(entry) }, edge, "history:${entry.focusId}",
                        longClick = entry.id?.let { { removeHistory(entry) } })
                }
                TvButton(stringResource(R.string.tv_browse_manage_history), showHistory, edge, "history-manage")
            }
        }
        if (hasSuggestions) {
            Column(Modifier.weight(1f).focusRequester(suggestionsFocus).focusGroup(),
                verticalArrangement = Arrangement.spacedBy(8.dp)) {
                CompositionLocalProvider(LocalTvDrawer provides if (history.isEmpty()) drawer else historyFocus) {
                    if (ai) {
                        TvTitle(stringResource(R.string.tv_ai_examples))
                        val examples = listOf(R.string.tv_example_1, R.string.tv_example_2, R.string.tv_example_3,
                            R.string.tv_example_4, R.string.tv_example_5, R.string.tv_example_6)
                        TvRail(examples.size, rows = 2, height = 188.dp) { index, edge ->
                            val prompt = stringResource(examples[index])
                            TvButton(prompt, { example(prompt) }, edge.width(214.dp).height(66.dp), "example:$index")
                        }
                    } else if (catalog != null) {
                        TvSearchTrends(catalog, rated, rate, choose)
                    }
                }
            }
        }
    }
}

@Composable
private fun TvSearchTrends(catalog: CatalogView, rated: Boolean, rate: (Boolean) -> Unit, choose: (FeedCard) -> Unit) {
    val workspace = LocalTvWorkspace.current
    val vm = remember {
        workspace.routeModel(TvSearchTrendsModel::class.java) { TvSearchTrendsModel(workspace.core) }
    }
    val trends by vm.state.collectAsState()
    LaunchedEffect(catalog.id, rated) { vm.refresh(catalog.id, rated) }
    TvTitle(stringResource(R.string.tv_trending))
    Row(Modifier.padding(start = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TvButton(stringResource(R.string.tv_recently_added), { rate(false) }, Modifier.tvEdges(true),
            "search-trend:recent", selected = !rated)
        TvButton(stringResource(R.string.tv_highest_rated), { rate(true) }, Modifier.tvEdges(first = false, last = true),
            "search-trend:rated", selected = rated)
    }
    val cards = trends.data.orEmpty().takeUnless { trends.loading || trends.error != null }.orEmpty()
    when {
        cards.isNotEmpty() -> TvRail(cards.size, key = { "${cards[it].focusId}:$it" }) { index, edge ->
            val card = cards[index]
            TvMediaCard(card, "search-trends:${card.focusId}:$index", edge, width = 128.dp, height = 186.dp) { choose(card) }
        }
        trends.loading -> TvCaption(stringResource(R.string.tv_loading), Modifier.padding(8.dp))
        trends.error != null -> TvNotice(trends.error?.message.orEmpty(), stringResource(R.string.tv_retry),
            { vm.refresh(catalog.id, rated, force = true) }, "trends-retry")
        else -> TvCaption(stringResource(R.string.tv_empty), Modifier.padding(8.dp))
    }
}

@Composable
private fun TvSearchOptions(
    ai: Boolean,
    selected: Set<String>?,
    options: List<Pair<String, String>>,
    close: () -> Unit,
    apply: (Boolean, Set<String>?) -> Unit,
) {
    val all = remember(options) { options.mapTo(mutableSetOf()) { it.first } }
    var pendingAi by remember { mutableStateOf(ai) }
    var pending by remember { mutableStateOf(selected) }
    val selectedSources = pending?.intersect(all) ?: all
    val canApply = pendingAi || pending == null || selectedSources.isNotEmpty()
    val applyFocus = remember { FocusRequester() }
    TvDialog(stringResource(R.string.tv_browse_search_options), close, footer = {
        TvButton(stringResource(R.string.tv_done), {
            apply(pendingAi, if (pending == null || selectedSources == all) null else selectedSources)
        }, Modifier.focusRequester(applyFocus), id = "search-options-apply", enabled = canApply)
    }) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            TvButton(stringResource(R.string.tv_standard), { pendingAi = false }, id = "standard-search", selected = !pendingAi)
            TvButton(stringResource(R.string.tv_ai), { pendingAi = true }, id = "ai-search", selected = pendingAi)
        }
        if (!pendingAi && options.isNotEmpty()) {
            val sourceButton = Modifier.fillMaxWidth().focusProperties { if (canApply) right = applyFocus }
            TvTitle(stringResource(R.string.tv_source_count, selectedSources.size))
            TvButton(stringResource(R.string.tv_all), { pending = null }, sourceButton, "filter-all",
                selected = selectedSources == all)
            options.forEach { (id, name) ->
                TvButton(name, {
                    pending = if (id in selectedSources) selectedSources - id else selectedSources + id
                }, sourceButton, "filter:$id", selected = id in selectedSources)
            }
        }
    }
}

@Composable
private fun TvSearchHistory(
    entries: List<TvHistoryEntry>,
    close: () -> Unit,
    search: (TvHistoryEntry) -> Unit,
    delete: (TvHistoryEntry) -> Unit,
    clear: () -> Unit,
) {
    var managing by remember { mutableStateOf(false) }
    val manageFocus = remember { FocusRequester() }
    TvDialog(stringResource(R.string.tv_search_history), close, footer = {
        if (entries.isNotEmpty() || managing) {
            if (managing && entries.isNotEmpty()) {
                TvButton(stringResource(R.string.tv_clear_history), { manageFocus.tryFocus(); clear() }, id = "history-clear")
            }
            TvButton(stringResource(if (managing) R.string.tv_done else R.string.tv_browse_manage_history),
                { managing = !managing }, Modifier.focusRequester(manageFocus), id = "dialog-history-manage")
        }
    }) {
        if (entries.isEmpty()) TvCaption(stringResource(R.string.tv_empty))
        entries.forEach { entry ->
            val canRemove = managing && entry.id != null
            val label = if (canRemove) stringResource(R.string.tv_browse_delete_history, entry.query) else entry.query
            TvButton(label, {
                if (canRemove) {
                    manageFocus.tryFocus()
                    delete(entry)
                } else search(entry)
            }, Modifier.fillMaxWidth(),
                "dialog-history:${entry.focusId}")
        }
    }
}
