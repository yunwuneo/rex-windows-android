package com.rex.android.feature.mobile

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.feature.shared.*
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

@Composable
private fun ModuleCard(module: RexModule, modifier: Modifier = Modifier, open: () -> Unit) {
    Card(modifier.clickable(onClick = open)) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                CoverImage(module.iconUrl, Modifier.size(40.dp).clip(LocalRexShapes.current.control))
                Column(Modifier.weight(1f)) {
                    Text(module.title, style = LocalRexTypography.current.bodyStrong, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Secondary(listOfNotNull(module.version, module.author).joinToString(" · "))
                }
            }
            module.description?.let { Secondary(it, maxLines = 2) }
            Secondary(listOf(stringResource(if (module.isDisabled) R.string.disabled else R.string.enabled),
                module.capabilities.joinToString(" · "), module.entries().size.toString()).filter { it.isNotBlank() }.joinToString(" · "))
        }
    }
}

@Composable
internal fun DiscoverScreen() {
    val workspace = LocalWorkspace.current
    val vm = workspace.modules
    val state by vm.state.collectAsState()
    val library by workspace.libraries.state.collectAsState()
    val categories = listOf(R.string.featured, R.string.movies, R.string.series, R.string.anime, R.string.trending, R.string.ai_search)
    var selected by rememberSaveable { mutableIntStateOf(R.string.featured) }
    val modules = state.data?.modules.orEmpty()
    val locale = LocalLocale.current
    val channels = remember(modules, selected) {
        val needles = when (selected) {
            R.string.movies -> listOf("movie", "电影")
            R.string.series -> listOf("tv", "series", "剧集")
            R.string.anime -> listOf("anime", "animation", "动漫")
            R.string.trending -> listOf("trend", "popular", "热门", "趋势", "榜")
            else -> emptyList()
        }
        modules.filterNot { it.isDisabled }.flatMap { module -> module.entries().map { module to it } }
            .filter { (_, entry) -> needles.isEmpty() || needles.any { needle ->
                entry.title.contains(needle, true) || entry.id.contains(needle, true)
            } }.take(12)
    }
    val featured by produceState(UiState<List<FeedCard>>(), library.data?.catalogs, selected) {
        val catalog = library.data?.catalogs?.firstOrNull() ?: return@produceState
        value = viewRequest {
            val items = if (selected == R.string.movies || selected == R.string.series) {
                val type = if (selected == R.string.movies) "Movie" else "Series"
                workspace.core.items(catalog.id, catalogQuery(null, buildJsonObject { put("mediaType", type) }, 6)).items
            } else workspace.core.latest(catalog.id, null, 6u)
            items.map { it.toCard() }
        }
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(18.dp)) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                ScreenTitle(stringResource(R.string.discover))
                Spacer(Modifier.weight(1f))
                TextButton(onClick = { workspace.navigate(MobileRoute.Modules) }) { Text(stringResource(R.string.modules)) }
                GlyphButton("↻", stringResource(R.string.refresh)) { vm.refresh(); workspace.libraries.refresh() }
            }
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(categories) { category ->
                    FilterChip(selected == category, onClick = {
                        if (category == R.string.ai_search) { workspace.searchAi = true; workspace.landing(Destination.SEARCH) }
                        else selected = category
                    }, label = { Text(stringResource(category)) })
                }
            }
            LoadFeedback(state) { vm.refresh() }
            if (state.data?.tmdbReady == false) InlineNotice(stringResource(R.string.tmdb_missing), {
                workspace.navigate(MobileRoute.Preferences(PreferencePage.MODULES))
            })
        }
        if (featured.data.orEmpty().isNotEmpty()) item {
            val banner = BoardSection("discover", stringResource(R.string.featured), style = BoardWidgetStyle.BANNER,
                source = JsonObject(emptyMap()))
            BoardWidget(banner, featured.data.orEmpty(), workspace::open, {})
        }
        if (modules.isNotEmpty()) item {
            SectionTitle(stringResource(R.string.modules))
            LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(modules) { module ->
                    ModuleCard(module, Modifier.width(252.dp)) { workspace.navigate(MobileRoute.Module(module.installId)) }
                }
            }
        }
        items(channels, key = { it.first.installId + ":" + it.second.id }) { (module, entry) ->
            val page by produceState(UiState<List<FeedCard>>(loading = true), module.installId, entry.id, locale) {
                value = viewRequest { loadEntry(workspace, module, entry, locale) }
            }
            val cards = page.data.orEmpty()
            Row(verticalAlignment = Alignment.CenterVertically) {
                SectionTitle(entry.title, Modifier.weight(1f))
                TextButton(onClick = { workspace.navigate(MobileRoute.Entry(module, entry)) }) {
                    Text(stringResource(R.string.add_to_home))
                }
            }
            if (cards.isNotEmpty()) LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(cards.take(10)) { PosterTile(it, Modifier.width(116.dp)) { workspace.open(it) } }
            }
            else LoadFeedback(page) { workspace.navigate(MobileRoute.Entry(module, entry)) }
        }
        if (!state.loading && modules.isEmpty() && featured.data.isNullOrEmpty()) item {
            EmptyPanel(stringResource(R.string.empty), action = stringResource(R.string.import_module)) {
                workspace.navigate(MobileRoute.Modules)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ModuleBrowserScreen() {
    val workspace = LocalWorkspace.current
    val vm = workspace.modules
    val state by vm.state.collectAsState()
    var query by rememberSaveable { mutableStateOf("") }
    var origin by rememberSaveable { mutableStateOf<String?>(null) }
    var capability by rememberSaveable { mutableStateOf<String?>(null) }
    var imports by remember { mutableStateOf(false) }
    var urlKind by remember { mutableStateOf<Boolean?>(null) }
    val import = ImportDocument(arrayOf("application/javascript", "text/javascript", "text/plain", "application/octet-stream"),
        4_194_304) { name, text -> vm.importFile(name, text) }
    val modules = state.data?.modules.orEmpty()
    val capabilities = modules.flatMap { it.capabilities }.distinct().sorted()
    val filtered = modules.filter { module ->
        (query.isBlank() || listOfNotNull(module.title, module.author, module.description, module.widgetId).any { it.contains(query, true) }) &&
            (origin == null || module.origin() == origin) && (capability == null || capability in module.capabilities)
    }
    val columns = LocalBand.current.ordinal + 1
    LaunchedEffect(Unit) { vm.refresh() }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                ScreenTitle(stringResource(R.string.modules))
                Spacer(Modifier.weight(1f))
                Button(onClick = { imports = true }) { Text(stringResource(R.string.import_module)) }
            }
            OutlinedTextField(query, { query = it }, Modifier.fillMaxWidth().widthIn(max = 640.dp),
                label = { Text(stringResource(R.string.search)) }, singleLine = true)
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(listOf(null to R.string.all, "official" to R.string.official, "remote" to R.string.remote, "local" to R.string.local)) {
                    FilterChip(origin == it.first, { origin = it.first }, label = { Text(stringResource(it.second)) })
                }
            }
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(capabilities) { value -> FilterChip(capability == value, {
                    capability = value.takeIf { capability != value }
                }, label = { Text(value) }) }
            }
            LoadFeedback(state) { vm.refresh() }
        }
        items(filtered.chunked(columns)) { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                row.forEach { module -> ModuleCard(module, Modifier.weight(1f)) { workspace.navigate(MobileRoute.Module(module.installId)) } }
                repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
        if (filtered.isEmpty() && !state.loading) item { EmptyPanel(stringResource(R.string.no_results)) }
    }
    if (imports) ModalBottomSheet(onDismissRequest = { imports = false }) {
        Column(Modifier.padding(16.dp)) {
            SectionTitle(stringResource(R.string.import_module))
            TextButton(onClick = { imports = false; urlKind = false }) { Text(stringResource(R.string.module_url)) }
            TextButton(onClick = { imports = false; urlKind = true }) { Text(stringResource(R.string.source_url)) }
            TextButton(onClick = { imports = false; import() }) { Text(stringResource(R.string.local_script)) }
        }
    }
    val index = urlKind
    if (index != null) DialogText(stringResource(if (index) R.string.source_url else R.string.module_url),
        stringResource(R.string.url), onDismiss = { urlKind = null }) { vm.import(it, index) }
}

private fun RexModule.origin() = when {
    widgetId.startsWith("rex.") && originalFileName == null -> "official"
    originalFileName != null || locationKind.contains("local", true) -> "local"
    else -> "remote"
}

@Composable
internal fun ModuleDetailScreen(id: String) {
    val workspace = LocalWorkspace.current
    val vm = workspace.modules
    val state by vm.state.collectAsState()
    val modules = state.data?.modules.orEmpty()
    val module = modules.firstOrNull { it.installId == id }
    var params by remember { mutableStateOf(false) }
    var remove by remember { mutableStateOf(false) }
    LaunchedEffect(id) { vm.refresh(id) }
    if (module == null) {
        LoadFeedback(state) { vm.refresh(id) }
        if (!state.loading) EmptyPanel(stringResource(R.string.no_results))
        return
    }
    val entries = module.entries()
    val parameters = state.data?.params.orEmpty()
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        item {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                CoverImage(module.iconUrl, Modifier.size(56.dp).clip(LocalRexShapes.current.card))
                Column(Modifier.weight(1f)) { ScreenTitle(module.title); Secondary(listOfNotNull(module.author, module.version).joinToString(" · ")) }
                Switch(checked = !module.isDisabled, onCheckedChange = { vm.enable(module, it) })
            }
            module.description?.let { Secondary(it) }
            LoadFeedback(state) { vm.refresh(id) }
            LazyRow {
                item { TextButton(onClick = { params = true }, enabled = parameters.isNotEmpty()) { Text(stringResource(R.string.params)) } }
                item { TextButton(onClick = { vm.update(id) }) { Text(stringResource(R.string.update)) } }
                item { TextButton(onClick = { vm.rollback(id) }, enabled = module.hasPreviousVersion) { Text(stringResource(R.string.rollback)) } }
                item { TextButton(onClick = { remove = true }) { Text(stringResource(R.string.uninstall)) } }
                item {
                    val position = modules.indexOf(module)
                    GlyphButton("↑", stringResource(R.string.up), position > 0) {
                        val ids = modules.map { it.installId }.toMutableList()
                        ids.add(position - 1, ids.removeAt(position)); vm.reorder(ids)
                    }
                    GlyphButton("↓", stringResource(R.string.down), position < modules.lastIndex) {
                        val ids = modules.map { it.installId }.toMutableList()
                        ids.add(position + 1, ids.removeAt(position)); vm.reorder(ids)
                    }
                }
            }
        }
        if (parameters.isNotEmpty()) item {
            SectionTitle(stringResource(R.string.params))
            parameters.forEach { param ->
                val info = if (param.flag("isSensitive")) {
                    if (param.flag("isSet")) "••••••" else "—"
                } else param.string("value") ?: param.string("defaultValue").orEmpty()
                Secondary("${param.string("title") ?: param.string("name")} · $info")
            }
        }
        items(entries, key = { it.id }) { entry ->
            Card(Modifier.fillMaxWidth()) {
                Row(Modifier.fillMaxWidth().padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(entry.title, Modifier.weight(1f))
                    TextButton(enabled = !module.isDisabled, onClick = { workspace.navigate(MobileRoute.Entry(module, entry)) }) {
                        Text(stringResource(R.string.preview))
                    }
                }
            }
        }
        if (module.capabilities.isNotEmpty()) item { Secondary(module.capabilities.joinToString(" · ")) }
    }
    if (params) ParameterDialog(parameters, { params = false }) { vm.params(id, it) }
    if (remove) AlertDialog(onDismissRequest = { remove = false }, title = { Text(stringResource(R.string.uninstall)) },
        text = { Text(module.title) }, confirmButton = { TextButton(onClick = {
            remove = false; vm.uninstall(id); workspace.back()
        }) { Text(stringResource(R.string.uninstall)) } }, dismissButton = {
            TextButton(onClick = { remove = false }) { Text(stringResource(R.string.cancel)) }
        })
}

@Composable
private fun ParameterDialog(params: List<JsonObject>, close: () -> Unit, save: (Map<String, String>) -> Unit) {
    val changes = remember { mutableStateMapOf<String, String>() }
    AlertDialog(onDismissRequest = close, title = { Text(stringResource(R.string.params)) }, text = {
        Column(Modifier.heightIn(max = 440.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            params.forEach { param ->
                val name = param.string("name") ?: return@forEach
                val isSensitive = param.flag("isSensitive")
                val dependency = param.string("belongTo")
                val value = changes[name] ?: param.string("value").orEmpty()
                OutlinedTextField(value, { changes[name] = it }, label = { Text(param.string("title") ?: name) },
                    placeholder = { if (isSensitive && param.flag("isSet")) Text("••••••") },
                    supportingText = {
                        val text = listOfNotNull(param.string("description"), dependency).joinToString(" · ")
                        if (text.isNotBlank()) Secondary(text)
                    },
                    visualTransformation = if (isSensitive) PasswordVisualTransformation() else VisualTransformation.None,
                    singleLine = true)
            }
        }
    }, confirmButton = { TextButton(onClick = { save(changes.toMap()); close() }) { Text(stringResource(R.string.save)) } },
        dismissButton = { TextButton(onClick = close) { Text(stringResource(R.string.cancel)) } })
}

@Composable
internal fun ModuleEntryScreen(module: RexModule, entry: ModuleEntry) {
    val workspace = LocalWorkspace.current
    val session by workspace.session.state.collectAsState()
    val boards by workspace.board.state.collectAsState()
    val locale = LocalLocale.current
    var params by remember { mutableStateOf(emptyMap<String, String>()) }
    var edit by remember { mutableStateOf(false) }
    var add by remember { mutableStateOf(false) }
    var refresh by remember { mutableIntStateOf(0) }
    val page by produceState(UiState<List<FeedCard>>(loading = true), entry, params, refresh, locale) {
        value = UiState(loading = true)
        value = viewRequest { loadEntry(workspace, module, entry, locale, params) }
    }
    val choices = boards.data?.boards.orEmpty().filter { !it.locked && it.environmentId == session.data?.active?.id }
    val snackbar = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    val noBoard = stringResource(R.string.no_board)
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { add = true }) { Text(stringResource(R.string.add_to_home)) }
            TextButton(enabled = entry.params.isNotEmpty(), onClick = { edit = true }) { Text(stringResource(R.string.params)) }
            GlyphButton("↻", stringResource(R.string.refresh)) { refresh++ }
        }
        LoadFeedback(page) { refresh++ }
        if (page.data.orEmpty().isNotEmpty()) SectionScreen(entry.title, page.data.orEmpty())
        else if (!page.loading && page.error == null) EmptyPanel(stringResource(R.string.no_results))
    }
    if (edit) ParameterDialog(entry.params, { edit = false }) { params = it }
    if (add) {
        if (choices.isEmpty()) LaunchedEffect(Unit) { add = false; snackbar.showSnackbar(noBoard) }
        else AddToBoardDialog(choices, { add = false }) { board, style ->
            val source = buildJsonObject {
                put("kind", "rexscript"); put("installId", module.installId); put("widgetId", module.widgetId)
                put("moduleId", entry.id); entry.function?.let { put("functionName", it) }
                put("params", JsonObject(params.mapValues { JsonPrimitive(it.value) }))
            }
            workspace.board.append(board, BoardSection(UUID.randomUUID().toString(), entry.title, style = style, source = source))
            scope.launch { snackbar.showSnackbar(board.name) }
        }
    }
}

private suspend fun loadEntry(workspace: MobileWorkspace, module: RexModule, entry: ModuleEntry, locale: String,
                              params: Map<String, String> = emptyMap()): List<FeedCard> =
    workspace.core.moduleList(buildJsonObject {
        put("installId", module.installId); put("moduleId", entry.id); put("locale", locale)
        put("params", JsonObject(params.mapValues { JsonPrimitive(it.value) }))
    }).scriptCards(module.installId)

internal suspend fun <T> viewRequest(block: suspend () -> T): UiState<T> = try {
    UiState(data = block())
} catch (error: CancellationException) {
    throw error
} catch (error: Exception) {
    UiState(error = error.asRexError())
}

@Composable
private fun AddToBoardDialog(boards: List<HomeBoard>, close: () -> Unit, add: (HomeBoard, BoardWidgetStyle) -> Unit) {
    var board by remember { mutableStateOf(boards.first()) }
    var style by remember { mutableStateOf(BoardWidgetStyle.FULL_WIDTH_POSTER) }
    AlertDialog(onDismissRequest = close, title = { Text(stringResource(R.string.add_to_home)) }, text = {
        Column {
            ChoiceField(stringResource(R.string.board), boards.map { it to it.name }, board) { board = it }
            ChoiceField(stringResource(R.string.style), BoardWidgetStyle.entries.map { it to stringResource(it.label) }, style) { style = it }
        }
    }, confirmButton = { TextButton(onClick = { add(board, style); close() }) { Text(stringResource(R.string.add)) } },
        dismissButton = { TextButton(onClick = close) { Text(stringResource(R.string.cancel)) } })
}

@Composable
internal fun SearchScreen(environment: ViewingEnvironment?, catalogs: List<CatalogView>) {
    val workspace = LocalWorkspace.current
    val vm = workspace.search
    val state by vm.state.collectAsState()
    val history by vm.history.collectAsState()
    val modules by workspace.modules.state.collectAsState()
    val boards by workspace.board.state.collectAsState()
    val moduleList = modules.data?.modules.orEmpty()
    val standardModules = moduleList.filter { !it.isDisabled && it.widgetId != "rex.nlsearch" && it.canSearch() }
    val aiModule = moduleList.any { !it.isDisabled && it.widgetId == "rex.nlsearch" }
    val ai = workspace.searchAi
    var term by rememberSaveable { mutableStateOf("") }
    var submitted by rememberSaveable { mutableStateOf("") }
    var selection by remember { mutableStateOf(SearchSelection()) }
    var draft by remember { mutableStateOf<SearchDraft?>(null) }
    var editingSources by remember { mutableStateOf(false) }
    var saveToBoard by remember { mutableStateOf(false) }
    var weekly by rememberSaveable { mutableStateOf(false) }
    val locale = LocalLocale.current
    val focus = LocalFocusManager.current
    val snackbar = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    val id = environment?.id
    val cleared = stringResource(R.string.history_cleared)
    val undo = stringResource(R.string.undo)
    val allIds = catalogs.map { it.id } + standardModules.map { it.installId }
    fun submit(query: String = term, useAi: Boolean = ai, useSelection: SearchSelection = selection) {
        if (id == null || query.isBlank()) return
        focus.clearFocus()
        submitted = query.trim()
        vm.search(id, query, useAi, useSelection, catalogs, moduleList, locale)
    }
    fun mode(value: Boolean) {
        if (ai == value) return
        workspace.searchAi = value
        vm.cancel()
        submitted = ""
    }
    val results = state.data?.takeIf { it.term == submitted && it.ai == ai }
    val activeSelection = selection.sources ?: allIds.toSet()
    val currentError = state.error.takeIf { submitted.isNotEmpty() }
    val boardChoices = boards.data?.boards.orEmpty().filter { !it.locked && it.environmentId == id }
    val trends by produceState(emptyList<FeedCard>(), catalogs, weekly, ai, submitted, locale) {
        if (ai || submitted.isNotEmpty()) return@produceState
        val catalog = catalogs.firstOrNull { it.authState == "ok" } ?: return@produceState
        value = viewRequest {
            val items = if (weekly) workspace.core.items(catalog.id, buildJsonObject {
                put("limit", 12); put("recursive", true)
                put("sortBy", buildJsonArray { add("CommunityRating") }); put("sortOrder", "Descending")
                put("includeItemTypes", buildJsonArray { add("Movie"); add("Series") })
            }).items else workspace.core.latest(catalog.id, null, 12u)
            items.map { it.toCard() }
        }.data.orEmpty()
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(14.dp)) {
        item {
            SingleChoiceSegmentedButtonRow {
                SegmentedButton(!ai, { mode(false) }, SegmentedButtonDefaults.itemShape(0, 2)) { Text(stringResource(R.string.standard_search)) }
                SegmentedButton(ai, { mode(true) }, SegmentedButtonDefaults.itemShape(1, 2)) { Text(stringResource(R.string.ai_search)) }
            }
            Row(Modifier.widthIn(max = 640.dp).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(term, {
                    term = it
                    if (it.isBlank()) { submitted = ""; vm.cancel() }
                }, Modifier.weight(1f), label = { Text(stringResource(R.string.search)) },
                    singleLine = true, keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(onSearch = { submit() }), trailingIcon = {
                        if (term.isNotBlank()) GlyphButton("×", stringResource(R.string.clear_text)) { term = ""; submitted = ""; vm.cancel() }
                    })
                IconButton(onClick = { submit() }, enabled = term.isNotBlank() && (!ai || aiModule)) {
                    Icon(RexIcons.Search, stringResource(R.string.search))
                }
            }
            if (!ai) Row {
                TextButton(onClick = { editingSources = true; draft = SearchDraft(selection) }) {
                    Text(stringResource(R.string.source) + " (${activeSelection.size})")
                }
                TextButton(onClick = { editingSources = false; draft = SearchDraft(selection) }) {
                    Text(stringResource(R.string.filters) + " (${selection.filters.size})")
                }
                TextButton(onClick = { saveToBoard = true }, enabled = !term.isBlank() || selection.filters.isNotEmpty()) {
                    Text(stringResource(R.string.save_search))
                }
            }
            if (!ai && activeSelection.isEmpty()) InlineNotice(stringResource(R.string.no_sources))
            if (state.loading && submitted.isNotEmpty()) Row(verticalAlignment = Alignment.CenterVertically) {
                LinearProgressIndicator(Modifier.weight(1f))
                TextButton(onClick = vm::cancel) { Text(stringResource(R.string.cancel)) }
            }
            currentError?.let { InlineNotice(it.message, { submit() }) }
        }
        if (ai && !aiModule) item {
            InlineNotice(stringResource(R.string.ai_unavailable), { workspace.navigate(MobileRoute.Modules) })
            TextButton(onClick = { mode(false) }) { Text(stringResource(R.string.standard_search)) }
        }
        if (results == null && !state.loading && submitted.isEmpty()) {
            if (ai && aiModule) {
                item { SectionTitle(stringResource(R.string.ai_examples)) }
                items(listOf(R.string.ai_prompt_1, R.string.ai_prompt_2, R.string.ai_prompt_3,
                    R.string.ai_prompt_4, R.string.ai_prompt_5, R.string.ai_prompt_6)) { example ->
                    val text = stringResource(example)
                    OutlinedButton(onClick = { term = text; submit(text) }) { Text(text) }
                }
            }
            if (!ai && !history.data.isNullOrEmpty()) item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    SectionTitle(stringResource(R.string.history), Modifier.weight(1f))
                    TextButton(onClick = {
                        val entries = history.data.orEmpty()
                        if (id != null) scope.launch {
                            vm.forget(id)
                            if (snackbar.showSnackbar(cleared, undo, duration = SnackbarDuration.Short) == SnackbarResult.ActionPerformed) {
                                vm.restoreHistory(id, entries)
                            }
                        }
                    }) { Text(stringResource(R.string.clear)) }
                }
                LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(history.data.orEmpty()) { entry ->
                        val query = entry.string("query").orEmpty()
                        InputChip(selected = false, onClick = { term = query; submit(query) }, label = { Text(query) },
                            trailingIcon = { if (id != null) Text("×", Modifier.clickable {
                                entry.string("id")?.let { vm.forget(id, it) }
                            }.padding(4.dp)) })
                    }
                }
            }
            if (!ai && workspace.recent.isNotEmpty()) item {
                SectionTitle(stringResource(R.string.recently_opened))
                LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    items(workspace.recent.take(12)) { card ->
                        if (card.person != null) PersonTile(card, 84.dp) { workspace.open(card) }
                        else PosterTile(card, Modifier.width(96.dp)) { workspace.open(card) }
                    }
                }
            }
            if (!ai && catalogs.isNotEmpty()) item {
                SectionTitle(stringResource(R.string.trending))
                SingleChoiceSegmentedButtonRow {
                    SegmentedButton(!weekly, { weekly = false }, SegmentedButtonDefaults.itemShape(0, 2)) {
                        Text(stringResource(R.string.recently_added))
                    }
                    SegmentedButton(weekly, { weekly = true }, SegmentedButtonDefaults.itemShape(1, 2)) {
                        Text(stringResource(R.string.highest_rated))
                    }
                }
                LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    items(trends) { card -> PosterTile(card, Modifier.width(96.dp)) { workspace.open(card) } }
                }
            }
        }
        results?.groups?.forEach { group ->
            item {
                SectionTitle(group.name)
                val result = group.result
                LoadFeedback(result) { submit() }
                if (ai && result.error != null) TextButton(onClick = {
                    workspace.searchAi = false; submit(term, false)
                }) { Text(stringResource(R.string.ai_fallback)) }
                if (result.data?.fromCache == true) InlineNotice(stringResource(R.string.offline), { submit() })
                val cards = result.data?.cards.orEmpty()
                if (cards.isEmpty() && result.error == null) Secondary(stringResource(R.string.no_results))
                val groups = if (ai) mapOf("" to cards) else cards.groupBy { it.localizedSubtitle().orEmpty() }
                groups.forEach { (name, items) ->
                    if (name.isNotBlank()) Secondary(name, Modifier.padding(top = 8.dp))
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        items(items) { card ->
                            Column(Modifier.width(118.dp)) {
                                PosterTile(card, Modifier.fillMaxWidth()) { workspace.open(card) }
                                if (ai) card.script?.reason?.let { Secondary(it, maxLines = 1) }
                            }
                        }
                    }
                }
            }
        }
        if (results?.groups?.isEmpty() == true && results.term.isNotEmpty()) item { EmptyPanel(stringResource(R.string.no_results)) }
    }
    val shown = draft
    if (shown != null) SearchFilterSheet(shown, editingSources, catalogs, standardModules, { draft = it }, { draft = null }) {
        selection = it
        draft = null
        vm.cancel()
        if (submitted.isNotEmpty()) submit(term, ai, it)
    }
    if (saveToBoard && boardChoices.isNotEmpty()) AddToBoardDialog(boardChoices, { saveToBoard = false }) { board, style ->
        val name = term.trim().ifBlank { "Search" }
        val source = buildJsonObject {
            put("kind", "savedFilter"); put("filterId", UUID.randomUUID().toString()); put("label", name)
            put("query", buildJsonObject {
                selection.filters.forEach { (key, value) -> put(key, value) }
                term.trim().takeIf { it.isNotEmpty() }?.let { put("keyword", it) }
                selection.sources?.let { put("sourceIds", JsonArray(it.map(::JsonPrimitive))) }
            })
        }
        workspace.board.append(board, BoardSection(UUID.randomUUID().toString(), name, style = style, source = source))
    }
    if (saveToBoard && boardChoices.isEmpty()) {
        val message = stringResource(R.string.no_board)
        LaunchedEffect(Unit) { saveToBoard = false; snackbar.showSnackbar(message) }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SearchFilterSheet(draft: SearchDraft, sources: Boolean, catalogs: List<CatalogView>, modules: List<RexModule>,
                              update: (SearchDraft) -> Unit, close: () -> Unit, apply: (SearchSelection) -> Unit) {
    val options = (catalogs.map { it.id to it.name } + modules.map { it.installId to it.title }).toMap()
    val selected = draft.value.sources ?: options.keys
    ModalBottomSheet(onDismissRequest = close) {
        Column(Modifier.fillMaxWidth().heightIn(max = 540.dp).verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)) {
            SectionTitle(stringResource(if (sources) R.string.source else R.string.filters))
            if (sources) {
                Row {
                    TextButton(onClick = { update(draft.copy(value = draft.value.copy(sources = null))) }) { Text(stringResource(R.string.select_all)) }
                    TextButton(onClick = { update(draft.copy(value = draft.value.copy(sources = emptySet()))) }) { Text(stringResource(R.string.deselect_all)) }
                }
                listOf(R.string.libraries to catalogs.map { it.id }, R.string.official to modules.filter { it.origin() == "official" }.map { it.installId },
                    R.string.modules to modules.filter { it.origin() != "official" }.map { it.installId }).forEach { (label, ids) ->
                    if (ids.isNotEmpty()) SectionTitle(stringResource(label))
                    ids.forEach { id -> Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(id in selected, { checked -> update(draft.copy(value = draft.value.copy(
                            sources = if (checked) selected + id else selected - id))) })
                        Text(options[id].orEmpty())
                    } }
                }
            } else {
                val fields = listOf("mediaType" to R.string.media_type, "yearFrom" to R.string.year_from, "yearTo" to R.string.year_to,
                    "region" to R.string.region, "language" to R.string.language, "genres" to R.string.genre, "studio" to R.string.platform,
                    "sortBy" to R.string.sort, "customId" to R.string.custom_id)
                fields.forEach { (key, label) ->
                    val filters = draft.value.filters
                    val existing = if (key == "genres") (filters[key] as? JsonArray)?.joinToString(",") { (it as JsonPrimitive).content }
                        else filters.string(key)
                    OutlinedTextField(existing.orEmpty(), { value ->
                        val field: JsonElement = when (key) {
                            "genres" -> JsonArray(value.split(',').map { JsonPrimitive(it) })
                            "yearFrom", "yearTo" -> value.toIntOrNull()?.let(::JsonPrimitive) ?: JsonPrimitive(value)
                            else -> JsonPrimitive(value)
                        }
                        update(draft.copy(value = draft.value.copy(filters = JsonObject(
                            if (value.isBlank()) filters - key else filters + (key to field)))))
                    }, label = { Text(stringResource(label)) }, modifier = Modifier.fillMaxWidth(), singleLine = true)
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton(onClick = { update(draft.reset()) }) { Text(stringResource(R.string.reset)) }
                TextButton(onClick = close) { Text(stringResource(R.string.cancel)) }
                Button(onClick = { apply(draft.apply()) }) { Text(stringResource(R.string.apply)) }
            }
        }
    }
}
