@file:OptIn(androidx.tv.material3.ExperimentalTvMaterial3Api::class, androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import android.content.Context
import android.os.SystemClock
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.*
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelStore
import androidx.tv.material3.Icon
import androidx.tv.material3.darkColorScheme
import androidx.tv.material3.lightColorScheme
import androidx.tv.material3.MaterialTheme as TvMaterialTheme
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.*
import com.rex.android.core.nativebridge.RexCoreRepository
import com.rex.android.core.player.PlaybackMediaRequest
import com.rex.android.feature.shared.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

internal enum class TvDestination(val label: Int, val icon: ImageVector) {
    SEARCH(R.string.tv_search, RexIcons.Search), HOME(R.string.tv_home, RexIcons.Home),
    WATCH(R.string.tv_watch, RexIcons.Play), LIBRARY(R.string.tv_libraries, RexIcons.Library),
    DISCOVER(R.string.tv_discover, RexIcons.Discover), SETTINGS(R.string.tv_settings, RexIcons.Settings)
}

internal sealed interface TvRoute {
    data class Main(val destination: TvDestination) : TvRoute
    data class Detail(val card: FeedCard) : TvRoute
    data class SavedTitle(val catalogId: String, val itemId: String, val card: FeedCard) : TvRoute
    data class Collection(val title: String, val cards: List<FeedCard>) : TvRoute
    data class Module(val id: String) : TvRoute
    data class Catalog(val catalog: CatalogView, val parent: MediaItem? = null) : TvRoute
    data class Raw(val share: SmbShare, val path: List<String> = emptyList()) : TvRoute
}

internal data class TvRouteEntry(val token: Int, val route: TvRoute)

class TvWorkspace(context: Context, internal val core: RexCoreRepository) : ViewModel() {
    private val displayPrefs = context.applicationContext.getSharedPreferences("rex-tv", Context.MODE_PRIVATE)
    var cinemaDarkPriority by mutableStateOf(displayPrefs.getBoolean("tv.cinemaDarkPriority", true))
        private set
    internal fun setCinemaDark(value: Boolean) {
        cinemaDarkPriority = value
        displayPrefs.edit().putBoolean("tv.cinemaDarkPriority", value).apply()
    }
    private val models = ViewModelStore()
    private val routeModels = mutableMapOf<Int, ViewModelStore>()
    private fun <T : ViewModel> own(model: T): T = model.also { models.put(model.javaClass.name, model) }
    internal fun <T : ViewModel> routeModel(type: Class<T>, create: () -> T): T {
        val store = routeModels.getOrPut(entry.token) { ViewModelStore() }
        return type.cast(store[type.name]) ?: create().also { store.put(type.name, it) }
    }
    internal val session = own(AppSessionViewModel(core))
    internal val board = own(BoardViewModel(core))
    internal val modules = own(ModuleCatalogViewModel(core))
    internal val discover = own(DiscoverViewModel(core))
    internal val search = own(UnifiedSearchViewModel(core))
    internal val watch = own(WatchFeedViewModel(core))
    internal val library = own(LibrariesViewModel(core))
    internal val raw = own(RawFilesViewModel(core))
    internal val settings = own(SettingsViewModel(core))
    internal val scriptWatch = ScriptWatchStore(context.applicationContext)
    internal val focus = TvFocusStack<Int>()
    private var serial = 0
    private val main = mutableMapOf<TvDestination, TvRouteEntry>()
    private fun mainEntry(destination: TvDestination) =
        main.getOrPut(destination) { TvRouteEntry(++serial, TvRoute.Main(destination)) }
    internal var destination by mutableStateOf(TvDestination.HOME)
        private set
    private val pages = mutableStateListOf(mainEntry(destination))
    internal val entry get() = pages.last()
    internal val nested get() = pages.size > 1
    internal var environmentId by mutableStateOf<String?>(null)
    internal var watching by mutableStateOf(WatchingPage.RESUME)
    internal var notice by mutableStateOf<TvNoticeMessage?>(null)
    internal var showBoardOptions by mutableStateOf(false)
    internal var homeFeedKey: TvHomeFeedKey? = null
    internal var openShareForm by mutableStateOf(false)
    internal var recentSearch by mutableStateOf<TvSearchRequest?>(null)
    internal val discarded = mutableStateListOf<Int>()

    internal fun landing(dest: TvDestination) {
        while (nested) pop()
        destination = dest
        pages[0] = mainEntry(dest)
    }
    internal fun push(route: TvRoute) { pages.add(TvRouteEntry(++serial, route)) }
    internal fun pop() {
        if (!nested) return
        val removed = pages.removeAt(pages.lastIndex)
        focus.remove(removed.token)
        routeModels.remove(removed.token)?.clear()
        discarded.add(removed.token)
    }
    internal fun open(card: FeedCard) { push(TvRoute.Detail(card)) }
    internal fun upRaw(route: TvRoute.Raw, depth: Int) {
        while (nested && (entry.route as? TvRoute.Raw)?.let { it.share.id == route.share.id && it.path.size > depth } == true) pop()
    }
    internal fun switchEnvironment(id: String) {
        environmentId = id
        notice = null
        showBoardOptions = false
        homeFeedKey = null
        focus.clear()
        discarded.addAll(main.values.map { it.token })
        main.clear()
        recentSearch = null
        watching = WatchingPage.RESUME
        board.discard()
        landing(TvDestination.HOME)
        board.refresh(id)
        search.cancel()
        search.history(id)
    }
    fun openLibraries() {
        landing(TvDestination.LIBRARY)
        openShareForm = true
    }
    override fun onCleared() {
        models.clear()
        routeModels.values.forEach(ViewModelStore::clear)
        routeModels.clear()
    }
}

internal data class TvNoticeMessage(val text: String, val actionLabel: String? = null, val undo: (suspend () -> Unit)? = null)
internal data class TvSearchRequest(val query: String, val ai: Boolean, val selection: SearchSelection)
class TvPlaybackActions(
    val catalog: (MediaItem, String?, Boolean, List<MediaItem>) -> Unit,
    val raw: (PlaybackMediaRequest, String) -> Unit,
    val document: () -> Unit,
    val script: (ScriptPlaybackSelection) -> Unit,
)

internal val LocalTvWorkspace = staticCompositionLocalOf<TvWorkspace> { error("TV workspace missing") }
internal val LocalTvPlayback = staticCompositionLocalOf<TvPlaybackActions> { error("TV playback actions missing") }
internal val LocalTvLocale = staticCompositionLocalOf { "en" }

@Composable
fun TvAppRoot(workspace: TvWorkspace, playback: TvPlaybackActions, locale: String, message: String?, consumeMessage: () -> Unit,
              exit: () -> Unit) {
    LaunchedEffect(workspace) {
        workspace.session.refresh()
        workspace.library.refresh()
        workspace.settings.refresh()
        workspace.modules.refresh()
    }
    val session by workspace.session.state.collectAsState()
    val library by workspace.library.state.collectAsState()
    val environment = session.data?.active
    LaunchedEffect(environment?.id) {
        environment?.id?.takeIf { workspace.environmentId != it }?.let {
            workspace.switchEnvironment(it)
            tvRequest { workspace.scriptWatch.load(it) }
        }
    }
    val holder = rememberSaveableStateHolder()
    LaunchedEffect(workspace.discarded.size) {
        workspace.discarded.forEach { holder.removeState(it) }
        workspace.discarded.clear()
    }
    val colors = LocalRexColors.current
    val scheme = if (colors.isDark) darkColorScheme(primary = colors.accent, background = colors.page,
        surface = colors.surface, onSurface = colors.text, onBackground = colors.text)
    else lightColorScheme(primary = colors.accent, background = colors.page, surface = colors.surface,
        onSurface = colors.text, onBackground = colors.text)
    TvMaterialTheme(colorScheme = scheme) {
        CompositionLocalProvider(
            androidx.tv.material3.LocalContentColor provides colors.text,
            LocalTvWorkspace provides workspace,
            LocalTvPlayback provides playback,
            LocalTvLocale provides locale,
        ) {
            TvShell(workspace, session, library.data?.catalogs.orEmpty(), message, consumeMessage, exit, holder)
        }
    }
}

@Composable
private fun TvShell(workspace: TvWorkspace, session: UiState<AppSessionState>, catalogs: List<CatalogView>,
                    message: String?, consumeMessage: () -> Unit, exit: () -> Unit,
                    holder: androidx.compose.runtime.saveable.SaveableStateHolder) {
    val colors = LocalRexColors.current
    val entry = workspace.entry
    val environment = session.data?.active
    val navFocus = remember { FocusRequester() }
    val pageFocus = remember(entry.token) { FocusRequester() }
    val undoFocus = remember { FocusRequester() }
    var undoFocused by remember { mutableStateOf(false) }
    val showRail = entry.route is TvRoute.Main
    val windowFocused = LocalWindowInfo.current.isWindowFocused
    var drawerFocused by remember { mutableStateOf(false) }
    var pageFocused by remember(entry.token) { mutableStateOf(false) }
    var environmentPicker by remember { mutableStateOf(false) }
    var exitAt by remember { mutableLongStateOf(0L) }
    var focusGeneration by remember { mutableIntStateOf(0) }
    val targets = remember(entry.token) { TvFocusTargets { workspace.focus.record(entry.token, it) } }
    var enteringPage by remember(entry.token) { mutableStateOf(true) }
    fun restorePage() {
        enteringPage = true
        focusGeneration++
    }
    // A loading screen may have no focusable children. Wait for registration rather
    // than guessing how many frames the lazy viewport or a data request will take.
    LaunchedEffect(entry.token, focusGeneration, windowFocused, targets.hasTargets, pageFocused, drawerFocused, undoFocused) {
        if (!windowFocused || environmentPicker || undoFocused || !targets.hasTargets) return@LaunchedEffect
        if (!enteringPage && (drawerFocused || pageFocused)) return@LaunchedEffect
        val saved = workspace.focus.target(entry.token)
        withFrameNanos { }
        if (!targets.request(saved)) pageFocus.tryFocus()
        enteringPage = false
    }
    val exitText = stringResource(R.string.tv_exit_rex)
    val pickerText = stringResource(R.string.tv_no_documents)
    LaunchedEffect(message) {
        if (message != null) {
            workspace.notice = TvNoticeMessage(pickerText)
            consumeMessage()
        }
    }
    LaunchedEffect(exitAt, drawerFocused) {
        if (exitAt == 0L) return@LaunchedEffect
        if (drawerFocused) delay(2000)
        exitAt = 0
        if (workspace.notice?.text == exitText) workspace.notice = null
    }
    fun handleBack() {
        if (undoFocused) {
            workspace.notice = null
            restorePage()
            return
        }
        val now = SystemClock.elapsedRealtime()
        when (tvShellBack(environmentPicker, workspace.nested, drawerFocused,
            workspace.destination == TvDestination.HOME, exitAt > 0 && now - exitAt < 2000)) {
            TvShellBack.DISMISS -> environmentPicker = false
            TvShellBack.POP -> workspace.pop()
            TvShellBack.HOME -> {
                workspace.landing(TvDestination.HOME)
                restorePage()
            }
            TvShellBack.FOCUS_DRAWER -> { navFocus.tryFocus() }
            TvShellBack.CONFIRM -> { exitAt = now; workspace.notice = TvNoticeMessage(exitText) }
            TvShellBack.EXIT -> exit()
        }
    }
    BackHandler { handleBack() }
    val notice = workspace.notice
    LaunchedEffect(notice, undoFocused) {
        if (notice != null && !undoFocused) {
            delay(if (notice.undo == null) 3500 else 5500)
            if (workspace.notice === notice) workspace.notice = null
        }
    }
    val scope = rememberCoroutineScope()
    Box(Modifier.fillMaxSize().background(colors.page)) {
        val immersive = when (val route = entry.route) {
            is TvRoute.Detail -> route.card
            is TvRoute.SavedTitle -> route.card
            else -> null
        }
        if (immersive != null && immersive.person == null) TvBackdrop(immersive)
        Box(Modifier.fillMaxSize().testTag(TvTags.ROOT)) {
            Box(Modifier.fillMaxSize().padding(
                start = if (showRail) 104.dp else TvHorizontalSafe,
                end = TvHorizontalSafe,
                top = TvVerticalSafe,
                bottom = TvVerticalSafe,
            )
                .focusRequester(pageFocus).onFocusChanged { pageFocused = it.hasFocus }
                .focusProperties {
                    this.exit = { direction ->
                        when (direction) {
                            FocusDirection.Left -> if (showRail) navFocus else FocusRequester.Cancel
                            FocusDirection.Down -> if (notice?.undo != null) undoFocus else FocusRequester.Cancel
                            FocusDirection.Up, FocusDirection.Right -> FocusRequester.Cancel
                            else -> FocusRequester.Default
                        }
                    }
                }.focusGroup()) {
                CompositionLocalProvider(LocalTvDrawer provides navFocus.takeIf { showRail }, LocalTvFocus provides targets) {
                    holder.SaveableStateProvider(entry.token) {
                        key(entry.token) {
                            when (val route = entry.route) {
                                is TvRoute.Main -> when (route.destination) {
                                    TvDestination.HOME -> TvHome(environment, catalogs, session.error?.message)
                                    TvDestination.DISCOVER -> TvDiscover()
                                    TvDestination.SEARCH -> TvSearch(environment, catalogs)
                                    TvDestination.WATCH -> TvWatching(environment)
                                    TvDestination.LIBRARY -> TvLibraries()
                                    TvDestination.SETTINGS -> TvSettings()
                                }
                                is TvRoute.Detail -> CompositionLocalProvider(
                                    LocalRexColors provides if (route.card.person == null) RexColors.Dark else colors,
                                ) { TvDetail(route.card, targets) }
                                is TvRoute.SavedTitle -> CompositionLocalProvider(LocalRexColors provides RexColors.Dark) {
                                    TvSavedTitle(route, targets)
                                }
                                is TvRoute.Collection -> TvCollection(route.title, route.cards)
                                is TvRoute.Module -> TvModule(route.id, environment)
                                is TvRoute.Catalog -> TvCatalog(route)
                                is TvRoute.Raw -> TvRawFiles(route)
                            }
                        }
                    }
                }
            }
            if (showRail) {
                if (drawerFocused) Box(Modifier.fillMaxSize().background(colors.scrim))
                TvNavigation(workspace.destination, environment, navFocus, drawerFocused,
                    onFocus = {
                        drawerFocused = it
                        if (it) enteringPage = false
                    },
                    onEnvironment = { environmentPicker = true },
                    onSelect = { destination ->
                        workspace.landing(destination)
                        restorePage()
                    })
            }
            if (notice != null) {
                Row(Modifier.align(Alignment.BottomCenter).padding(bottom = TvVerticalSafe).rexOverlaySurface(3).padding(8.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    TvText(notice.text, Modifier.widthIn(max = 540.dp), lines = 2)
                    notice.undo?.let { undo ->
                        DisposableEffect(Unit) { onDispose { undoFocused = false } }
                        TvButton(notice.actionLabel ?: stringResource(R.string.tv_undo), {
                            workspace.notice = null
                            scope.launch { tvRequest { undo() }.error?.let { workspace.notice = TvNoticeMessage(it.message) } }
                        }, Modifier.focusRequester(undoFocus).onFocusChanged { undoFocused = it.isFocused }
                            .focusProperties { up = pageFocus })
                    }
                }
            }
        }
    }
    if (environmentPicker) TvEnvironmentPicker(session.data, catalogs) {
        environmentPicker = false
    }
}

@Composable
private fun TvNavigation(
    current: TvDestination, environment: ViewingEnvironment?, navFocus: FocusRequester,
    expanded: Boolean, onFocus: (Boolean) -> Unit, onEnvironment: () -> Unit,
    onSelect: (TvDestination) -> Unit,
) {
    val colors = LocalRexColors.current
    val width by animateDpAsState(if (expanded) 250.dp else 100.dp,
        if (LocalRexReducedMotion.current) snap() else tween(150), label = "TV navigation")
    var hovered by remember { mutableStateOf<TvDestination?>(null) }
    Column(Modifier.width(width).fillMaxHeight().testTag(TvTags.DRAWER)
        .background(if (expanded) colors.surface else colors.page)
        .onFocusChanged { onFocus(it.hasFocus) }
        .onPreviewKeyEvent {
            val event = it.nativeKeyEvent
            if (event.keyCode != KeyEvent.KEYCODE_DPAD_RIGHT) false else {
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) onSelect(hovered ?: current)
                true
            }
        }
        .focusProperties {
            left = FocusRequester.Cancel
            up = FocusRequester.Cancel
            down = FocusRequester.Cancel
        }.focusGroup()
        .verticalScroll(rememberScrollState())
        .padding(start = 40.dp, end = 8.dp, top = TvVerticalSafe + 8.dp, bottom = TvVerticalSafe + 8.dp),
        verticalArrangement = Arrangement.spacedBy(7.dp)) {
        val envLabel = environment?.name ?: stringResource(R.string.tv_environment)
        TvNavItem(envLabel, expanded, false, Modifier.onFocusChanged { if (it.isFocused) hovered = null },
            id = "environment", onClick = onEnvironment) {
            EnvironmentAvatar(environment?.avatarId, envLabel, Modifier.size(32.dp))
        }
        Spacer(Modifier.height(8.dp))
        TvDestination.entries.forEach { destination ->
            val selected = current == destination
            val label = stringResource(destination.label)
            if (destination == TvDestination.SETTINGS) Spacer(Modifier.height(10.dp))
            TvNavItem(label, expanded, selected, Modifier
                .then(if (selected) Modifier.focusRequester(navFocus) else Modifier)
                .onFocusChanged { if (it.isFocused) hovered = destination },
                destination.name, onClick = { onSelect(destination) }) {
                Icon(destination.icon, label, Modifier.size(23.dp), tint = LocalRexColors.current.text)
            }
        }
    }
}

@Composable
private fun TvNavItem(label: String, expanded: Boolean, selected: Boolean, modifier: Modifier = Modifier,
                      id: String, onClick: () -> Unit, icon: @Composable () -> Unit) {
    TvTile("nav:$id", modifier.fillMaxWidth().height(48.dp), selected, focusedScale = 1.04f,
        corner = 12.dp, onClick = onClick, highlight = true, flat = true) {
        if (selected) Spacer(Modifier.align(Alignment.CenterStart).size(3.dp, 20.dp).background(TvFocusBlue))
        Row(Modifier.fillMaxSize().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.width(36.dp), contentAlignment = Alignment.Center) { icon() }
            if (expanded) TvText(label, Modifier.padding(start = 10.dp), LocalRexTypography.current.bodyStrong, lines = 1)
        }
    }
}

@Composable
private fun TvEnvironmentPicker(state: AppSessionState?, catalogs: List<CatalogView>, close: () -> Unit) {
    val workspace = LocalTvWorkspace.current
    val home by workspace.board.state.collectAsState()
    val active = state?.active
    TvDialog(stringResource(R.string.tv_environment), close) {
        state?.environments.orEmpty().forEach { entry ->
            TvButton(entry.name, { workspace.session.select(entry.id); close() }, Modifier.fillMaxWidth(),
                id = entry.id, selected = entry.id == active?.id)
        }
        if (active != null && home.data?.environmentId == active.id) {
            TvButton(stringResource(R.string.tv_home_options), {
                workspace.landing(TvDestination.HOME)
                workspace.showBoardOptions = true
                close()
            }, Modifier.fillMaxWidth(), id = "home-options")
            TvTitle(stringResource(R.string.tv_pick_board))
            home.data?.boards.orEmpty().forEach { board ->
                TvButton(board.name, { workspace.session.activateBoard(active, board.id); close() },
                    Modifier.fillMaxWidth(), id = board.id, selected = board.id == active.activeBoardId)
            }
        }
        if (catalogs.isEmpty()) TvCaption(stringResource(R.string.tv_empty_libraries))
    }
}
