package com.rex.android.feature.tv

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.LocalRexColors
import com.rex.android.core.designsystem.LocalRexShapes
import com.rex.android.core.designsystem.rexOverlaySurface
import com.rex.android.core.model.*
import com.rex.android.core.network.documentUri
import com.rex.android.core.player.PlaybackMediaRequest
import com.rex.android.feature.shared.*
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.launch
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private val WatchingPage.tvTitle get() = when (this) {
    WatchingPage.RESUME -> R.string.tv_resume_tab
    WatchingPage.CALENDAR -> R.string.tv_calendar
    WatchingPage.WATCHLIST -> R.string.tv_watchlist
    WatchingPage.FAVORITES -> R.string.tv_favorites
    WatchingPage.SUBSCRIPTIONS -> R.string.tv_subscriptions
    WatchingPage.DOWNLOADS -> R.string.tv_downloads
}

@Composable
internal fun TvWatching(environment: ViewingEnvironment?) {
    val workspace = LocalTvWorkspace.current
    val vm = workspace.watch
    val state by vm.state.collectAsState()
    val script by workspace.scriptWatch.records.collectAsState()
    val page = workspace.watching
    val data = state.data?.takeIf { it.environment == environment?.id && it.page == page }
    val today = remember { LocalDate.now() }
    val weekStart = today.minusDays(today.dayOfWeek.value.toLong() - 1)
    var week by rememberSaveable { mutableLongStateOf(0) }
    var selectedDay by rememberSaveable { mutableStateOf<Long?>(null) }
    val days = (0L..6L).map { weekStart.plusWeeks(week).plusDays(it) }
    fun load() { environment?.id?.let { vm.refresh(it, page) } }
    LaunchedEffect(environment?.id, page) { load() }
    val cards = data?.cards.orEmpty() + when (page) {
        WatchingPage.WATCHLIST -> script[environment?.id].orEmpty().filter { UserMediaFlag.WATCHLIST in it.flags }.map { it.card }
        WatchingPage.FAVORITES -> script[environment?.id].orEmpty().filter { UserMediaFlag.FAVORITE in it.flags }.map { it.card }
        else -> emptyList()
    }
    TvPage {
        item {
            TvTitle(stringResource(R.string.tv_watch), page = true)
            TvRail(WatchingPage.entries.size) { index, edge ->
                val entry = WatchingPage.entries[index]
                TvButton(stringResource(entry.tvTitle), { workspace.watching = entry }, edge, "watch:$entry", selected = entry == page)
            }
            state.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), ::load) }
            if (data?.fromCache == true) TvNotice(stringResource(R.string.tv_cached), stringResource(R.string.tv_retry), ::load)
            data?.errors.orEmpty().forEach { TvNotice("${it.source} · ${it.message}", stringResource(R.string.tv_retry), ::load) }
        }
        if (page == WatchingPage.CALENDAR) {
            item {
                TvRail(3) { index, edge ->
                    when (index) {
                        0 -> TvButton(stringResource(R.string.tv_earlier), { week--; selectedDay = null }, edge, "calendar-prev")
                        1 -> TvButton(stringResource(R.string.tv_today), { week = 0; selectedDay = today.toEpochDay() },
                            edge, "calendar-today")
                        else -> TvButton(stringResource(R.string.tv_later), { week++; selectedDay = null }, edge, "calendar-next")
                    }
                }
                TvRail(days.size) { index, edge ->
                    val day = days[index]
                    val selected = day.toEpochDay() == selectedDay
                    TvTile("calendar:${day.toEpochDay()}", edge.size(88.dp, 70.dp), selected = selected, onClick = {
                        selectedDay = if (selected) null else day.toEpochDay()
                    }) {
                        Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                            TvCaption(day.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.SHORT)), lines = 1)
                            if (selected || day == today) TvDayUnderline()
                        }
                    }
                }
            }
        }
        when (page) {
            WatchingPage.RESUME -> if (cards.isNotEmpty()) item {
                TvRail(cards.size) { index, edge ->
                    val card = cards[index]
                    TvResumeCard(card, "watch-resume:${card.focusId}:$index", edge, ::load)
                }
            }
            WatchingPage.SUBSCRIPTIONS -> {
                val subs = data?.subscriptions.orEmpty()
                if (subs.isNotEmpty()) item {
                    TvRail(subs.size) { index, edge ->
                        val sub = subs[index]
                        val card = FeedCard(sub.title, sub.posterUrl, subtitle = sub.nextAirDate)
                        val open = {
                            when {
                                sub.catalogId != null -> workspace.push(TvRoute.SavedTitle(requireNotNull(sub.catalogId), sub.externalId, card))
                                sub.installId != null -> workspace.open(ScriptMedia(requireNotNull(sub.installId), buildJsonObject {
                                    put("id", sub.externalId); put("title", sub.title); put("mediaType", sub.mediaType)
                                    sub.posterUrl?.let { put("coverUrl", it) }
                                }).toCard())
                            }
                        }
                        TvMediaCard(card, "subscription:${sub.id}", edge, onLongClick = {
                            environment?.id?.let { vm.removeSubscription(it, sub.id) }
                        }) { open() }
                    }
                }
            }
            WatchingPage.DOWNLOADS -> {
                val downloads = data?.downloads.orEmpty()
                if (downloads.isEmpty()) item { TvNotice(stringResource(R.string.tv_no_downloads),
                    stringResource(R.string.tv_refresh), ::load, "watch-empty-downloads") }
                else item {
                    TvRail(downloads.size) { index, edge ->
                        val download = downloads[index]
                        val card = FeedCard(download.title, download.posterUrl,
                            subtitle = "${download.downloadedBytes.raw / 1024u} / ${download.totalBytes.raw / 1024u} KiB")
                        TvMediaCard(card, "download:${download.id}", edge, onLongClick = {
                            environment?.id?.let { vm.removeDownload(it, download.id) }
                        }) {
                            val catalog = download.catalogId
                            val id = download.itemId
                            if (catalog != null && id != null) workspace.push(TvRoute.SavedTitle(catalog, id, card))
                        }
                    }
                }
            }
            else -> {
                val filtered = if (page != WatchingPage.CALENDAR) cards else cards.filter { card ->
                    val date = card.item?.premiereDate?.take(10) ?: return@filter selectedDay == null
                    val selected = selectedDay?.let(LocalDate::ofEpochDay)
                    if (selected != null) date == selected.toString() else days.any { it.toString() == date }
                }
                if (filtered.isNotEmpty()) item {
                    TvCardRail(filtered, "watch:$page", wide = page == WatchingPage.CALENDAR, choose = workspace::open)
                } else if (cards.isNotEmpty()) item {
                    TvNotice(stringResource(R.string.tv_empty), stringResource(R.string.tv_today), { week = 0; selectedDay = null })
                }
                if (!data?.reminders.isNullOrEmpty()) item {
                    val reminders = data.reminders
                    TvTitle(stringResource(R.string.tv_remind))
                    TvRail(reminders.size) { index, edge ->
                        val reminder = reminders[index]
                        TvButton(reminder.seriesTitle, {
                            val catalog = reminder.catalogId
                            val id = reminder.itemId
                            if (catalog != null && id != null) workspace.push(TvRoute.SavedTitle(catalog, id, FeedCard(reminder.seriesTitle)))
                        }, edge, "reminder:${reminder.id}", longClick = {
                            environment?.id?.let { vm.dismissReminder(it, reminder.id) }
                        })
                    }
                }
            }
        }
        if (cards.isEmpty() && data?.downloads.isNullOrEmpty() && data?.subscriptions.isNullOrEmpty() &&
            page != WatchingPage.DOWNLOADS && !state.loading) item {
            TvNotice(stringResource(R.string.tv_empty), stringResource(R.string.tv_refresh), ::load, "watch-empty")
        }
    }
}

@Composable
private fun TvDayUnderline() {
    Canvas(Modifier.size(44.dp, 8.dp).testTag("rex_day_underline")) {
        val x = size.width / 44f
        val y = size.height / 8f
        val path = Path().apply { moveTo(3 * x, 5.8f * y); cubicTo(12.5f * x, 2.4f * y, 28.5f * x, 1.8f * y, 41f * x, 4.6f * y) }
        drawPath(path, TvFocusBlue, style = Stroke(2.4.dp.toPx(), cap = StrokeCap.Round))
    }
}

@Composable
internal fun TvLibraries() {
    val workspace = LocalTvWorkspace.current
    val state by workspace.library.state.collectAsState()
    val playback = LocalTvPlayback.current
    var login by remember { mutableStateOf(false) }
    var editCatalog by remember { mutableStateOf<CatalogView?>(null) }
    var logout by remember { mutableStateOf<CatalogView?>(null) }
    var share by remember { mutableStateOf<SmbShare?>(null) }
    var editShare by remember { mutableStateOf(workspace.openShareForm) }
    LaunchedEffect(Unit) { workspace.openShareForm = false; workspace.library.refresh() }
    TvPage {
        item {
            TvTitle(stringResource(R.string.tv_libraries), page = true)
            TvRail(3) { index, edge ->
                when (index) {
                    0 -> TvButton(stringResource(R.string.tv_new_library), { editCatalog = null; login = true }, edge, "new-library")
                    1 -> TvButton(stringResource(R.string.tv_new_share), { share = null; editShare = true }, edge, "new-share")
                    else -> TvButton(stringResource(R.string.tv_open_file), playback.document, edge, "open-document")
                }
            }
            state.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), { workspace.library.refresh() }) }
        }
        item { TvTitle(stringResource(R.string.tv_drivemby)) }
        items(state.data?.catalogs.orEmpty(), key = { it.id }) { catalog ->
            val loginNeeded = catalogNeedsLogin(catalog.authState, catalog.hasToken)
            val manage = { editCatalog = catalog; login = true }
            TvCatalogCard(catalog, loginNeeded, open = {
                if (loginNeeded) manage() else workspace.push(TvRoute.Catalog(catalog))
            }, manage = manage, signOut = { logout = catalog })
        }
        item { TvTitle(stringResource(R.string.tv_smb)) }
        items(state.data?.shares.orEmpty(), key = { it.id }) { entry ->
            TvButton("${entry.name} · ${entry.host}/${entry.share}", { workspace.push(TvRoute.Raw(entry)) },
                Modifier.fillMaxWidth().heightIn(min = 56.dp).tvEdges(true), "share:${entry.id}",
                longClick = { share = entry; editShare = true })
        }
    }
    if (login) TvCatalogDialog(editCatalog) { login = false }
    if (editShare) TvShareDialog(share) { editShare = false }
    logout?.let { catalog ->
        TvDialog(stringResource(R.string.tv_catalog_logout), { logout = null }, footer = {
            TvButton(stringResource(R.string.tv_catalog_logout), {
                logout = null
                workspace.library.logout(catalog.id)
            }, id = "catalog-confirm-logout")
        }) { TvText(catalog.name) }
    }
}

@Composable
private fun TvCatalogCard(catalog: CatalogView, loginNeeded: Boolean, open: () -> Unit, manage: () -> Unit, signOut: () -> Unit) {
    val colors = LocalRexColors.current
    Column(Modifier.fillMaxWidth().rexOverlaySurface().padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TvTile("library:${catalog.id}", Modifier.fillMaxWidth().tvEdges(true, last = true),
            focusedScale = 1.02f, onLongClick = manage, onClick = open) {
            Row(Modifier.fillMaxWidth().padding(12.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Column(Modifier.weight(1f)) {
                    TvTitle(catalog.name)
                    TvCaption(catalog.serverUrl, lines = 1)
                }
                TvCaption(catalog.connectionStatusText(), Modifier
                    .background(if (loginNeeded) colors.warningSoft else colors.accentSoft, LocalRexShapes.current.control)
                    .padding(horizontal = 10.dp, vertical = 6.dp),
                    color = if (loginNeeded) colors.warning else colors.text)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            TvButton(stringResource(if (loginNeeded) R.string.tv_relogin else R.string.tv_catalog_edit), manage,
                Modifier.tvEdges(first = true, last = !catalog.hasToken), "library-edit:${catalog.id}")
            if (catalog.hasToken) TvButton(stringResource(R.string.tv_catalog_logout), signOut,
                Modifier.tvEdges(first = false, last = true), "library-logout:${catalog.id}")
        }
    }
}

@Composable
private fun TvCatalogDialog(catalog: CatalogView?, close: () -> Unit) {
    val vm = LocalTvWorkspace.current.library
    val scope = rememberCoroutineScope()
    var address by remember { mutableStateOf(catalog?.serverUrl ?: DEFAULT_DRIVEMBY_URL) }
    var name by remember { mutableStateOf(catalog?.name ?: DEFAULT_DRIVEMBY_NAME) }
    var user by remember { mutableStateOf(catalog?.userName.orEmpty()) }
    var password by remember { mutableStateOf("") }
    var allowHttp by remember { mutableStateOf(catalog?.allowHttp ?: false) }
    var busy by remember { mutableStateOf(false) }
    var notice by remember { mutableStateOf<String?>(null) }
    val ok = stringResource(R.string.tv_connection_ok)
    val needsLogin = catalog == null || !catalog.isConnected || password.isNotBlank() ||
        address.trim() != catalog.serverUrl || user.trim() != catalog.userName.orEmpty() || allowHttp != catalog.allowHttp
    val valid = address.isNotBlank() && (!needsLogin || user.isNotBlank() && password.isNotBlank())
    fun addressFields() = buildJsonObject {
        put("serverUrl", address.trim())
        put("allowHttp", allowHttp)
    }
    fun submit(test: Boolean) {
        busy = true
        scope.launch {
            val result = tvRequest {
                when {
                    test -> vm.probe(addressFields())
                    needsLogin -> vm.login(buildJsonObject {
                        addressFields().forEach { (key, value) -> put(key, value) }
                        catalog?.let { put("catalogId", it.id) }
                        put("name", name.trim())
                        put("email", user.trim())
                        put("password", password)
                        put("preferOriginalStrm", catalog?.preferOriginalStrm ?: false)
                    })
                    else -> vm.edit(buildJsonObject {
                        put("catalogId", requireNotNull(catalog).id)
                        put("name", name.trim())
                    })
                }
            }
            busy = false
            notice = result.error?.message ?: ok
            if (!test && result.error == null) close()
        }
    }
    val title = when {
        catalog == null -> R.string.tv_new_library
        catalog.isConnected -> R.string.tv_catalog_edit
        else -> R.string.tv_relogin
    }
    TvDialog(stringResource(title), { if (!busy) close() }, closeEnabled = !busy,
        status = if (busy) stringResource(R.string.tv_loading) else notice, footer = {
            TvButton(stringResource(R.string.tv_test_connection), { submit(true) }, id = "catalog-test",
                enabled = !busy && address.isNotBlank())
            TvButton(stringResource(R.string.tv_save), { submit(false) }, id = "catalog-save", enabled = !busy && valid)
        }) {
        TvInput(stringResource(R.string.tv_server), address, { address = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvInput(stringResource(R.string.tv_name), name, { name = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvInput(stringResource(R.string.tv_user), user, { user = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvInput(stringResource(R.string.tv_password), password, { password = it }, Modifier.fillMaxWidth(),
            password = true, showLabel = true)
        TvBooleanSetting(stringResource(R.string.tv_allow_http), "catalog-allow-http", allowHttp, change = { allowHttp = it })
        TvCaption(catalogTlsHelp())
    }
}

@Composable
private fun TvShareDialog(initial: SmbShare?, close: () -> Unit) {
    val workspace = LocalTvWorkspace.current
    val scope = rememberCoroutineScope()
    var existing by remember { mutableStateOf(initial) }
    var name by remember { mutableStateOf(initial?.name.orEmpty()) }
    var host by remember { mutableStateOf(initial?.host.orEmpty()) }
    var root by remember { mutableStateOf(initial?.rootPath.orEmpty()) }
    var share by remember { mutableStateOf(initial?.share.orEmpty()) }
    var port by remember { mutableStateOf(initial?.port?.toString() ?: "445") }
    var user by remember { mutableStateOf(initial?.userName.orEmpty()) }
    var domain by remember { mutableStateOf(initial?.domain.orEmpty()) }
    var password by remember { mutableStateOf("") }
    var authenticated by remember { mutableStateOf(initial?.authMode == "password") }
    var busy by remember { mutableStateOf(false) }
    var notice by remember { mutableStateOf<String?>(null) }
    val ok = stringResource(R.string.tv_connection_ok)
    val portNumber = port.toIntOrNull()
    val valid = portNumber in 1..65535 && host.isNotBlank() && share.isNotBlank() && name.isNotBlank() &&
        (!authenticated || user.isNotBlank())
    fun save(test: Boolean) {
        busy = true
        scope.launch {
            val result = tvRequest {
                val saved = workspace.library.saveShare(buildJsonObject {
                    existing?.let { put("id", it.id); put("expectedRev", it.rev) }
                    put("name", name.trim()); put("host", host.trim()); put("share", share.trim())
                    put("port", requireNotNull(portNumber)); put("rootPath", root.trim())
                    put("authMode", if (authenticated) "password" else "guest")
                    if (authenticated) {
                        put("userName", user.trim()); put("domain", domain.trim())
                        if (password.isNotEmpty()) put("password", password)
                    }
                })
                existing = saved
                if (test) workspace.raw.test(saved)
            }
            busy = false
            notice = result.error?.message ?: ok
            if (!test && result.error == null) close()
        }
    }
    TvDialog(stringResource(R.string.tv_smb), { if (!busy) close() }, closeEnabled = !busy,
        status = if (busy) stringResource(R.string.tv_loading) else notice, footer = {
            TvButton(stringResource(R.string.tv_share_save_and_test), { save(true) }, id = "share-test", enabled = valid && !busy)
            TvButton(stringResource(R.string.tv_save), { save(false) }, id = "share-save", enabled = valid && !busy)
        }) {
        TvInput(stringResource(R.string.tv_name), name, { name = it }, Modifier.fillMaxWidth())
        TvInput(stringResource(R.string.tv_host), host, { host = it }, Modifier.fillMaxWidth())
        TvInput(stringResource(R.string.tv_port), port, { port = it }, Modifier.fillMaxWidth())
        TvInput(stringResource(R.string.tv_share), share, { share = it }, Modifier.fillMaxWidth())
        TvInput(stringResource(R.string.tv_root_path), root, { root = it }, Modifier.fillMaxWidth())
        TvButton(stringResource(R.string.tv_password), { authenticated = !authenticated }, selected = authenticated)
        if (authenticated) {
            TvInput(stringResource(R.string.tv_user), user, { user = it }, Modifier.fillMaxWidth())
            TvInput(stringResource(R.string.tv_domain), domain, { domain = it }, Modifier.fillMaxWidth())
            TvInput(stringResource(R.string.tv_password), password, { password = it }, Modifier.fillMaxWidth(), password = true)
        }
        if (portNumber !in 1..65535) TvCaption(stringResource(R.string.tv_invalid_port))
    }
}

@Composable
internal fun TvCatalog(route: TvRoute.Catalog) {
    val workspace = LocalTvWorkspace.current
    val vm = remember { workspace.routeModel(LibraryContentViewModel::class.java) { LibraryContentViewModel(workspace.core) } }
    val state by vm.state.collectAsState()
    var sort by rememberSaveable { mutableStateOf("SortName") }
    var descending by rememberSaveable { mutableStateOf(false) }
    var offset by rememberSaveable { mutableIntStateOf(0) }
    val parent = route.parent
    fun load() = vm.items(route.catalog.id, parent?.id, sort, null, null, descending, offset)
    LaunchedEffect(route, sort, descending, offset) { load() }
    val result = state.data?.items.orEmpty()
    val (folders, titles) = result.partition { it.isCollectionFolder }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val gridWidth = (maxWidth - 40.dp).coerceAtLeast(0.dp)
        val gap = 16.dp
        val folderColumns = ((gridWidth + gap) / (208.dp + gap)).toInt().coerceIn(1, 3)
        val posterColumns = ((gridWidth + gap) / (132.dp + gap)).toInt().coerceIn(1, 5)
        TvPage {
            item {
                TvTitle(parent?.name ?: route.catalog.name, page = true)
                TvRail(3) { index, edge ->
                    when (index) {
                        0 -> TvButton(stringResource(R.string.tv_back), workspace::pop, edge, "catalog-back")
                        1 -> TvButton(stringResource(if (sort == "SortName") R.string.tv_sort_name else R.string.tv_sort_date), {
                            sort = if (sort == "SortName") "DateCreated" else "SortName"; offset = 0
                        }, edge, "catalog-sort", enabled = parent != null)
                        else -> TvButton(stringResource(if (descending) R.string.tv_descending else R.string.tv_ascending), {
                            descending = !descending; offset = 0
                        }, edge, "catalog-order", enabled = parent != null)
                    }
                }
                state.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), ::load) }
                if (state.data?.fromCache == true) TvNotice(stringResource(R.string.tv_cached), stringResource(R.string.tv_retry), ::load)
            }
            for ((entries, columns) in listOf(folders to folderColumns, titles to posterColumns)) {
                val width = (gridWidth - gap * (columns - 1)) / columns
                items(entries.chunked(columns), key = { "catalog-row:${it.first().id}" }) { row ->
                    Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(gap)) {
                        row.forEachIndexed { index, item ->
                            val card = item.toCard()
                            TvMediaCard(card, "catalog:${card.focusId}", Modifier.tvEdges(index == 0, index == row.lastIndex),
                                width = width, height = width * 1.5f) {
                                if (item.isFolder && !item.itemType.equals("Series", true)) workspace.push(route.copy(parent = item))
                                else workspace.open(card)
                            }
                        }
                    }
                }
            }
            if (result.isEmpty() && !state.loading) item { TvNotice(stringResource(R.string.tv_empty), stringResource(R.string.tv_refresh), ::load) }
            val next = (state.data?.totalRecordCount ?: 0) > offset + result.size
            if (offset > 0 || next) item { TvPagination(offset, next) { offset = it } }
        }
    }
}

@Composable
internal fun TvRawFiles(route: TvRoute.Raw) {
    val workspace = LocalTvWorkspace.current
    val vm = remember { workspace.routeModel(RawFilesViewModel::class.java) { RawFilesViewModel(workspace.core) } }
    val playback = LocalTvPlayback.current
    val state by vm.state.collectAsState()
    var sort by rememberSaveable { mutableStateOf("name") }
    var offset by rememberSaveable { mutableIntStateOf(0) }
    val share = route.share
    val path = route.path
    fun load() = vm.files(share, path, sort, null, offset)
    LaunchedEffect(route, sort, offset) { load() }
    val directory = state.data?.takeIf { it.shareId == share.id && it.path == path }
    val files = directory?.entries.orEmpty()
    TvPage {
        item {
            TvTitle(share.name, page = true)
            TvRail(path.size + 1) { index, edge ->
                val name = if (index == 0) share.name else path[index - 1]
                TvButton(name, { if (index != path.size) workspace.upRaw(route, index) }, edge, "smb-crumb:$index",
                    selected = index == path.size)
            }
            TvRail(3) { index, edge ->
                val value = listOf("name", "modified", "size")[index]
                val label = listOf(R.string.tv_sort_name, R.string.tv_sort_date, R.string.tv_sort_size)[index]
                TvButton(stringResource(label), { sort = value; offset = 0 }, edge, "smb-sort:$value", selected = value == sort)
            }
            state.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), ::load) }
        }
        items(files, key = { it.name }) { file ->
            TvButton(if (file.directory) "${file.name}  ›" else "${file.name} · ${file.size / 1024} KiB", {
                val child = path + file.name
                if (file.directory) workspace.push(route.copy(path = child))
                else if (file.playable) playback.raw(PlaybackMediaRequest(share.documentUri(child),
                    "smb:${share.id}:${child.joinToString("/")}"), file.name)
            }, Modifier.fillMaxWidth().heightIn(min = 56.dp).tvEdges(true), "file:${file.name}",
                enabled = file.directory || file.playable)
        }
        if (files.isEmpty() && !state.loading) item { TvNotice(stringResource(R.string.tv_empty), stringResource(R.string.tv_refresh), ::load) }
        val next = (directory?.totalCount ?: 0) > offset + files.size
        if (offset > 0 || next) item { TvPagination(offset, next) { offset = it } }
    }
}

@Composable
private fun TvPagination(offset: Int, next: Boolean, change: (Int) -> Unit) {
    TvRail(2) { index, edge ->
        if (index == 0) TvButton(stringResource(R.string.tv_previous_page), { change((offset - 100).coerceAtLeast(0)) },
            edge, "page-prev", enabled = offset > 0)
        else TvButton(stringResource(R.string.tv_next_page), { change(offset + 100) }, edge, "page-next", enabled = next)
    }
}


internal fun catalogNeedsLogin(authState: String, hasToken: Boolean): Boolean =
    !hasToken || !authState.equals("ok", ignoreCase = true)
