package com.rex.android.feature.tv

import android.app.Activity
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import com.rex.android.core.model.*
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
    var import by remember { mutableStateOf<Boolean?>(null) }
    fun refresh() = vm.refresh()
    LaunchedEffect(Unit) { refresh() }
    TvPage {
        item {
            TvTitle(stringResource(R.string.tv_discover), page = true)
            TvRail(3) { index, edge ->
                when (index) {
                    0 -> TvButton(stringResource(R.string.tv_module_url), { import = false }, edge, "module-url")
                    1 -> TvButton(stringResource(R.string.tv_index_url), { import = true }, edge, "module-index")
                    else -> TvButton(stringResource(R.string.tv_refresh), ::refresh, edge, "discover-refresh")
                }
            }
            state.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), ::refresh, "discover-retry") }
        }
        if (filter == TvModuleCategory.ALL) {
            val official = modules.filter { it.official }
            val custom = modules.filterNot { it.official }
            listOf(TvModuleCategory.OFFICIAL to official, TvModuleCategory.CUSTOM to custom).forEach { (category, entries) ->
                if (entries.isNotEmpty()) item {
                    TvTitle(stringResource(category.label))
                    TvRail(entries.size, key = { entries[it].installId }) { index, edge ->
                        val module = entries[index]
                        TvModuleCard(module, "discovery:${module.installId}", edge) { workspace.push(TvRoute.Module(module.installId)) }
                    }
                }
            }
        }
        item {
            TvTitle(stringResource(R.string.tv_modules))
            TvRail(TvModuleCategory.entries.size) { index, edge ->
                val category = TvModuleCategory.entries[index]
                TvButton(stringResource(category.label), { filter = category }, edge, "module-category:$category",
                    selected = category == filter)
            }
        }
        val filtered = modules.filter { filter == TvModuleCategory.ALL || it.official == (filter == TvModuleCategory.OFFICIAL) }
        items(filtered.chunked(3)) { row ->
            TvRail(row.size) { index, edge ->
                val module = row[index]
                TvModuleCard(module, "module:${module.installId}", edge) { workspace.push(TvRoute.Module(module.installId)) }
            }
        }
    }
    import?.let { isIndex ->
        val title = stringResource(if (isIndex) R.string.tv_index_url else R.string.tv_module_url)
        TvValueDialog(title, stringResource(R.string.tv_url), "", { import = null }) { url ->
            vm.import(url.trim(), isIndex)
        }
    }
}

private val RexModule.official get() = locationKind.equals("builtin", true) || locationKind.equals("bundled", true) ||
    locationKind.equals("official", true) || widgetId.startsWith("rex.") && originalFileName == null

@Composable
private fun TvModuleCard(module: RexModule, id: String, modifier: Modifier, open: () -> Unit) {
    TvTile(id, modifier.width(252.dp).height(132.dp), onClick = open) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            TvText(module.title, lines = 1)
            TvCaption(listOf(module.version, stringResource(if (module.isDisabled) R.string.tv_off else R.string.tv_on))
                .joinToString(" · "), lines = 1)
            TvCaption(module.description ?: module.capabilities.joinToString(" · "), lines = 2)
        }
    }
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
    var configuring by remember { mutableStateOf(false) }
    var previewing by remember { mutableStateOf<ModuleEntry?>(null) }
    var entryParams by remember { mutableStateOf<Map<String, String>?>(null) }
    fun refresh() = vm.refresh(id)
    fun preview(entry: ModuleEntry, params: Map<String, String>) {
        entryParams = params
        workspace.discover.invoke(buildJsonObject {
            put("installId", id)
            put("moduleId", entry.id)
            put("locale", locale)
            put("params", JsonObject(params.mapValues { JsonPrimitive(it.value) }))
        })
    }
    LaunchedEffect(id) { refresh() }
    TvPage {
        item {
            TvTitle(module?.title ?: stringResource(R.string.tv_modules), page = true)
            if (module != null) {
                TvCaption(listOfNotNull(module.version, module.author, module.capabilities.joinToString(" · ")).joinToString(" · "))
                module.description?.let { TvText(it, lines = 4) }
                TvRail(4) { index, edge ->
                    when (index) {
                        0 -> TvButton(stringResource(if (module.isDisabled) R.string.tv_enable else R.string.tv_disable),
                            { vm.enable(module, module.isDisabled) }, edge, "module-enabled")
                        1 -> TvButton(stringResource(R.string.tv_update), { vm.update(id) }, edge, "module-update")
                        2 -> TvButton(stringResource(R.string.tv_rollback), { vm.rollback(id) }, edge,
                            "module-rollback", enabled = module.hasPreviousVersion)
                        else -> TvButton(stringResource(R.string.tv_configure), { configuring = true }, edge,
                            "module-configure", enabled = state.data?.params?.isNotEmpty() == true)
                    }
                }
            }
            state.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), ::refresh) }
            if (module == null) TvButton(stringResource(R.string.tv_back), workspace::pop, Modifier.tvEdges(true))
        }
        val entries = module?.entries().orEmpty()
        if (entries.isNotEmpty()) item {
            TvRail(entries.size) { index, edge ->
                val entry = entries[index]
                TvButton(entry.title, {
                    entryParams = null
                    previewing = entry
                    if (entry.params.isEmpty()) preview(entry, emptyMap())
                }, edge, "module-entry:${entry.id}", enabled = module?.isDisabled == false)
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
    previewing?.let { entry ->
        val params = entryParams
        val dismiss = { previewing = null }
        if (params == null) TvParameters(entry.params, dismiss) { preview(entry, it) }
        else TvDialog(entry.title, dismiss) {
            if (discovered.loading) TvCaption(stringResource(R.string.tv_loading))
            discovered.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), { preview(entry, params) }) }
            val cards = discovered.data?.page.scriptCards(id)
            if (!discovered.loading && discovered.error == null) {
                if (board != null && !board.locked && module != null) {
                    TvButton("+ ${stringResource(R.string.tv_home)}", {
                        val source = buildJsonObject {
                            put("kind", "rexscript")
                            put("installId", id)
                            put("widgetId", module.widgetId)
                            put("moduleId", entry.id)
                            entry.function?.let { put("functionName", it) }
                            put("params", JsonObject(params.mapValues { JsonPrimitive(it.value) }))
                        }
                        workspace.board.append(board, BoardSection(java.util.UUID.randomUUID().toString(),
                            entry.title, style = BoardWidgetStyle.FULL_WIDTH_POSTER, source = source))
                        dismiss()
                    })
                }
                if (cards.isEmpty()) TvCaption(stringResource(R.string.tv_no_result))
                cards.forEachIndexed { index, card ->
                    TvButton(card.title, { dismiss(); workspace.open(card) }, Modifier.fillMaxWidth(), "preview:$index")
                }
            }
        }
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
    val options = catalogs.map { it.id to it.name } + modules.filter { !it.isDisabled && it.widgetId != "rex.nlsearch" && it.canSearch() }
        .map { it.installId to it.title }
    var text by rememberSaveable(environment?.id) { mutableStateOf(workspace.recentSearch?.query.orEmpty()) }
    var ai by rememberSaveable(environment?.id) { mutableStateOf(workspace.recentSearch?.ai ?: false) }
    var selection by remember(environment?.id) { mutableStateOf(workspace.recentSearch?.selection ?: SearchSelection()) }
    var filters by remember { mutableStateOf(false) }
    val request = workspace.recentSearch
    val voiceMissing = stringResource(R.string.tv_voice_missing)
    var rated by rememberSaveable { mutableStateOf(false) }
    val trends by produceState(emptyList<FeedCard>(), catalogs.firstOrNull()?.id, rated, request == null && !ai) {
        value = emptyList()
        val catalog = catalogs.firstOrNull() ?: return@produceState
        if (request != null || ai) return@produceState
        value = tvRequest {
            val items = if (!rated) workspace.core.latest(catalog.id, null, 20u)
            else workspace.core.items(catalog.id, buildJsonObject {
                put("recursive", true); put("limit", 20); put("sortOrder", "Descending")
                put("sortBy", JsonArray(listOf(JsonPrimitive("CommunityRating"))))
                put("includeItemTypes", JsonArray(listOf(JsonPrimitive("Movie"), JsonPrimitive("Series"))))
            }).items
            items.map { it.toCard() }
        }.data.orEmpty()
    }
    fun submit(query: String = text, useAi: Boolean = ai, sources: SearchSelection = selection) {
        val id = environment?.id ?: return
        val term = query.trim()
        text = query
        if (term.isEmpty()) {
            vm.cancel()
            workspace.recentSearch = null
        } else {
            workspace.recentSearch = TvSearchRequest(term, useAi, sources)
            vm.search(id, term, useAi, sources, catalogs, modules, locale)
        }
    }
    fun mode(toAi: Boolean) {
        if (ai == toAi) return
        ai = toAi
        if (request != null) submit(text, toAi)
    }
    val speech = remember(locale) { Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        .putExtra(RecognizerIntent.EXTRA_LANGUAGE, locale) }
    val supported = remember(context, speech) { speech.resolveActivity(context.packageManager) != null }
    val voice = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == Activity.RESULT_OK)
            result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.let { submit(it) }
    }
    LaunchedEffect(environment?.id) { environment?.id?.let(vm::history) }
    val result = request?.let { current -> state.data?.takeIf { it.term == current.query && it.ai == current.ai } }
    TvPage {
        item {
            TvTitle(stringResource(R.string.tv_search), page = true)
            Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (supported) TvButton(stringResource(R.string.tv_voice), {
                    if (!launchTvOptionalActivity(speech.resolveActivity(context.packageManager) != null) { voice.launch(speech) }) {
                        workspace.notice = TvNoticeMessage(voiceMissing)
                    }
                }, Modifier.tvEdges(true), "voice")
                TvInput(stringResource(R.string.tv_query), text, { text = it }, Modifier.weight(1f).tvEdges(!supported),
                    ime = ImeAction.Search) { submit() }
                TvButton(stringResource(R.string.tv_search), { submit() }, id = "search-submit", enabled = environment != null)
                if (text.isNotEmpty()) TvButton(stringResource(R.string.tv_clear), { submit("") }, id = "search-clear")
            }
            TvRail(if (ai) 2 else 3) { index, edge ->
                when (index) {
                    0 -> TvButton(stringResource(R.string.tv_standard), { mode(false) }, edge, "standard-search", selected = !ai)
                    1 -> TvButton(stringResource(R.string.tv_ai), { mode(true) }, edge, "ai-search", selected = ai)
                    else -> TvButton(stringResource(R.string.tv_source_count, selection.sources?.size ?: options.size),
                        { filters = true }, edge, "search-sources")
                }
            }
            if (ai && !aiReady) TvNotice(stringResource(R.string.tv_ai_missing), stringResource(R.string.tv_modules),
                { workspace.landing(TvDestination.DISCOVER) }, "ai-unavailable")
            if (state.loading && request != null) TvNotice(stringResource(R.string.tv_loading), stringResource(R.string.tv_cancel), {
                vm.cancel()
                workspace.recentSearch = null
            })
            if (request != null) state.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), { submit() }) }
        }
        if (request == null) {
            val entries = history.data.orEmpty().take(20)
            if (entries.isNotEmpty()) item {
                TvTitle(stringResource(R.string.tv_search_history))
                TvRail(entries.size + 1) { index, edge ->
                    if (index == entries.size) TvButton(stringResource(R.string.tv_clear_history), {
                        environment?.id?.let { vm.forget(it) }
                    }, edge, "history-clear")
                    else {
                        val entry = entries[index]
                        val query = entry.string("query").orEmpty()
                        TvButton(query, { submit(query) }, edge, "history:$index",
                            longClick = { entry.string("id")?.let { id -> environment?.id?.let { vm.forget(it, id) } } })
                    }
                }
            }
            if (ai && aiReady) item {
                TvTitle(stringResource(R.string.tv_ai_examples))
                val examples = listOf(R.string.tv_example_1, R.string.tv_example_2, R.string.tv_example_3,
                    R.string.tv_example_4, R.string.tv_example_5, R.string.tv_example_6)
                TvRail(examples.size, rows = 2, height = 190.dp) { index, edge ->
                    val example = stringResource(examples[index])
                    TvButton(example, { submit(example, true) }, edge.width(238.dp), "example:$index")
                }
            }
            if (!ai && catalogs.isNotEmpty()) item {
                TvTitle(stringResource(R.string.tv_trending))
                TvRail(2) { index, edge ->
                    TvButton(stringResource(if (index == 0) R.string.tv_recently_added else R.string.tv_highest_rated),
                        { rated = index == 1 }, edge, "search-trend:$index", selected = rated == (index == 1))
                }
                TvCardRail(trends, "search-trends", choose = workspace::open)
            }
        }
        result?.groups.orEmpty().forEach { source ->
            val response = source.result
            val error = response.error
            if (error != null) item {
                TvNotice("${source.name} · ${error.message}", stringResource(R.string.tv_retry), { submit() }, "search:${source.id}:retry")
                if (ai) TvButton(stringResource(R.string.tv_standard), { mode(false) }, Modifier.tvEdges(true))
            }
            response.data?.cards.orEmpty().groupBy { card ->
                when ((card.item?.itemType ?: card.script?.type).orEmpty().lowercase()) {
                    "series", "tv", "episode" -> R.string.tv_series
                    "person" -> R.string.tv_people
                    "movie" -> R.string.tv_movies
                    else -> R.string.tv_all
                }
            }.forEach { (type, cards) ->
                item {
                    TvTitle("${stringResource(type)} · ${source.name}")
                    if (response.data?.fromCache == true) TvCaption(stringResource(R.string.tv_cached))
                    TvCardRail(cards, "search:${source.id}:$type", person = type == R.string.tv_people, choose = workspace::open)
                }
            }
        }
        if (result != null && result.groups.all { it.result.error == null && it.result.data?.cards.isNullOrEmpty() }) item {
            TvNotice(stringResource(R.string.tv_no_result), stringResource(R.string.tv_search), { submit("") })
        }
    }
    if (filters) {
        var pending by remember { mutableStateOf(selection.sources ?: options.map { it.first }.toSet()) }
        TvDialog(stringResource(R.string.tv_sources), { filters = false }) {
            TvButton(stringResource(R.string.tv_all), { pending = options.map { it.first }.toSet() })
            options.forEach { (id, name) ->
                TvButton(name, { pending = if (id in pending) pending - id else pending + id }, Modifier.fillMaxWidth(),
                    "filter:$id", selected = id in pending)
            }
            TvButton(stringResource(R.string.tv_done), {
                selection = SearchSelection(sources = pending)
                filters = false
                if (request != null) submit(text, sources = selection)
            }, enabled = pending.isNotEmpty())
        }
    }
}
