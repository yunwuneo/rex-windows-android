package com.rex.android.feature.mobile

import android.content.Context

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.core.nativebridge.RexCoreRepository
import com.rex.android.core.player.PlaybackMediaRequest
import com.rex.android.feature.shared.*
import kotlinx.serialization.json.JsonElement

internal enum class Destination(val title: Int, val icon: ImageVector) {
    HOME(R.string.home, RexIcons.Home), DISCOVER(R.string.discover, RexIcons.Discover),
    WATCH(R.string.watching, RexIcons.Play), LIBRARY(R.string.libraries, RexIcons.Library),
    PROFILE(R.string.profile, RexIcons.Captions), SEARCH(R.string.search, RexIcons.Search),
    SETTINGS(R.string.settings, RexIcons.Settings)
}
private val primary = Destination.entries.take(5)

internal sealed interface MobileRoute {
    data class Main(val destination: Destination, val watching: WatchingPage = WatchingPage.RESUME) : MobileRoute
    data object Modules : MobileRoute
    data class Module(val id: String) : MobileRoute
    data class Entry(val module: RexModule, val entry: ModuleEntry) : MobileRoute
    data class Detail(val card: FeedCard) : MobileRoute
    data class Person(val card: FeedCard) : MobileRoute
    data class Section(val title: String, val cards: List<FeedCard>) : MobileRoute
    data class Catalog(val catalog: CatalogView, val parent: MediaItem? = null) : MobileRoute
    data class Raw(val share: SmbShare) : MobileRoute
    data class Preferences(val page: PreferencePage) : MobileRoute
}

class MobileWorkspace(context: Context, val core: RexCoreRepository) : ViewModel() {
    private val store = ViewModelStore()
    private inline fun <reified T : ViewModel> model(crossinline create: () -> T): T =
        ViewModelProvider(store, object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <R : ViewModel> create(modelClass: Class<R>): R = create() as R
        })[T::class.java]

    internal val session = model { AppSessionViewModel(core) }
    internal val board = model { BoardViewModel(core) }
    internal val modules = model { ModuleCatalogViewModel(core) }
    internal val search = model { UnifiedSearchViewModel(core) }
    internal val libraries = model { LibrariesViewModel(core) }
    internal val settings = model { SettingsViewModel(core) }
    internal val watching = model { WatchFeedViewModel(core) }
    internal val catalog = model { LibraryContentViewModel(core) }
    internal val raw = model { RawFilesViewModel(core) }
    internal val detail = model { CatalogDetailViewModel(core) }
    internal val scriptDetail = model { ScriptDetailViewModel(core) }
    internal val people = model { PersonViewModel(core) }
    internal val scriptWatch = ScriptWatchStore(context)
    internal val recent = mutableStateListOf<FeedCard>()
    private val stack = mutableStateListOf<MobileRoute>(MobileRoute.Main(Destination.HOME))
    internal val route get() = stack.last()
    internal val base get() = stack.first() as MobileRoute.Main
    internal val canBack get() = stack.size > 1 || base.destination != Destination.HOME
    internal var searchAi by mutableStateOf(false)
    internal var boardOverride by mutableStateOf<String?>(null)
    internal var environmentId: String? = null

    init {
        libraries.refresh()
        modules.refresh()
        settings.refresh()
    }

    internal fun landing(destination: Destination, watch: WatchingPage = WatchingPage.RESUME) {
        stack.clear()
        stack.add(MobileRoute.Main(destination, watch))
    }
    fun openLibraries() = landing(Destination.LIBRARY)

    internal fun navigate(route: MobileRoute) { if (this.route != route) stack.add(route) }
    internal fun open(card: FeedCard) {
        if (card.item != null || card.script != null || card.person != null) {
            recent.removeAll { it.id == card.id && it.item?.catalogId == card.item?.catalogId && it.script?.installId == card.script?.installId }
            recent.add(0, card)
            if (recent.size > 24) recent.removeAt(recent.lastIndex)
        }
        if (card.person != null || card.script?.type.equals("person", true)) navigate(MobileRoute.Person(card))
        else if (card.item != null || card.script != null) navigate(MobileRoute.Detail(card))
    }
    internal fun back() {
        if (stack.size > 1) stack.removeAt(stack.lastIndex) else landing(Destination.HOME)
    }
    override fun onCleared() { store.clear() }
}

class MobilePlaybackActions(
    val catalog: (MediaItem, String?, Boolean, List<MediaItem>) -> Unit,
    val request: (PlaybackMediaRequest, String) -> Unit,
    val openDocument: () -> Unit,
    val script: (ScriptPlaybackSelection) -> Unit,
)

@Composable
fun MobileAppRoot(workspace: MobileWorkspace, playback: MobilePlaybackActions, locale: String, message: String? = null) {
    val session by workspace.session.state.collectAsState()
    val library by workspace.libraries.state.collectAsState()
    val preferences by workspace.settings.state.collectAsState()
    val current = session.data?.active
    val snackbar = remember { SnackbarHostState() }
    var environmentPicker by remember { mutableStateOf(false) }
    var jumpPicker by remember { mutableStateOf(false) }
    val dismiss = { environmentPicker = false }
    val watchVisibility = preferences.data?.settings.orEmpty().associate { it.key to it.value }
    val watchCounts by produceState(0 to 0, current?.id, workspace.route) {
        current?.id?.let { id ->
            val subscriptions = viewRequest { workspace.core.subscriptions(id).size }.data ?: 0
            val downloads = viewRequest { workspace.core.downloads(id).size }.data ?: 0
            value = subscriptions to downloads
        }
    }
    val configuredSubscription = preferences.data?.services.orEmpty().any {
        it.serviceKind == "self_hosted_sub" && it.config.asObject().flag("enabled")
    }
    val watchPages = WatchingPage.entries.filter {
        when (it) {
            WatchingPage.SUBSCRIPTIONS -> showWatchingPage(watchVisibility, "interface.sidebarShowSubscription",
                configuredSubscription || watchCounts.first > 0)
            WatchingPage.DOWNLOADS -> showWatchingPage(watchVisibility, "interface.sidebarShowDownload", watchCounts.second > 0)
            else -> true
        }
    }

    LaunchedEffect(current?.id) {
        val id = current?.id ?: return@LaunchedEffect
        if (workspace.environmentId != id) {
            workspace.environmentId = id
            workspace.recent.clear()
            workspace.board.discard()
            workspace.boardOverride = null
            val route = if (!watchVisibility.flag("interface.restoreLastTab", true)) null
            else runCatching { rexUiJson.parseToJsonElement(current.lastRouteJson).asObject() }.getOrNull()
            val destination = Destination.entries.firstOrNull { it.name == route?.string("mobile") }
            val watching = WatchingPage.entries.firstOrNull { it.name == route?.string("mobileWatching") }
            workspace.landing(destination ?: Destination.HOME, watching ?: WatchingPage.RESUME)
            workspace.board.refresh(id)
            workspace.search.history(id)
            viewRequest { workspace.scriptWatch.load(id) }
        }
    }
    val base = workspace.base
    LaunchedEffect(current?.id, base) {
        current?.id?.takeIf { workspace.environmentId == it }?.let {
            workspace.session.rememberRoute(it, base.destination.name, base.watching.name)
        }
    }
    LaunchedEffect(message) { message?.let { snackbar.showSnackbar(it) } }
    BackHandler(workspace.canBack && !jumpPicker && !environmentPicker) { workspace.back() }

    BoxWithConstraints(Modifier.fillMaxSize().background(LocalRexColors.current.page).safeDrawingPadding()
        .onPreviewKeyEvent {
            if (it.type == KeyEventType.KeyDown && it.isCtrlPressed && it.key == Key.K) {
                jumpPicker = true
                true
            } else false
        }) {
        val band = WindowBand.forWidth(LocalConfiguration.current.screenWidthDp.toFloat())
        CompositionLocalProvider(LocalBand provides band, LocalWorkspace provides workspace, LocalPlay provides playback,
            LocalLocale provides locale, LocalSnackbar provides snackbar) {
            Row(Modifier.fillMaxSize()) {
                if (band != WindowBand.COMPACT) SideNavigation(workspace, current, watchPages) { environmentPicker = true }
                Column(Modifier.weight(1f).fillMaxHeight()) {
                    if (workspace.route !is MobileRoute.Detail) {
                        MobileTopBar(workspace, current, { environmentPicker = true }, { jumpPicker = true })
                    }
                    session.error?.let { InlineNotice(it.message, workspace.session::refresh) }
                    Box(Modifier.weight(1f).fillMaxWidth()) {
                        val route = workspace.route
                        key(route) {
                            when (route) {
                                is MobileRoute.Main -> when (route.destination) {
                                    Destination.HOME -> HomeScreen(current, library.data?.catalogs.orEmpty())
                                    Destination.DISCOVER -> DiscoverScreen()
                                    Destination.SEARCH -> SearchScreen(current, library.data?.catalogs.orEmpty())
                                    Destination.WATCH -> WatchingScreen(current, route.watching, watchPages)
                                    Destination.LIBRARY -> LibrariesScreen()
                                    Destination.PROFILE -> ProfileScreen()
                                    Destination.SETTINGS -> SettingsScreen()
                                }
                                MobileRoute.Modules -> ModuleBrowserScreen()
                                is MobileRoute.Module -> ModuleDetailScreen(route.id)
                                is MobileRoute.Entry -> ModuleEntryScreen(route.module, route.entry)
                                is MobileRoute.Detail -> MediaDetailScreen(route.card, current)
                                is MobileRoute.Person -> PersonDetailScreen(route.card)
                                is MobileRoute.Section -> SectionScreen(route.title, route.cards)
                                is MobileRoute.Catalog -> CatalogScreen(route.catalog, route.parent)
                                is MobileRoute.Raw -> RawFilesScreen(route.share)
                                is MobileRoute.Preferences -> PreferenceScreen(route.page)
                            }
                        }
                        SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter))
                    }
                    if (band == WindowBand.COMPACT && workspace.route is MobileRoute.Main) {
                        HorizontalDivider(color = LocalRexColors.current.line)
                        NavigationBar(Modifier.height(64.dp).testTag("mobile_nav_bar"), windowInsets = WindowInsets(0)) {
                            primary.forEach { destination ->
                                NavigationBarItem(selected = base.destination == destination,
                                    onClick = { workspace.landing(destination) },
                                    icon = { Icon(destination.icon, null) },
                                    label = { Text(stringResource(destination.title), maxLines = 1) },
                                    colors = NavigationBarItemDefaults.colors(indicatorColor = LocalRexColors.current.accentSoft))
                            }
                        }
                    }
                }
            }
            if (environmentPicker) EnvironmentPicker(session.data, dismiss)
            if (jumpPicker) QuickJump({ jumpPicker = false })
        }
    }
}

@Composable
private fun MobileTopBar(workspace: MobileWorkspace, environment: ViewingEnvironment?, onEnvironment: () -> Unit,
                         onJump: () -> Unit) {
    val band = LocalBand.current
    val subpage = workspace.route !is MobileRoute.Main
    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically) {
        if (subpage) GlyphButton("‹", stringResource(R.string.back), onClick = workspace::back)
        else if (band == WindowBand.COMPACT) EnvironmentButton(environment, false, onEnvironment)
        val route = workspace.route
        val title = when (route) {
            is MobileRoute.Main -> stringResource(route.destination.title)
            MobileRoute.Modules, is MobileRoute.Module -> stringResource(R.string.modules)
            is MobileRoute.Preferences -> stringResource(route.page.title)
            is MobileRoute.Section -> route.title
            is MobileRoute.Catalog -> route.parent?.name ?: route.catalog.name
            is MobileRoute.Raw -> route.share.name
            is MobileRoute.Person -> route.card.title
            is MobileRoute.Entry -> route.entry.title
            else -> ""
        }
        Text(title, Modifier.weight(1f).padding(start = 4.dp), style = LocalRexTypography.current.emphasis,
            maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (band == WindowBand.COMPACT) {
            IconButton(onClick = { workspace.landing(Destination.SEARCH) }) {
                Icon(RexIcons.Search, stringResource(R.string.search))
            }
            IconButton(onClick = { workspace.landing(Destination.SETTINGS) }) {
                Icon(RexIcons.Settings, stringResource(R.string.settings))
            }
        }
        GlyphButton("⋯", stringResource(R.string.quick_jump), onClick = onJump)
    }
}

@Composable
private fun EnvironmentButton(environment: ViewingEnvironment?, withName: Boolean, onClick: () -> Unit) {
    val size = if (LocalBand.current == WindowBand.COMPACT) 32.dp else 36.dp
    TextButton(onClick = onClick, modifier = Modifier.heightIn(min = 48.dp).testTag("mobile_env_avatar"), contentPadding = PaddingValues(6.dp)) {
        val avatarUrl = environment?.customAvatarUrl
        if (avatarUrl != null) CoverImage(avatarUrl, Modifier.size(size).clip(CircleShape))
        else EnvironmentAvatar(environment?.avatarId, environment?.name.orEmpty(), Modifier.size(size))
        if (withName) Text(environment?.name ?: stringResource(R.string.environment),
            Modifier.padding(start = 12.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun SideNavigation(workspace: MobileWorkspace, environment: ViewingEnvironment?, watchPages: List<WatchingPage>,
                           openEnvironment: () -> Unit) {
    val band = LocalBand.current
    var collapsed by remember { mutableStateOf(false) }
    val expanded = band == WindowBand.EXPANDED && !collapsed
    val width by animateDpAsState(if (expanded) 240.dp else 72.dp,
        tween(if (LocalRexReducedMotion.current) 0 else 160), label = "navigation width")
    val colors = LocalRexColors.current
    if (!expanded) {
        NavigationRail(Modifier.width(width).fillMaxHeight().testTag("mobile_nav_rail"),
            containerColor = colors.surface, windowInsets = WindowInsets(0),
            header = { EnvironmentButton(environment, false, openEnvironment) }) {
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()),
                horizontalAlignment = Alignment.CenterHorizontally) {
                (primary + Destination.SEARCH).forEach { destination ->
                    NavigationRailItem(selected = workspace.base.destination == destination,
                        onClick = { workspace.landing(destination) }, icon = { Icon(destination.icon, null) },
                        label = { Text(stringResource(destination.title), maxLines = 1) },
                        colors = NavigationRailItemDefaults.colors(indicatorColor = colors.accentSoft))
                }
            }
            NavigationRailItem(selected = workspace.base.destination == Destination.SETTINGS,
                onClick = { workspace.landing(Destination.SETTINGS) },
                icon = { Icon(RexIcons.Settings, stringResource(R.string.settings)) })
            if (band == WindowBand.EXPANDED) GlyphButton("»", stringResource(R.string.expand)) { collapsed = false }
        }
    } else {
        Column(Modifier.width(width).fillMaxHeight().background(colors.surface).padding(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) { EnvironmentButton(environment, true, openEnvironment) }
                GlyphButton("«", stringResource(R.string.collapse)) { collapsed = true }
            }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                listOf(Destination.HOME, Destination.DISCOVER, Destination.SEARCH).forEach { SideDestination(workspace, it) }
                HorizontalDivider(Modifier.padding(vertical = 8.dp), color = colors.line)
                watchPages.forEach { page ->
                    NavigationDrawerItem(label = { Text(stringResource(page.title)) },
                        selected = workspace.base.destination == Destination.WATCH && workspace.base.watching == page,
                        onClick = { workspace.landing(Destination.WATCH, page) },
                        icon = { Icon(RexIcons.Play, null) })
                }
                HorizontalDivider(Modifier.padding(vertical = 8.dp), color = colors.line)
                listOf(Destination.LIBRARY, Destination.PROFILE, Destination.SETTINGS).forEach { SideDestination(workspace, it) }
            }
        }
    }
    VerticalDivider(color = colors.line)
}

@Composable
private fun SideDestination(workspace: MobileWorkspace, destination: Destination) {
    NavigationDrawerItem(label = { Text(stringResource(destination.title)) }, selected = workspace.base.destination == destination,
        onClick = { workspace.landing(destination) }, icon = { Icon(destination.icon, null) })
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun EnvironmentPicker(session: AppSessionState?, onClose: () -> Unit) {
    val vm = LocalWorkspace.current.session
    var editing by remember { mutableStateOf<ViewingEnvironment?>(null) }
    var creating by remember { mutableStateOf(false) }
    val environments = session?.environments.orEmpty()
    val entries: @Composable () -> Unit = {
        Column(Modifier.fillMaxWidth().heightIn(max = 480.dp).verticalScroll(rememberScrollState()).padding(16.dp)) {
            SectionTitle(stringResource(R.string.environment))
            environments.forEachIndexed { index, environment ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    RadioButton(selected = session?.active?.id == environment.id, onClick = { vm.select(environment.id); onClose() })
                    TextButton(onClick = { vm.select(environment.id); onClose() }, Modifier.weight(1f)) { Text(environment.name) }
                    GlyphButton("↑", stringResource(R.string.up), index > 0) {
                        val ids = environments.map { it.id }.toMutableList()
                        ids.add(index - 1, ids.removeAt(index)); vm.reorder(ids)
                    }
                    GlyphButton("↓", stringResource(R.string.down), index < environments.lastIndex) {
                        val ids = environments.map { it.id }.toMutableList()
                        ids.add(index + 1, ids.removeAt(index)); vm.reorder(ids)
                    }
                    GlyphButton("✎", stringResource(R.string.edit)) { editing = environment }
                }
            }
            Button(onClick = { creating = true }) { Text(stringResource(R.string.new_environment)) }
        }
    }
    if (LocalBand.current == WindowBand.COMPACT) {
        ModalBottomSheet(onDismissRequest = onClose) { entries() }
    } else {
        val offset = with(LocalDensity.current) { IntOffset(8.dp.roundToPx(), 48.dp.roundToPx()) }
        Popup(alignment = Alignment.TopStart, offset = offset, onDismissRequest = onClose,
            properties = PopupProperties(focusable = true)) {
            Surface(Modifier.width(272.dp), shape = LocalRexShapes.current.panel,
                color = LocalRexColors.current.surface, shadowElevation = 8.dp,
                border = BorderStroke(1.dp, LocalRexColors.current.lineStrong)) { entries() }
        }
    }
    if (creating || editing != null) {
        val existing = editing
        var name by remember(existing) { mutableStateOf(existing?.name.orEmpty()) }
        var avatar by remember(existing) { mutableStateOf(existing?.avatarId ?: environmentAvatarPresets.first()) }
        val finish = { creating = false; editing = null }
        AlertDialog(onDismissRequest = finish, title = {
            Text(stringResource(if (existing == null) R.string.new_environment else R.string.edit))
        }, text = {
            Column {
                OutlinedTextField(name, { name = it }, label = { Text(stringResource(R.string.name)) }, singleLine = true)
                environmentAvatarPresets.chunked(6).forEach { row ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        row.forEach { id ->
                            IconButton(onClick = { avatar = id }, modifier = Modifier.size(40.dp)) {
                                Surface(shape = CircleShape,
                                    border = BorderStroke(2.dp, if (avatar == id) LocalRexColors.current.accent else Color.Transparent)) {
                                    EnvironmentAvatar(id, name, Modifier.size(32.dp).padding(2.dp))
                                }
                            }
                        }
                    }
                }
            }
        }, confirmButton = { TextButton(enabled = name.isNotBlank(), onClick = {
            if (existing == null) vm.create(name.trim(), avatar) else vm.edit(existing, name.trim(), avatar)
            finish()
        }) { Text(stringResource(R.string.save)) } }, dismissButton = {
            TextButton(onClick = finish) { Text(stringResource(R.string.cancel)) }
        })
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun QuickJump(close: () -> Unit) {
    val workspace = LocalWorkspace.current
    val playback = LocalPlay.current
    ModalBottomSheet(onDismissRequest = close) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp)) {
            SectionTitle(stringResource(R.string.quick_jump))
            Destination.entries.forEach { destination ->
                TextButton(onClick = { workspace.landing(destination); close() }) { Text(stringResource(destination.title)) }
            }
            WatchingPage.entries.forEach { page ->
                TextButton(onClick = { workspace.landing(Destination.WATCH, page); close() }) { Text(stringResource(page.title)) }
            }
            TextButton(onClick = { close(); playback.openDocument() }) { Text(stringResource(R.string.open_video)) }
        }
    }
}

internal val WatchingPage.title get() = when (this) {
    WatchingPage.RESUME -> R.string.resume
    WatchingPage.CALENDAR -> R.string.calendar
    WatchingPage.WATCHLIST -> R.string.watchlist
    WatchingPage.FAVORITES -> R.string.favorites
    WatchingPage.SUBSCRIPTIONS -> R.string.subscriptions
    WatchingPage.DOWNLOADS -> R.string.downloads
}

private fun showWatchingPage(values: Map<String, JsonElement>, key: String, auto: Boolean): Boolean =
    when (values.text(key)) {
        "show" -> true
        "hide" -> false
        else -> auto
    }
