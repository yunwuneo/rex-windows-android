package com.rex.android.feature.mobile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.core.network.SmbDirectoryEntry
import com.rex.android.core.network.documentUri
import com.rex.android.core.player.PlaybackMediaRequest
import com.rex.android.feature.shared.*
import java.time.LocalDate
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

@Composable
internal fun WatchingScreen(environment: ViewingEnvironment?, tab: WatchingPage, visible: List<WatchingPage>) {
    val workspace = LocalWorkspace.current
    val vm = workspace.watching
    val state by vm.state.collectAsState()
    val play = LocalPlay.current
    val id = environment?.id
    val feed = state.data?.takeIf { it.environment == id && it.page == tab }
    val scriptRecords by workspace.scriptWatch.records.collectAsState()
    val scriptFlag = when (tab) {
        WatchingPage.WATCHLIST -> UserMediaFlag.WATCHLIST
        WatchingPage.FAVORITES -> UserMediaFlag.FAVORITE
        else -> null
    }
    val cards = feed?.cards.orEmpty() + scriptRecords[id].orEmpty().filter { scriptFlag in it.flags }.map { it.card }
    val columns = LocalBand.current.ordinal + 2
    var day by rememberSaveable { mutableStateOf<String?>(null) }
    var remove by remember { mutableStateOf<Pair<String, () -> Unit>?>(null) }
    LaunchedEffect(id, tab) { if (id != null) vm.refresh(id, tab) }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            if (LocalBand.current != WindowBand.EXPANDED) {
                val tabs = WatchingPage.entries.filter { it in visible || it == tab }
                ScrollableTabRow(tabs.indexOf(tab), edgePadding = 0.dp) {
                    tabs.forEach { page ->
                        Tab(page == tab, onClick = { workspace.landing(Destination.WATCH, page) },
                            text = { Text(stringResource(page.title)) })
                    }
                }
            } else ScreenTitle(stringResource(tab.title))
            LoadFeedback(state) { if (id != null) vm.refresh(id, tab) }
            feed?.errors?.forEach { InlineNotice("${it.source} · ${it.message}", { if (id != null) vm.refresh(id, tab) }) }
            if (feed?.fromCache == true) InlineNotice(stringResource(R.string.offline))
        }
        when (tab) {
            WatchingPage.CALENDAR -> {
                val days = (listOf(LocalDate.now().toString()) + cards.mapNotNull { it.item?.premiereDate?.take(10) }).distinct().sorted()
                if (days.isNotEmpty()) item {
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        items(days) { date ->
                            val active = date == (day ?: days.first())
                            Column(Modifier.clickable { day = date }.padding(6.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                                Text(date, style = LocalRexTypography.current.caption.tabular())
                                if (active) DayUnderline()
                            }
                        }
                    }
                }
                items(cards.filter { it.item?.premiereDate?.take(10) == (day ?: days.firstOrNull()) }.ifEmpty {
                    if (day == null) cards else emptyList()
                }) { EpisodeRow(it) { workspace.open(it) } }
                val reminders = feed?.reminders.orEmpty().filter { it.status == "pending" }
                if (reminders.isNotEmpty()) item { SectionTitle(stringResource(R.string.reminders)) }
                items(reminders) { reminder ->
                    ListItem(headlineContent = { Text(reminder.seriesTitle) }, supportingContent = { Secondary(reminder.triggerKind) },
                        trailingContent = { if (id != null) TextButton(onClick = { vm.dismissReminder(id, reminder.id) }) {
                            Text(stringResource(R.string.dismiss))
                        } })
                }
            }
            WatchingPage.SUBSCRIPTIONS -> items(feed?.subscriptions.orEmpty()) { subscription ->
                ListItem(headlineContent = { Text(subscription.title) },
                    supportingContent = { Secondary(listOfNotNull(subscription.nextAirDate, subscription.status).joinToString(" · ")) },
                    leadingContent = { CoverImage(subscription.posterUrl, Modifier.size(44.dp, 66.dp)) },
                    trailingContent = { if (id != null) GlyphButton("×", stringResource(R.string.remove)) {
                        remove = subscription.title to { vm.removeSubscription(id, subscription.id) }
                    } }, modifier = Modifier.clickable {
                        val catalog = subscription.catalogId
                        if (catalog != null) workspace.navigate(MobileRoute.Detail(FeedCard(subscription.title, subscription.posterUrl,
                            item = MediaItem(subscription.externalId, catalog, subscription.title, "Series", true, genres = emptyList(),
                                studios = emptyList(), images = ItemImages(subscription.posterUrl), mediaSources = emptyList(),
                                people = emptyList(), chapters = emptyList()))))
                    })
            }
            WatchingPage.DOWNLOADS -> items(feed?.downloads.orEmpty()) { download ->
                ListItem(headlineContent = { Text(download.title) },
                    supportingContent = {
                        Column {
                            Secondary(download.errorMessage ?: download.status)
                            if (download.totalBytes.raw > 0uL) LinearProgressIndicator(progress = {
                                (download.downloadedBytes.raw.toDouble() / download.totalBytes.raw.toDouble()).toFloat().coerceIn(0f, 1f)
                            })
                        }
                    }, leadingContent = { CoverImage(download.posterUrl, Modifier.size(44.dp, 66.dp)) },
                    trailingContent = { if (id != null) GlyphButton("×", stringResource(R.string.remove)) {
                        remove = download.title to { vm.removeDownload(id, download.id) }
                    } })
            }
            WatchingPage.RESUME -> items(cards) { card ->
                EpisodeRow(card, card.episodeCardSubtitle() ?: card.meta()) {
                    card.item?.let { play.catalog(it, null, false, emptyList()) } ?: workspace.open(card)
                }
            }
            WatchingPage.WATCHLIST, WatchingPage.FAVORITES -> {
                items(cards.chunked(columns)) { row -> Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    row.forEach { card -> PosterTile(card, Modifier.weight(1f)) { workspace.open(card) } }
                    repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                } }
            }
        }
        if (!state.loading && cards.isEmpty() && feed?.subscriptions.isNullOrEmpty() &&
            feed?.downloads.isNullOrEmpty() && feed?.reminders.isNullOrEmpty()) item { EmptyPanel(stringResource(R.string.no_watch)) }
    }
    remove?.let { (title, action) -> AlertDialog(onDismissRequest = { remove = null },
        title = { Text(stringResource(R.string.delete_record)) }, text = { Text(title) },
        confirmButton = { TextButton(onClick = { remove = null; action() }) { Text(stringResource(R.string.remove)) } },
        dismissButton = { TextButton(onClick = { remove = null }) { Text(stringResource(R.string.cancel)) } }) }
}

@Composable
private fun DayUnderline() {
    val accent = LocalRexColors.current.accent
    Canvas(Modifier.size(44.dp, 8.dp).testTag("rex_day_underline")) {
        val line = Path().apply {
            moveTo(size.width * .03f, size.height * .73f)
            cubicTo(size.width * .27f, size.height * .44f, size.width * .63f, size.height * .27f, size.width * .97f, size.height * .54f)
        }
        drawPath(line, accent, style = Stroke(2.dp.toPx(), cap = androidx.compose.ui.graphics.StrokeCap.Round))
        drawLine(accent.copy(alpha = .5f), Offset(size.width * .52f, size.height * .75f),
            Offset(size.width * .88f, size.height * .8f), 1.dp.toPx(), cap = androidx.compose.ui.graphics.StrokeCap.Round)
    }
}

@Composable
internal fun LibrariesScreen() {
    val workspace = LocalWorkspace.current
    val playback = LocalPlay.current
    val vm = workspace.libraries
    val state by vm.state.collectAsState()
    var catalogEditor by remember { mutableStateOf(false) }
    var shareEditor by remember { mutableStateOf(false) }
    var catalog by remember { mutableStateOf<CatalogView?>(null) }
    var share by remember { mutableStateOf<SmbShare?>(null) }
    var logout by remember { mutableStateOf<CatalogView?>(null) }
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    val ok = stringResource(R.string.connection_ok)
    LaunchedEffect(Unit) { vm.refresh() }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            LoadFeedback(state) { vm.refresh() }
            Row(verticalAlignment = Alignment.CenterVertically) {
                SectionTitle(stringResource(R.string.drivemby), Modifier.weight(1f))
                Button(onClick = { catalog = null; catalogEditor = true }) { Text(stringResource(R.string.connect)) }
            }
        }
        items(state.data?.catalogs.orEmpty(), key = { it.id }) { entry ->
            val authenticated = entry.isConnected
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(12.dp)) {
                    ListItem(headlineContent = { Text(entry.name) }, supportingContent = { Secondary(entry.serverUrl) },
                        leadingContent = { Icon(RexIcons.Library, null) }, modifier = Modifier.clickable {
                            if (authenticated) workspace.navigate(MobileRoute.Catalog(entry))
                            else { catalog = entry; catalogEditor = true }
                        })
                    if (authenticated) Secondary(entry.connectionStatusText(), Modifier.padding(horizontal = 16.dp))
                    else InlineNotice(entry.connectionStatusText(), { catalog = entry; catalogEditor = true })
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(onClick = { catalog = entry; catalogEditor = true }) {
                            Text(stringResource(if (authenticated) R.string.edit else R.string.relogin))
                        }
                        if (entry.hasToken) TextButton(onClick = { logout = entry }) { Text(stringResource(R.string.logout)) }
                    }
                }
            }
        }
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                SectionTitle(stringResource(R.string.smb), Modifier.weight(1f))
                Button(onClick = { share = null; shareEditor = true }) { Text(stringResource(R.string.add_share)) }
            }
        }
        items(state.data?.shares.orEmpty(), key = { it.id }) { entry ->
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(12.dp)) {
                    ListItem(headlineContent = { Text(entry.name) }, supportingContent = { Secondary("${entry.host}/${entry.share}") },
                        leadingContent = { Icon(RexIcons.Library, null) }, modifier = Modifier.clickable { workspace.navigate(MobileRoute.Raw(entry)) })
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        TextButton(onClick = { workspace.navigate(MobileRoute.Raw(entry)) }) { Text(stringResource(R.string.raw_files)) }
                        TextButton(onClick = { share = entry; shareEditor = true }) { Text(stringResource(R.string.edit)) }
                        TextButton(onClick = { scope.launch {
                            val result = viewRequest { workspace.raw.test(entry) }
                            snackbar.showSnackbar(result.error?.message ?: ok)
                        } }) { Text(stringResource(R.string.test_connection)) }
                    }
                }
            }
        }
        if (!state.loading && state.data?.catalogs.isNullOrEmpty() && state.data?.shares.isNullOrEmpty()) item {
            EmptyPanel(stringResource(R.string.no_catalog), stringResource(R.string.empty_library))
        }
        item { OutlinedButton(onClick = playback.openDocument) { Text(stringResource(R.string.open_video)) } }
    }
    if (catalogEditor) CatalogDialog(catalog) { catalogEditor = false }
    if (shareEditor) ShareDialog(share) { shareEditor = false }
    logout?.let { entry -> AlertDialog(onDismissRequest = { logout = null }, title = { Text(stringResource(R.string.logout)) },
        text = { Text(entry.name) }, confirmButton = {
            TextButton(onClick = { logout = null; vm.logout(entry.id) }) { Text(stringResource(R.string.logout)) }
        }, dismissButton = { TextButton(onClick = { logout = null }) { Text(stringResource(R.string.cancel)) } }) }
}

@Composable
private fun CatalogDialog(catalog: CatalogView?, close: () -> Unit) {
    val vm = LocalWorkspace.current.libraries
    val scope = rememberCoroutineScope()
    val ok = stringResource(R.string.connection_ok)
    var name by remember { mutableStateOf(catalog?.name ?: DEFAULT_DRIVEMBY_NAME) }
    var address by remember { mutableStateOf(catalog?.serverUrl ?: DEFAULT_DRIVEMBY_URL) }
    var user by remember { mutableStateOf(catalog?.userName.orEmpty()) }
    var password by remember { mutableStateOf("") }
    var allowHttp by remember { mutableStateOf(catalog?.allowHttp ?: false) }
    var strm by remember { mutableStateOf(catalog?.preferOriginalStrm ?: false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val needsLogin = catalog == null || !catalog.isConnected ||
        password.isNotBlank() || address.trim() != catalog.serverUrl || user.trim() != catalog.userName.orEmpty() || allowHttp != catalog.allowHttp
    fun addressFields() = buildJsonObject { put("serverUrl", address.trim()); put("allowHttp", allowHttp) }
    AlertDialog(onDismissRequest = { if (!busy) close() }, title = { Text(stringResource(if (catalog == null) R.string.connect else R.string.edit)) },
        text = {
            Column(Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                OutlinedTextField(name, { name = it }, label = { Text(stringResource(R.string.name)) }, singleLine = true)
                OutlinedTextField(address, { address = it }, label = { Text(stringResource(R.string.server)) }, singleLine = true)
                OutlinedTextField(user, { user = it }, label = { Text(stringResource(R.string.username)) }, singleLine = true)
                OutlinedTextField(password, { password = it }, label = { Text(stringResource(R.string.password)) },
                    visualTransformation = PasswordVisualTransformation(), singleLine = true)
                SettingSwitch(stringResource(R.string.allow_http), allowHttp) { allowHttp = it }
                Secondary(catalogTlsHelp())
                SettingSwitch(stringResource(R.string.prefer_strm), strm) { strm = it }
                TextButton(enabled = address.isNotBlank() && !busy, onClick = {
                    busy = true
                    scope.launch {
                        val result = viewRequest { vm.probe(addressFields()) }
                        error = result.error?.message ?: ok
                        busy = false
                    }
                }) { Text(stringResource(R.string.test_connection)) }
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                error?.let { if (it == ok) Secondary(it) else InlineNotice(it) }
            }
        }, confirmButton = { TextButton(enabled = !busy && address.isNotBlank() && (!needsLogin || user.isNotBlank() && password.isNotBlank()),
            onClick = {
                busy = true
                scope.launch {
                    val result = viewRequest {
                        if (needsLogin) vm.login(buildJsonObject {
                            addressFields().forEach { (key, value) -> put(key, value) }
                            catalog?.let { put("catalogId", it.id) }
                            put("name", name.trim()); put("email", user.trim()); put("password", password)
                            put("preferOriginalStrm", strm)
                        }) else vm.edit(buildJsonObject {
                            put("catalogId", requireNotNull(catalog).id); put("name", name.trim()); put("preferOriginalStrm", strm)
                        })
                    }
                    busy = false
                    error = result.error?.message
                    if (result.data != null) close()
                }
            }) { Text(stringResource(if (needsLogin) R.string.connect else R.string.save)) } }, dismissButton = {
            TextButton(onClick = close, enabled = !busy) { Text(stringResource(R.string.cancel)) }
        })
}

@Composable
private fun ShareDialog(existing: SmbShare?, close: () -> Unit) {
    val workspace = LocalWorkspace.current
    val scope = rememberCoroutineScope()
    val ok = stringResource(R.string.connection_ok)
    var current by remember { mutableStateOf(existing) }
    var name by remember { mutableStateOf(existing?.name.orEmpty()) }
    var host by remember { mutableStateOf(existing?.host.orEmpty()) }
    var port by remember { mutableStateOf(existing?.port?.toString() ?: "445") }
    var share by remember { mutableStateOf(existing?.share.orEmpty()) }
    var root by remember { mutableStateOf(existing?.rootPath.orEmpty()) }
    var user by remember { mutableStateOf(existing?.userName.orEmpty()) }
    var domain by remember { mutableStateOf(existing?.domain.orEmpty()) }
    var password by remember { mutableStateOf("") }
    var guest by remember { mutableStateOf(existing?.authMode != "password") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val valid = name.isNotBlank() && host.isNotBlank() && share.isNotBlank() && port.toIntOrNull() in 1..65535 &&
        (guest || user.isNotBlank())
    fun save(test: Boolean) {
        busy = true
        scope.launch {
            val result = viewRequest {
                val saved = workspace.libraries.saveShare(buildJsonObject {
                    current?.let { put("id", it.id); put("expectedRev", it.rev) }
                    put("name", name.trim()); put("host", host.trim()); put("port", port.toInt())
                    put("share", share.trim()); put("rootPath", root.trim()); put("authMode", if (guest) "guest" else "password")
                    if (!guest) {
                        put("userName", user.trim()); put("domain", domain.trim())
                        password.takeIf { it.isNotEmpty() }?.let { put("password", it) }
                    }
                })
                current = saved
                if (test) workspace.raw.test(saved)
                saved
            }
            busy = false
            error = result.error?.message ?: ok
            if (!test && result.data != null) close()
        }
    }
    AlertDialog(onDismissRequest = { if (!busy) close() }, title = { Text(stringResource(if (existing == null) R.string.add_share else R.string.edit)) },
        text = {
            Column(Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                OutlinedTextField(name, { name = it }, label = { Text(stringResource(R.string.name)) }, singleLine = true)
                OutlinedTextField(host, { host = it }, label = { Text(stringResource(R.string.host)) }, singleLine = true)
                OutlinedTextField(port, { port = it }, label = { Text(stringResource(R.string.port)) }, singleLine = true)
                OutlinedTextField(share, { share = it }, label = { Text(stringResource(R.string.share)) }, singleLine = true)
                OutlinedTextField(root, { root = it }, label = { Text(stringResource(R.string.root_path)) }, singleLine = true)
                SettingSwitch(stringResource(R.string.guest), guest) { guest = it }
                if (!guest) {
                    OutlinedTextField(user, { user = it }, label = { Text(stringResource(R.string.username)) }, singleLine = true)
                    OutlinedTextField(domain, { domain = it }, label = { Text(stringResource(R.string.domain)) }, singleLine = true)
                    OutlinedTextField(password, { password = it }, label = { Text(stringResource(R.string.password)) },
                        visualTransformation = PasswordVisualTransformation(), singleLine = true)
                }
                TextButton(onClick = { save(true) }, enabled = !busy && valid) { Text(stringResource(R.string.save_and_test)) }
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                error?.let { if (it == ok) Secondary(it) else InlineNotice(it) }
            }
        }, confirmButton = { TextButton(onClick = { save(false) }, enabled = !busy && valid) { Text(stringResource(R.string.save)) } },
        dismissButton = { TextButton(onClick = close, enabled = !busy) { Text(stringResource(R.string.cancel)) } })
}

@Composable
internal fun CatalogScreen(catalog: CatalogView, parent: MediaItem?) {
    val workspace = LocalWorkspace.current
    val vm = workspace.catalog
    val state by vm.state.collectAsState()
    var sort by rememberSaveable { mutableStateOf("SortName") }
    var type by rememberSaveable { mutableStateOf<String?>(null) }
    var keyword by rememberSaveable { mutableStateOf("") }
    var applied by rememberSaveable { mutableStateOf("") }
    var descending by rememberSaveable { mutableStateOf(false) }
    var offset by rememberSaveable { mutableIntStateOf(0) }
    fun load() = vm.items(catalog.id, parent?.id, sort, type, applied, descending, offset)
    LaunchedEffect(catalog.id, parent?.id, sort, type, applied, descending, offset) { load() }
    val columns = LocalBand.current.ordinal + 2
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                OutlinedTextField(keyword, { keyword = it }, Modifier.weight(1f), singleLine = true,
                    label = { Text(stringResource(R.string.search)) })
                IconButton(onClick = { applied = keyword.trim(); offset = 0 }) { Icon(RexIcons.Search, stringResource(R.string.search)) }
            }
            LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                item { ChoiceField(stringResource(R.string.sort), listOf("SortName" to stringResource(R.string.sort_name),
                    "DateCreated" to stringResource(R.string.sort_date)), sort) { sort = it; offset = 0 } }
                item { ChoiceField(stringResource(R.string.media_type), listOf(null to stringResource(R.string.all),
                    "Movie" to stringResource(R.string.movies), "Series" to stringResource(R.string.series)), type) { type = it; offset = 0 } }
                item { FilterChip(descending, { descending = !descending; offset = 0 },
                    label = { Text(stringResource(if (descending) R.string.descending else R.string.ascending)) }) }
            }
            LoadFeedback(state, ::load)
            if (state.data?.fromCache == true) InlineNotice(stringResource(R.string.offline), ::load)
        }
        val items = state.data?.items.orEmpty()
        val (folders, titles) = items.partition { it.isCollectionFolder }
        for ((entries, columnCount) in listOf(folders to columns.coerceAtMost(3), titles to columns)) {
            items(entries.chunked(columnCount)) { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    row.forEach { item ->
                        val card = item.toCard()
                        PosterTile(card, Modifier.weight(1f)) {
                            if (item.isFolder && !item.itemType.equals("Series", true)) {
                                workspace.navigate(MobileRoute.Catalog(catalog, item))
                            } else workspace.open(card)
                        }
                    }
                    repeat(columnCount - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
        if (items.isEmpty() && !state.loading) item { EmptyPanel(stringResource(R.string.no_results)) }
        if (offset > 0 || (state.data?.totalRecordCount ?: 0) > offset + items.size) item {
            Row {
                TextButton(enabled = offset > 0, onClick = { offset = (offset - 100).coerceAtLeast(0) }) { Text(stringResource(R.string.previous)) }
                TextButton(enabled = (state.data?.totalRecordCount ?: 0) > offset + items.size, onClick = { offset += 100 }) {
                    Text(stringResource(R.string.next))
                }
            }
        }
    }
}

@Composable
internal fun RawFilesScreen(share: SmbShare) {
    val workspace = LocalWorkspace.current
    val playback = LocalPlay.current
    val vm = workspace.raw
    val state by vm.state.collectAsState()
    var path by remember { mutableStateOf(emptyList<String>()) }
    var grid by rememberSaveable { mutableStateOf(false) }
    var sort by rememberSaveable { mutableStateOf("name") }
    var filter by rememberSaveable { mutableStateOf<String?>(null) }
    var offset by rememberSaveable { mutableIntStateOf(0) }
    fun load() = vm.files(share, path, sort, filter, offset)
    LaunchedEffect(share.id, path, sort, filter, offset) { load() }
    fun open(entry: SmbDirectoryEntry) {
        val segments = path + entry.name
        if (entry.directory) { path = segments; offset = 0 }
        else if (entry.playable) {
            playback.request(PlaybackMediaRequest(share.documentUri(segments), "smb:${share.id}:${segments.joinToString("/")}"),
                entry.name)
        }
    }
    val directory = state.data?.takeIf { it.shareId == share.id && it.path == path }
    val rows = directory?.entries.orEmpty()
    val columns = LocalBand.current.ordinal + 2
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item {
            ScreenTitle(stringResource(R.string.raw_files))
            LazyRow(verticalAlignment = Alignment.CenterVertically) {
                item { TextButton(onClick = { path = emptyList(); offset = 0 }) { Text(share.name) } }
                items(path.withIndex().toList()) { (index, name) ->
                    TextButton(onClick = { path = path.take(index + 1); offset = 0 }) { Text("› $name") }
                }
            }
            LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                item { ChoiceField(stringResource(R.string.sort), listOf("name" to stringResource(R.string.sort_name),
                    "modified" to stringResource(R.string.sort_date), "size" to stringResource(R.string.sort_size)), sort) { sort = it; offset = 0 } }
                item { ChoiceField(stringResource(R.string.filters), listOf(null to stringResource(R.string.all),
                    "video" to stringResource(R.string.videos), "directory" to stringResource(R.string.folders)), filter) {
                    filter = it; offset = 0
                } }
                item { FilterChip(grid, { grid = !grid }, label = { Text(stringResource(if (grid) R.string.thumbnail_grid else R.string.list_view)) }) }
            }
            LoadFeedback(state, ::load)
        }
        if (grid) {
            items(rows.chunked(columns)) { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    row.forEach { entry -> Card(Modifier.weight(1f).clickable { open(entry) }) {
                        Column(Modifier.padding(12.dp)) {
                            Icon(if (entry.directory) RexIcons.Library else RexIcons.Play, null, Modifier.size(40.dp))
                            Text(entry.name, maxLines = 2)
                        }
                    } }
                    repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        } else items(rows) { entry ->
            ListItem(headlineContent = { Text(entry.name) },
                leadingContent = { Icon(if (entry.directory) RexIcons.Library else RexIcons.Play, null) },
                supportingContent = { if (!entry.directory) Secondary("${entry.size / 1024} KiB") },
                modifier = Modifier.clickable(enabled = entry.directory || entry.playable) { open(entry) })
        }
        if (rows.isEmpty() && !state.loading) item { EmptyPanel(stringResource(R.string.empty)) }
        val total = directory?.totalCount ?: 0
        if (offset > 0 || total > offset + rows.size) item {
            Row {
                TextButton(enabled = offset > 0, onClick = { offset = (offset - 100).coerceAtLeast(0) }) { Text(stringResource(R.string.previous)) }
                TextButton(enabled = total > offset + rows.size, onClick = { offset += 100 }) { Text(stringResource(R.string.next)) }
            }
        }
    }
}
