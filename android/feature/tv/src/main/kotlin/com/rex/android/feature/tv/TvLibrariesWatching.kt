@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.LocalRexTypography
import com.rex.android.core.model.*
import com.rex.android.core.network.documentUri
import com.rex.android.core.player.PlaybackMediaRequest
import com.rex.android.feature.shared.*
import kotlinx.coroutines.launch
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

@Composable
internal fun TvLibraries() {
    val workspace = LocalTvWorkspace.current
    val state by workspace.library.state.collectAsState()
    val playback = LocalTvPlayback.current
    var addSource by remember { mutableStateOf(false) }
    var login by remember { mutableStateOf(false) }
    var editCatalog by remember { mutableStateOf<CatalogView?>(null) }
    var catalogOptions by remember { mutableStateOf<CatalogView?>(null) }
    var logout by remember { mutableStateOf<CatalogView?>(null) }
    var share by remember { mutableStateOf<SmbShare?>(null) }
    var editShare by remember { mutableStateOf(workspace.openShareForm) }
    LaunchedEffect(Unit) { workspace.library.refresh() }
    LaunchedEffect(workspace.openShareForm) {
        if (workspace.openShareForm) {
            workspace.openShareForm = false
            share = null
            editShare = true
        }
    }
    val catalogs = state.data?.catalogs.orEmpty()
    val shares = state.data?.shares.orEmpty()
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.weight(1f)) { TvTitle(stringResource(R.string.tv_libraries), page = true) }
            TvButton(stringResource(R.string.tv_library_add_source), { addSource = true },
                Modifier.tvBrowseEdges(last = false), "library-add")
            TvButton(stringResource(R.string.tv_open_file), playback.document,
                Modifier.tvBrowseEdges(first = false), "open-document")
        }
        TvPage {
            if (catalogs.isNotEmpty()) item("library-drivemby") { TvTitle(stringResource(R.string.tv_drivemby)) }
            items(catalogs, key = { "library:${it.id}" }) { catalog ->
                val loginNeeded = catalogNeedsLogin(catalog.authState, catalog.hasToken)
                TvManageableBrowseEntry(catalog.name, "library:${catalog.id}", catalog.serverUrl,
                    catalog.connectionStatusText(), warning = loginNeeded, manage = { catalogOptions = catalog }) {
                    if (loginNeeded) {
                        editCatalog = catalog
                        login = true
                    } else workspace.push(TvRoute.Catalog(catalog))
                }
            }
            if (shares.isNotEmpty()) item("library-smb") { TvTitle(stringResource(R.string.tv_smb)) }
            items(shares, key = { "share:${it.id}" }) { entry ->
                TvManageableBrowseEntry(entry.name, "share:${entry.id}", "${entry.host}/${entry.share}",
                    manage = { share = entry; editShare = true }) { workspace.push(TvRoute.Raw(entry)) }
            }
            state.error?.let { error ->
                item("library-error") {
                    TvNotice(error.message, stringResource(R.string.tv_retry), { workspace.library.refresh() }, "library-error")
                }
            }
            if (catalogs.isEmpty() && shares.isEmpty() && state.error == null) item("library-status") {
                TvCaption(stringResource(if (state.loading || state.data == null) R.string.tv_loading else R.string.tv_empty_libraries))
            }
        }
    }
    if (addSource) TvDialog(stringResource(R.string.tv_library_add_source), { addSource = false }) {
        TvButton(stringResource(R.string.tv_new_library), {
            addSource = false
            editCatalog = null
            login = true
        }, Modifier.fillMaxWidth(), "new-library")
        TvButton(stringResource(R.string.tv_new_share), {
            addSource = false
            share = null
            editShare = true
        }, Modifier.fillMaxWidth(), "new-share")
    }
    catalogOptions?.let { catalog ->
        val loginNeeded = catalogNeedsLogin(catalog.authState, catalog.hasToken)
        TvDialog(catalog.name, { catalogOptions = null }) {
            TvButton(stringResource(if (loginNeeded) R.string.tv_relogin else R.string.tv_catalog_edit), {
                catalogOptions = null
                editCatalog = catalog
                login = true
            }, Modifier.fillMaxWidth(), "library-edit:${catalog.id}")
            if (catalog.hasToken) TvButton(stringResource(R.string.tv_catalog_logout), {
                catalogOptions = null
                logout = catalog
            }, Modifier.fillMaxWidth(), "library-logout:${catalog.id}")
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
    TvDialog(stringResource(if (initial == null) R.string.tv_new_share else R.string.tv_library_edit_share),
        { if (!busy) close() }, closeEnabled = !busy,
        status = if (busy) stringResource(R.string.tv_loading) else notice, footer = {
            TvButton(stringResource(R.string.tv_share_save_and_test), { save(true) }, id = "share-test", enabled = valid && !busy)
            TvButton(stringResource(R.string.tv_save), { save(false) }, id = "share-save", enabled = valid && !busy)
        }) {
        TvInput(stringResource(R.string.tv_name), name, { name = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvInput(stringResource(R.string.tv_host), host, { host = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvInput(stringResource(R.string.tv_port), port, { port = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvInput(stringResource(R.string.tv_share), share, { share = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvInput(stringResource(R.string.tv_root_path), root, { root = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvBooleanSetting(stringResource(R.string.tv_library_use_credentials), "share-authenticated", authenticated) {
            authenticated = it
        }
        if (authenticated) {
            TvInput(stringResource(R.string.tv_user), user, { user = it }, Modifier.fillMaxWidth(), showLabel = true)
            TvInput(stringResource(R.string.tv_domain), domain, { domain = it }, Modifier.fillMaxWidth(), showLabel = true)
            TvInput(stringResource(R.string.tv_password), password, { password = it }, Modifier.fillMaxWidth(),
                password = true, showLabel = true)
        }
        if (portNumber !in 1..65535) TvCaption(stringResource(R.string.tv_invalid_port))
    }
}

@Composable
internal fun TvCatalog(route: TvRoute.Catalog) {
    val workspace = LocalTvWorkspace.current
    val vm = remember { workspace.routeModel(LibraryContentViewModel::class.java) { LibraryContentViewModel(workspace.core) } }
    var sort by rememberSaveable { mutableStateOf("SortName") }
    var descending by rememberSaveable { mutableStateOf(false) }
    var offset by rememberSaveable { mutableIntStateOf(0) }
    var revision by remember { mutableIntStateOf(0) }
    var sortOpen by remember { mutableStateOf(false) }
    var pageOpen by remember { mutableStateOf(false) }
    val parent = route.parent
    val query = "$sort:$descending:$offset"
    val state = tvBrowseResult(vm.state, query, revision) {
        vm.items(route.catalog.id, parent?.id, sort, null, null, descending, offset)
    }
    val results = state.data?.items.orEmpty()
    val (folders, titles) = results.partition { it.isCollectionFolder || (it.isFolder && !it.itemType.equals("Series", ignoreCase = true)) }
    val sortLabel = stringResource(if (sort == "SortName") R.string.tv_sort_name else R.string.tv_sort_date)
    val next = (state.data?.totalRecordCount ?: 0) > offset + results.size
    val showPage = offset > 0 || (vm.state.value.data?.totalRecordCount ?: 0) > 100
    val controls = buildList {
        add(TvBrowseControl("catalog-back", stringResource(R.string.tv_back), action = workspace::pop))
        if (parent != null) add(TvBrowseControl("catalog-sort", stringResource(R.string.tv_browse_sort_value, sortLabel)) {
            sortOpen = true
        })
        if (showPage) add(TvBrowseControl("catalog-page", stringResource(R.string.tv_browse_page, offset / 100 + 1)) {
            pageOpen = true
        })
    }
    CompositionLocalProvider(LocalTvDrawer provides null) {
        TvBrowserLayout(parent?.name ?: route.catalog.name, parent?.let { route.catalog.name }, controls) { width ->
            val columns = tvBrowseColumnCount(width, 144.dp, 5)
            val cardWidth = (width - 16.dp * (columns - 1)) / columns
            key(query) {
                TvPage {
                    tvBrowserStatus(state, results.isEmpty(), "catalog") { revision++ }
                    if (state.data?.fromCache == true) item("catalog-cache") {
                        TvNotice(stringResource(R.string.tv_cached), stringResource(R.string.tv_retry), { revision++ }, "catalog-cache")
                    }
                    if (folders.isNotEmpty()) item("catalog-folders") { TvTitle(stringResource(R.string.tv_browse_folders)) }
                    items(folders, key = { "catalog-folder:${it.id}" }) { folder ->
                        TvBrowseEntry(folder.name, "catalog:${folder.toCard().focusId}",
                            Modifier.fillMaxWidth().tvBrowseEdges(), status = stringResource(R.string.tv_browse_folder)) {
                            if (folder.isFolder) workspace.push(route.copy(parent = folder)) else workspace.open(folder.toCard())
                        }
                    }
                    if (titles.isNotEmpty()) item("catalog-titles") { TvTitle(stringResource(R.string.tv_browse_titles)) }
                    tvBrowseGrid(titles, columns, id = { "catalog-title:${it.id}" }) { item, edge ->
                        val card = item.toCard()
                        TvMediaCard(card, "catalog:${card.focusId}", edge,
                            width = cardWidth, height = (cardWidth * 1.5f).coerceAtMost(236.dp)) { workspace.open(card) }
                    }
                }
            }
        }
    }
    if (sortOpen) {
        val orderChoices = listOf(false to stringResource(R.string.tv_ascending), true to stringResource(R.string.tv_descending))
        val sortChoices = listOf("SortName" to stringResource(R.string.tv_sort_name), "DateCreated" to stringResource(R.string.tv_sort_date))
        TvDialog(stringResource(R.string.tv_sort), { sortOpen = false }) {
            sortChoices.forEach { (value, label) ->
                orderChoices.forEach { (reverse, order) ->
                    TvButton("$label · $order", {
                        if (sort != value || descending != reverse) {
                            offset = 0
                            sort = value
                            descending = reverse
                        }
                        sortOpen = false
                    }, Modifier.fillMaxWidth(), "catalog-sort:$value:$reverse", selected = sort == value && descending == reverse)
                }
            }
        }
    }
    if (pageOpen) TvBrowserPages(offset, next, { pageOpen = false }) { offset = it }
}

@Composable
internal fun TvRawFiles(route: TvRoute.Raw) {
    val workspace = LocalTvWorkspace.current
    val vm = remember { workspace.routeModel(RawFilesViewModel::class.java) { RawFilesViewModel(workspace.core) } }
    val playback = LocalTvPlayback.current
    var sort by rememberSaveable { mutableStateOf("name") }
    var offset by rememberSaveable { mutableIntStateOf(0) }
    var grid by rememberSaveable { mutableStateOf(false) }
    var revision by remember { mutableIntStateOf(0) }
    var locationOpen by remember { mutableStateOf(false) }
    var sortOpen by remember { mutableStateOf(false) }
    var pageOpen by remember { mutableStateOf(false) }
    val share = route.share
    val path = route.path
    val query = "$sort:$offset"
    val state = tvBrowseResult(vm.state, query, revision) { vm.files(share, path, sort, null, offset) }
    val directory = state.data?.takeIf { it.shareId == share.id && it.path == path }
    val files = directory?.entries.orEmpty()
    val (folders, regular) = files.partition { it.directory }
    val next = (directory?.totalCount ?: 0) > offset + files.size
    val showPage = offset > 0 || (vm.state.value.data?.totalCount ?: 0) > 100
    val sortChoices = listOf("name" to stringResource(R.string.tv_sort_name), "modified" to stringResource(R.string.tv_sort_date),
        "size" to stringResource(R.string.tv_sort_size))
    val sortLabel = sortChoices.first { it.first == sort }.second
    val controls = buildList {
        if (path.isNotEmpty()) {
            add(TvBrowseControl("smb-up", stringResource(R.string.tv_browse_up), action = workspace::pop))
            add(TvBrowseControl("smb-location", stringResource(R.string.tv_browse_location)) { locationOpen = true })
        } else add(TvBrowseControl("smb-up", stringResource(R.string.tv_back), action = workspace::pop))
        add(TvBrowseControl("smb-sort", stringResource(R.string.tv_browse_sort_value, sortLabel)) { sortOpen = true })
        add(TvBrowseControl("smb-layout", stringResource(if (grid) R.string.tv_browse_list_view else R.string.tv_browse_grid_view)) {
            grid = !grid
        })
        if (showPage) add(TvBrowseControl("smb-page", stringResource(R.string.tv_browse_page, offset / 100 + 1)) {
            pageOpen = true
        })
    }
    CompositionLocalProvider(LocalTvDrawer provides null) {
        TvBrowserLayout(path.lastOrNull() ?: share.name,
            if (path.isEmpty()) "${share.host}/${share.share}" else (listOf(share.name) + path.dropLast(1)).joinToString(" / "),
            controls) { width ->
            val columns = if (grid) tvBrowseColumnCount(width, 288.dp, 2) else 1
            key(query, grid) {
                TvPage {
                    tvBrowserStatus(state, files.isEmpty(), "smb") { revision++ }
                    for ((entries, directoryGroup) in listOf(folders to true, regular to false)) {
                        if (entries.isEmpty()) continue
                        item("smb-heading:$directoryGroup") {
                            TvTitle(stringResource(if (directoryGroup) R.string.tv_browse_folders else R.string.tv_browse_files))
                        }
                        tvBrowseGrid(entries, columns, id = { "smb-row:${it.name}" }) { file, edge ->
                            val status = when {
                                file.directory -> stringResource(R.string.tv_browse_folder)
                                file.playable -> android.text.format.Formatter.formatShortFileSize(LocalContext.current, file.size)
                                else -> stringResource(R.string.tv_browse_unplayable)
                            }
                            val detail = if (!file.directory && !file.playable)
                                android.text.format.Formatter.formatShortFileSize(LocalContext.current, file.size) else null
                            TvBrowseEntry(file.name, "file:${file.name}", edge.weight(1f), detail = detail, status = status,
                                enabled = file.directory || file.playable) {
                                val child = path + file.name
                                if (file.directory) workspace.push(route.copy(path = child))
                                else if (file.playable) playback.raw(PlaybackMediaRequest(share.documentUri(child),
                                    "smb:${share.id}:${child.joinToString("/")}"), file.name)
                            }
                            if (columns == 2 && entries.size % 2 != 0 && file == entries.last()) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
        }
    }
    if (locationOpen) TvDialog(stringResource(R.string.tv_browse_location), { locationOpen = false }) {
        (listOf(share.name) + path.dropLast(1)).forEachIndexed { depth, name ->
            TvButton(name, {
                locationOpen = false
                workspace.upRaw(route, depth)
            }, Modifier.fillMaxWidth(), "smb-crumb:$depth")
        }
    }
    if (sortOpen) TvDialog(stringResource(R.string.tv_sort), { sortOpen = false }) {
        sortChoices.forEach { (value, label) ->
            TvButton(label, {
                if (sort != value) {
                    offset = 0
                    sort = value
                }
                sortOpen = false
            }, Modifier.fillMaxWidth(), "smb-sort:$value", selected = sort == value)
        }
    }
    if (pageOpen) TvBrowserPages(offset, next, { pageOpen = false }) { offset = it }
}

@Composable
private fun TvBrowserLayout(
    title: String,
    path: String?,
    controls: List<TvBrowseControl>,
    content: @Composable (Dp) -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Column {
                TvText(title, style = LocalRexTypography.current.page, lines = 1)
                path?.let { TvCaption(it, lines = 1) }
            }
            TvBrowseControls(controls)
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) { content((maxWidth - 32.dp).coerceAtLeast(0.dp)) }
    }
}

private fun LazyListScope.tvBrowserStatus(state: UiState<*>, empty: Boolean, id: String, retry: () -> Unit) {
    state.error?.let { error ->
        item("$id-error") { TvNotice(error.message, stringResource(R.string.tv_retry), retry, "$id-error") }
    }
    if (empty && state.error == null) item("$id-status") {
        if (state.loading) TvCaption(stringResource(R.string.tv_loading))
        else TvNotice(stringResource(R.string.tv_empty), stringResource(R.string.tv_refresh), retry, "$id-empty")
    }
}

@Composable
private fun TvBrowserPages(offset: Int, next: Boolean, close: () -> Unit, change: (Int) -> Unit) {
    TvDialog(stringResource(R.string.tv_browse_page, offset / 100 + 1), close) {
        if (offset > 0) TvButton(stringResource(R.string.tv_previous_page), {
            change(offset - 100)
            close()
        }, Modifier.fillMaxWidth(), "page-prev")
        if (next) TvButton(stringResource(R.string.tv_next_page), {
            change(offset + 100)
            close()
        }, Modifier.fillMaxWidth(), "page-next")
    }
}

internal fun catalogNeedsLogin(authState: String, hasToken: Boolean): Boolean =
    !hasToken || !authState.equals("ok", ignoreCase = true)
