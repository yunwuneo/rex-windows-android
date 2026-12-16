package com.rex.android.feature.mobile

import android.content.Context
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.*
import com.rex.android.core.model.ServiceConfig
import com.rex.android.core.player.DeviceCapabilityProber
import com.rex.android.core.player.EngineCapabilities
import com.rex.android.feature.shared.*
import com.rex.android.feature.shared.R as SharedR
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*

internal enum class PreferencePage(val title: Int) {
    PRO(R.string.pro), CACHE(R.string.cache), BACKUP(R.string.sync_backup), TRAKT(R.string.trakt),
    PLAYBACK(R.string.playback), PICTURE_SOUND(R.string.picture_sound), CONTROLS(R.string.controls), AI_SUBTITLES(R.string.ai_subtitles),
    AGGREGATION(R.string.aggregated_data), MODULES(R.string.modules), INTERFACE(R.string.interface_settings),
    REMINDERS(R.string.reminders), PROXY(R.string.reverse_proxy), SELF_HOSTED(R.string.self_hosted),
    LICENSE(R.string.licensing), FEEDBACK(R.string.feedback), ONBOARDING(R.string.onboarding), ABOUT(R.string.about)
}

private val settingsGroups = listOf(
    R.string.general to listOf(PreferencePage.PRO, PreferencePage.CACHE, PreferencePage.BACKUP, PreferencePage.TRAKT),
    R.string.playback_experience to listOf(PreferencePage.PLAYBACK, PreferencePage.PICTURE_SOUND, PreferencePage.CONTROLS, PreferencePage.AI_SUBTITLES),
    R.string.preferences to listOf(PreferencePage.AGGREGATION, PreferencePage.MODULES, PreferencePage.INTERFACE),
    R.string.services to listOf(PreferencePage.REMINDERS, PreferencePage.PROXY, PreferencePage.SELF_HOSTED),
    R.string.app to listOf(PreferencePage.LICENSE, PreferencePage.FEEDBACK, PreferencePage.ONBOARDING),
    R.string.about to listOf(PreferencePage.ABOUT)
)

object MobilePlatformPreferences {
    private const val store = "rex_mobile"
    private const val autoPip = "auto_pip"
    fun autoPictureInPicture(context: Context): Boolean = context.getSharedPreferences(store, Context.MODE_PRIVATE).getBoolean(autoPip, false)
    fun setAutoPictureInPicture(context: Context, enabled: Boolean) {
        context.getSharedPreferences(store, Context.MODE_PRIVATE).edit().putBoolean(autoPip, enabled).apply()
    }
}

@Composable
internal fun SettingsScreen() {
    val workspace = LocalWorkspace.current
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(18.dp)) {
        item { ScreenTitle(stringResource(R.string.settings)) }
        settingsGroups.forEach { (title, pages) ->
            item {
                SectionTitle(stringResource(title), Modifier.padding(bottom = 8.dp))
                Card(Modifier.fillMaxWidth()) {
                    pages.forEachIndexed { index, page ->
                        ListItem(headlineContent = { Text(stringResource(page.title)) }, trailingContent = { Secondary("›") },
                            modifier = Modifier.clickable { workspace.navigate(MobileRoute.Preferences(page)) })
                        if (index < pages.lastIndex) HorizontalDivider(color = LocalRexColors.current.line)
                    }
                }
            }
        }
    }
}

@Composable
internal fun ProfileScreen() {
    val workspace = LocalWorkspace.current
    val playback = LocalPlay.current
    val session by workspace.session.state.collectAsState()
    val state by workspace.settings.state.collectAsState()
    val prefs = state.data?.settings.orEmpty().associate { it.key to it.value }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            ScreenTitle(stringResource(R.string.profile))
            session.data?.active?.name?.let { Secondary(it) }
        }
        item {
            Card(Modifier.fillMaxWidth()) {
                listOf(R.string.settings to { workspace.landing(Destination.SETTINGS) },
                    R.string.open_video to playback.openDocument,
                    R.string.sync_backup to { workspace.navigate(MobileRoute.Preferences(PreferencePage.BACKUP)) },
                    R.string.about to { workspace.navigate(MobileRoute.Preferences(PreferencePage.ABOUT)) }).forEach { action ->
                    ListItem(headlineContent = { Text(stringResource(action.first)) }, trailingContent = { Secondary("›") },
                        modifier = Modifier.clickable(onClick = action.second))
                }
            }
        }
        item { AppearancePreferences(prefs, workspace.settings, short = true) }
        item { LoadFeedback(state) { workspace.settings.refresh() } }
    }
}

@Composable
internal fun PreferenceScreen(page: PreferencePage) {
    val workspace = LocalWorkspace.current
    val vm = workspace.settings
    val state by vm.state.collectAsState()
    val values = state.data?.settings.orEmpty().associate { it.key to it.value }
    val service = state.data?.services.orEmpty()
    LaunchedEffect(page) { vm.refresh() }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(LocalRexSpacing.current.pageHorizontal),
        verticalArrangement = Arrangement.spacedBy(10.dp)) {
        ScreenTitle(stringResource(page.title))
        LoadFeedback(state) { vm.refresh() }
        when (page) {
            PreferencePage.PRO -> {
                val license = service.firstOrNull { it.serviceKind == "pro_license" }
                Secondary(stringResource(if (license?.hasSecret == true) R.string.configured else R.string.licensing))
                Button(onClick = { workspace.navigate(MobileRoute.Preferences(PreferencePage.LICENSE)) }) { Text(stringResource(R.string.licensing)) }
            }
            PreferencePage.CACHE -> CachePreferences(vm)
            PreferencePage.BACKUP -> BackupPreferences(vm, values)
            PreferencePage.TRAKT -> ServicePreferences("trakt", "trakt", service)
            PreferencePage.PLAYBACK -> PlaybackPreferences(values, vm)
            PreferencePage.PICTURE_SOUND -> PictureSoundPreferences(values, vm)
            PreferencePage.CONTROLS -> {
                NumericPreference(R.string.default_speed, "controls.defaultRate", values, listOf(.5, .75, 1, 1.25, 1.5, 1.75, 2), vm)
                NumericPreference(R.string.long_press_speed, "controls.longPressRate", values, listOf(1.5, 2, 2.5, 3), vm)
                NumericPreference(R.string.rewind, "controls.seekBackwardSecs", values, listOf(5, 10, 15, 30), vm)
                NumericPreference(R.string.forward, "controls.seekForwardSecs", values, listOf(5, 10, 15, 30), vm)
            }
            PreferencePage.AI_SUBTITLES -> ServicePreferences("ai_subtitles", "ai_subtitles", service)
            PreferencePage.AGGREGATION -> {
                val catalogs by workspace.libraries.state.collectAsState()
                ChoiceField(stringResource(R.string.primary_catalog), catalogs.data?.catalogs.orEmpty().map { it.id to it.name },
                    values.text("library.defaultCatalogId")) { vm.set("library.defaultCatalogId", JsonPrimitive(it)) }
                ChoiceField(stringResource(R.string.source), listOf("drivemby" to "Drivemby", "tmdb" to "TMDB", "rexscript" to "RexScript"),
                    values.text("data.primarySource")) { vm.set("data.primarySource", JsonPrimitive(it)) }
                BooleanPreference(R.string.thumbnail_grid, "data.useServerThumbnails", values, vm)
            }
            PreferencePage.MODULES -> ModulePreferences()
            PreferencePage.INTERFACE -> AppearancePreferences(values, vm)
            PreferencePage.REMINDERS -> {
                BooleanPreference(R.string.notifications, "reminders.enabled", values, vm)
                BooleanPreference(R.string.airing, "reminders.notifyOnAirDate", values, vm)
                BooleanPreference(R.string.on_delivery, "reminders.notifyOnLibraryArrival", values, vm)
                NumericPreference(R.string.advance_minutes, "reminders.advanceMinutes", values, listOf(0, 5, 15, 30, 60), vm)
            }
            PreferencePage.PROXY -> {
                BooleanPreference(R.string.enabled, "proxy.enabled", values, vm)
                val activeProxyId = selectReverseProxyConfig(service, "proxy:mobile")?.serviceId ?: "proxy:mobile"
                ServicePreferences("reverse_proxy", activeProxyId, service)
            }
            PreferencePage.SELF_HOSTED -> ServicePreferences("self_hosted_sub", "self_hosted_sub", service)
            PreferencePage.LICENSE -> ServicePreferences("pro_license", "pro_license", service)
            PreferencePage.FEEDBACK -> FeedbackPreferences()
            PreferencePage.ONBOARDING -> {
                Text(stringResource(R.string.empty_library))
                PortNoticeCard()
                Button(onClick = { workspace.landing(Destination.LIBRARY) }) { Text(stringResource(R.string.connect)) }
                BooleanPreference(R.string.onboarding_done, "onboarding.completed", values, vm)
            }
            PreferencePage.ABOUT -> {
                val about by produceState(UiState<JsonObject>(loading = true)) { value = viewRequest { vm.about() } }
                LoadFeedback(about)
                Text("Rex", style = LocalRexTypography.current.hero)
                about.data?.let { data ->
                    listOf("appVersion", "platform", "arch", "rexScriptVersion", "libmpvApiVersion").forEach { key ->
                        data.string(key)?.takeIf { it.isNotBlank() }?.let { Secondary(it) }
                    }
                }
                PortNoticeCard()
                LocalAppUpdater.current?.let { MobileAppUpdates(it) }
            }
        }
    }
}

@Composable
private fun PortNoticeCard() {
    Surface(
        Modifier.fillMaxWidth(),
        shape = LocalRexShapes.current.card,
        color = LocalRexColors.current.surface,
        border = BorderStroke(1.dp, LocalRexColors.current.line),
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(stringResource(SharedR.string.port_notice_title), style = LocalRexTypography.current.bodyStrong)
            Secondary(stringResource(SharedR.string.port_notice_body))
        }
    }
}

@Composable
private fun MobileAppUpdates(updater: AppUpdaterController) {
    val state by updater.state.collectAsState()
    val channels = appUpdateChannels()
    val channelLabel = stringResource(SharedR.string.update_channel)
    HorizontalDivider(Modifier.padding(vertical = 6.dp))
    Text(channelLabel, style = LocalRexTypography.current.bodyStrong)
    if (state.busy) {
        OutlinedButton(onClick = {}, enabled = false) { Text(channels.first { it.first == state.channel }.second) }
    } else {
        ChoiceField(channelLabel, channels, state.channel, updater::setChannel)
    }
    Button(onClick = updater::checkForUpdates, enabled = state.tokenConfigured && !state.busy) {
        Text(stringResource(SharedR.string.update_check))
    }
    appUpdateStatus(state)?.let {
        if (state.phase == AppUpdatePhase.Error) Text(it, color = MaterialTheme.colorScheme.error) else Secondary(it)
    }
    when (state.phase) {
        AppUpdatePhase.Available -> {
            if (state.critical) Text(stringResource(SharedR.string.update_critical), color = MaterialTheme.colorScheme.error)
            if (state.changelog.isNotBlank()) Text(state.changelog, style = LocalRexTypography.current.body)
            Button(onClick = updater::downloadAndInstall) { Text(stringResource(SharedR.string.update_download_install)) }
        }
        AppUpdatePhase.Downloading -> {
            val fraction = state.downloadFraction
            if (fraction == null) LinearProgressIndicator(Modifier.fillMaxWidth())
            else LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth())
        }
        AppUpdatePhase.PermissionRequired -> {
            Button(onClick = updater::openInstallPermissionSettings) { Text(stringResource(SharedR.string.update_open_settings)) }
            OutlinedButton(onClick = updater::retryInstall) { Text(stringResource(SharedR.string.update_install)) }
        }
        AppUpdatePhase.ReadyToInstall -> {
            Button(onClick = updater::retryInstall) { Text(stringResource(SharedR.string.update_install)) }
        }
        AppUpdatePhase.Error -> {
            if (state.downloadedSha256 != null) {
                OutlinedButton(onClick = updater::retryInstall) { Text(stringResource(SharedR.string.update_install)) }
            }
        }
        else -> Unit
    }
    if (!state.tokenConfigured || state.phase == AppUpdatePhase.Error) {
        Secondary(stringResource(SharedR.string.update_portal_hint, state.portalUrl))
    }
}

@Composable
internal fun SettingSwitch(label: String, checked: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(label, Modifier.weight(1f), style = LocalRexTypography.current.body)
        Switch(checked = checked, onCheckedChange = onChange, enabled = enabled)
    }
}

internal fun Map<String, JsonElement>.text(key: String) = (get(key) as? JsonPrimitive)?.contentOrNull
internal fun Map<String, JsonElement>.flag(key: String, default: Boolean = false) = (get(key) as? JsonPrimitive)?.booleanOrNull ?: default
internal fun Map<String, JsonElement>.number(key: String, default: Float) = (get(key) as? JsonPrimitive)?.floatOrNull ?: default

@Composable
private fun BooleanPreference(label: Int, key: String, values: Map<String, JsonElement>, vm: SettingsViewModel) =
    SettingSwitch(stringResource(label), values.flag(key)) { vm.set(key, JsonPrimitive(it)) }

@Composable
private fun NumericPreference(label: Int, key: String, values: Map<String, JsonElement>, options: List<Number>, vm: SettingsViewModel) {
    Text(stringResource(label))
    val current = values.number(key, options.first().toFloat())
    ChoiceField(stringResource(label), options.map { it to it.toString() }, options.firstOrNull { it.toFloat() == current }) {
        vm.set(key, JsonPrimitive(it))
    }
}
@Composable
private fun EnumPreference(label: Int, key: String, values: Map<String, JsonElement>, options: List<Pair<String, Int>>, vm: SettingsViewModel) {
    Text(stringResource(label))
    ChoiceField(stringResource(label), options.map { it.first to stringResource(it.second) }, values.text(key)) { vm.set(key, JsonPrimitive(it)) }
}

@Composable
private fun AppearancePreferences(values: Map<String, JsonElement>, vm: SettingsViewModel, short: Boolean = false) {
    EnumPreference(R.string.theme, "appearance.theme", values, listOf("system" to R.string.system, "dark" to R.string.dark, "light" to R.string.light), vm)
    Text(stringResource(R.string.language))
    val language = if (values.text("appearance.language") == "zh-CN") "zh-Hans" else values.text("appearance.language")
    ChoiceField(stringResource(R.string.language), listOf("zh-Hans" to "简体中文", "en" to "English"), language) {
        vm.set("appearance.language", JsonPrimitive(it))
    }
    if (!short) {
        EnumPreference(R.string.reduced_motion, "interface.reducedMotion", values,
            listOf("system" to R.string.system, "on" to R.string.on, "off" to R.string.off), vm)
        BooleanPreference(R.string.reduced_transparency, "interface.reducedTransparency", values, vm)
        BooleanPreference(R.string.restore_last_tab, "interface.restoreLastTab", values, vm)
        val visibility = listOf("auto" to R.string.automatic, "show" to R.string.show, "hide" to R.string.hide)
        EnumPreference(R.string.subscriptions, "interface.sidebarShowSubscription", values, visibility, vm)
        EnumPreference(R.string.downloads, "interface.sidebarShowDownload", values, visibility, vm)
    }
}

@Composable
private fun PlaybackPreferences(values: Map<String, JsonElement>, vm: SettingsViewModel) {
    val context = LocalContext.current
    val available = mpvAvailable()
    val probe = remember(context) { DeviceCapabilityProber(context.applicationContext) }
    DisposableEffect(probe) { onDispose { probe.close() } }
    val capabilities by probe.capabilities.collectAsState()
    val engine = values.text("player.androidEngine") ?: "auto"
    SectionTitle(stringResource(R.string.engine))
    listOf("auto" to stringResource(R.string.automatic), "media3" to "Media3", "libmpv" to "libmpv").forEach { (value, title) ->
        val enabled = value != "libmpv" || available
        Row(verticalAlignment = Alignment.CenterVertically) {
            RadioButton(engine == value, { vm.set("player.androidEngine", JsonPrimitive(value)) }, enabled = enabled)
            Column { Text(title); if (!enabled) Secondary(stringResource(R.string.unavailable)) }
        }
    }
    DeviceBadges(capabilities)
    if (engine != "libmpv") {
        EnumPreference(R.string.frame_rate, "player.autoFrameRate", values,
            listOf("off" to R.string.off, "seamless" to R.string.seamless, "always" to R.string.always), vm)
        SettingSwitch(stringResource(R.string.passthrough), values.flag("audio.passthrough"), capabilities.supportsAudioPassthrough) {
            vm.set("audio.passthrough", JsonPrimitive(it))
        }
    }
    if (engine != "media3" && available) {
        ChoiceField(stringResource(R.string.hardware_decoding),
            listOf("auto" to stringResource(R.string.automatic), "mediacodec-copy" to "MediaCodec (copy)",
                "mediacodec" to "MediaCodec", "no" to stringResource(R.string.off)),
            values.text("player.hwdec") ?: "auto") { vm.set("player.hwdec", JsonPrimitive(it)) }
        Text(stringResource(R.string.audio_output))
        val outputs = listOf("auto" to stringResource(R.string.automatic), "audiotrack" to "AudioTrack", "opensles" to "OpenSL ES", "aaudio" to "AAudio")
        ChoiceField(stringResource(R.string.audio_output), outputs, values.text("audio.engine")) { vm.set("audio.engine", JsonPrimitive(it)) }
    }
    BooleanPreference(R.string.startup_hud, "player.showStartupSpecHud", values, vm)
    BooleanPreference(R.string.startup_animation, "player.startupLoadingAnimation", values, vm)
    BooleanPreference(R.string.timeline_preview, "player.timelinePreview", values, vm)
    var pip by remember { mutableStateOf(MobilePlatformPreferences.autoPictureInPicture(context)) }
    SettingSwitch(stringResource(R.string.pip_auto), pip) { pip = it; MobilePlatformPreferences.setAutoPictureInPicture(context, it) }
    EnumPreference(R.string.skip_intro, "player.skipIntroMode", values,
        listOf("off" to R.string.off, "manual" to R.string.manual, "auto" to R.string.automatic), vm)
    EnumPreference(R.string.skip_credits, "player.skipCreditsMode", values,
        listOf("off" to R.string.off, "manual" to R.string.manual, "auto" to R.string.automatic), vm)
}

@Composable
internal fun DeviceBadges(capabilities: EngineCapabilities) {
    val badges = capabilities.hdrFormats + buildSet {
        if (capabilities.supportsAudioPassthrough) add(stringResource(R.string.passthrough))
        if (capabilities.supportsAutoFrameRate) add("AFR")
    }
    if (badges.isNotEmpty()) Secondary(badges.joinToString(" · "))
}

@Composable
private fun PictureSoundPreferences(values: Map<String, JsonElement>, vm: SettingsViewModel) {
    EnumPreference(R.string.video_fit, "video.aspectMode", values, listOf("fit" to R.string.fit, "fill" to R.string.fill,
        "stretch" to R.string.stretch, "original" to R.string.original), vm)
    SectionTitle(stringResource(R.string.subtitles))
    SliderSetting(R.string.subtitle_size, "subtitle.fontSize", values, 42f, 12f..72f, vm, true)
    SliderSetting(R.string.subtitle_outline, "subtitle.strokeWidth", values, 2f, 0f..6f, vm)
    SliderSetting(R.string.subtitle_position, "subtitle.positionY", values, 90f, 0f..100f, vm, true)
    SliderSetting(R.string.subtitle_background, "subtitle.bgOpacity", values, 0f, 0f..1f, vm)
    val colors = listOf("#FFFFFF", "#FFD166", "#9AB5FF", "#F2F5FA")
    ChoiceField(stringResource(R.string.subtitle_color), colors.map { it to it }, values.text("subtitle.color")) {
        vm.set("subtitle.color", JsonPrimitive(it))
    }
    if (values.text("player.androidEngine") != "media3") {
        SettingSwitch(stringResource(R.string.override_ass), !values.flag("subtitle.useEmbeddedStyle", true)) {
            vm.set("subtitle.useEmbeddedStyle", JsonPrimitive(!it))
        }
        SliderSetting(R.string.subtitle_scale, "subtitle.imageScale", values, 1f, .5f..2f, vm)
    }
    SectionTitle(stringResource(R.string.danmu))
    BooleanPreference(R.string.danmu, "danmu.enabled", values, vm)
    SliderSetting(R.string.danmu_opacity, "danmu.opacity", values, .85f, .1f..1f, vm)
    var keywords by remember { mutableStateOf(false) }
    TextButton(onClick = { keywords = true }) { Text(stringResource(R.string.danmu_keywords)) }
    if (keywords) DialogText(stringResource(R.string.danmu_keywords), stringResource(R.string.danmu_keywords),
        (values["danmu.keywordFilters"] as? JsonArray).orEmpty().joinToString(", ") { (it as? JsonPrimitive)?.content.orEmpty() },
        onDismiss = { keywords = false }) { input ->
        vm.set("danmu.keywordFilters", JsonArray(input.split(',').mapNotNull { it.trim().takeIf(String::isNotEmpty)?.let(::JsonPrimitive) }))
    }
}

@Composable
private fun SliderSetting(title: Int, key: String, values: Map<String, JsonElement>, default: Float,
                          range: ClosedFloatingPointRange<Float>, vm: SettingsViewModel, integer: Boolean = false) {
    val prior = values.number(key, default).coerceIn(range)
    var current by remember(prior) { mutableFloatStateOf(prior) }
    Text(stringResource(title) + " · " + if (integer) current.roundToInt().toString() else "%.2f".format(current))
    Slider(current, { current = it }, onValueChangeFinished = {
        vm.set(key, if (integer) JsonPrimitive(current.roundToInt()) else JsonPrimitive(current.toDouble()))
    }, valueRange = range)
}

@Composable
private fun CachePreferences(vm: SettingsViewModel) {
    var revision by remember { mutableIntStateOf(0) }
    var confirm by remember { mutableStateOf<String?>(null) }
    val data by produceState(UiState<JsonObject>(loading = true), revision) { value = viewRequest { vm.cacheStats() } }
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    LoadFeedback(data) { revision++ }
    data.data?.let { stats ->
        Secondary(stringResource(R.string.cache_total) + " · " + readableBytes(stats.string("totalBytes")))
        stats["categories"].objects().forEach { entry ->
            val category = entry.string("category").orEmpty()
            ListItem(headlineContent = { Text(category) }, supportingContent = { Secondary(readableBytes(entry.string("sizeBytes"))) },
                trailingContent = { TextButton(onClick = { confirm = category }) { Text(stringResource(R.string.clear)) } })
        }
    }
    val category = confirm
    if (category != null) AlertDialog(onDismissRequest = { confirm = null }, text = { Text(stringResource(R.string.cache_confirm)) },
        confirmButton = { TextButton(onClick = {
            confirm = null
            scope.launch {
                val result = viewRequest { vm.clearCache(category, false) }
                result.error?.let { snackbar.showSnackbar(it.message) }
                revision++
            }
        }) { Text(stringResource(R.string.clear)) } },
        dismissButton = { TextButton(onClick = { confirm = null }) { Text(stringResource(R.string.cancel)) } })
}

private fun readableBytes(raw: String?): String {
    val bytes = raw?.toLongOrNull() ?: return "—"
    return if (bytes < 1024 * 1024) "${bytes / 1024} KiB" else "%.1f MiB".format(bytes / 1048576.0)
}

@Composable
private fun BackupPreferences(vm: SettingsViewModel, values: Map<String, JsonElement>) {
    BooleanPreference(R.string.sync_boards, "sync.includeBoards", values, vm)
    BooleanPreference(R.string.sync_settings, "sync.includeSettings", values, vm)
    BooleanPreference(R.string.sync_watch_state, "sync.includeWatchState", values, vm)
    val export = ExportDocument { vm.export() }
    val import = ImportDocument(arrayOf("application/json", "text/plain"), 4_194_304) { _, data -> vm.import(data) }
    OutlinedButton(onClick = import) { Text(stringResource(R.string.backup_import)) }
    OutlinedButton(onClick = { export("rex-backup.json") }) { Text(stringResource(R.string.backup_export)) }
}

@Composable
private fun ModulePreferences() {
    val workspace = LocalWorkspace.current
    val state by workspace.modules.state.collectAsState()
    var key by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    TextButton(onClick = { workspace.navigate(MobileRoute.Modules) }) { Text(stringResource(R.string.modules)) }
    OutlinedTextField(key, { key = it }, label = { Text(stringResource(R.string.api_key)) },
        placeholder = { if (state.data?.tmdbReady == true) Text("••••••") },
        visualTransformation = PasswordVisualTransformation(), singleLine = true)
    Button(enabled = key.isNotBlank(), onClick = { scope.launch {
        val result = viewRequest { workspace.core.configureTmdb(buildJsonObject { put("apiKeyAction", "set"); put("apiKey", key) }) }
        result.error?.let { snackbar.showSnackbar(it.message) }
        if (result.data != null) { key = ""; workspace.modules.refresh() }
    } }) { Text(stringResource(R.string.save)) }
}

@Composable
private fun ServicePreferences(kind: String, id: String, services: List<ServiceConfig>) {
    val vm = LocalWorkspace.current.settings
    val existing = services.firstOrNull { it.serviceId == id }
    val config = existing?.config.asObject()
    val addressKey = when (kind) {
        "ai_subtitles" -> "baseUrl"
        "reverse_proxy" -> "proxyUrl"
        "self_hosted_sub" -> "serverUrl"
        else -> null
    }
    val userKey = when (kind) {
        "trakt", "self_hosted_sub", "reverse_proxy" -> "username"
        "pro_license" -> "email"
        "ai_subtitles" -> "model"
        else -> null
    }
    var address by remember(existing?.serviceId, existing?.rev) { mutableStateOf(addressKey?.let(config::string).orEmpty()) }
    var username by remember(existing?.serviceId, existing?.rev) { mutableStateOf(userKey?.let(config::string).orEmpty()) }
    var secret by remember(id) { mutableStateOf("") }
    var enabled by remember(existing?.serviceId, existing?.rev) { mutableStateOf(config.flag(if (kind == "pro_license") "active" else "enabled")) }
    var applyToExternal by remember(existing?.serviceId, existing?.rev) {
        mutableStateOf(if (kind == "reverse_proxy") (if (existing == null) true else config.flag("applyToExternal")) else false)
    }
    var saving by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    val ok = stringResource(R.string.connection_ok)
    val savedMessage = stringResource(R.string.service_saved)
    if (addressKey != null) OutlinedTextField(address, { address = it }, label = { Text(stringResource(R.string.url)) },
        placeholder = if (kind == "reverse_proxy") ({ Text(stringResource(R.string.proxy_url_placeholder)) }) else null,
        singleLine = true)
    if (userKey != null) OutlinedTextField(username, { username = it },
        label = { Text(stringResource(if (kind == "ai_subtitles") R.string.model else R.string.username)) }, singleLine = true)
    OutlinedTextField(secret, { secret = it }, label = { Text(stringResource(R.string.secret)) },
        placeholder = { if (existing?.hasSecret == true) Text(existing.maskedHint ?: "••••••") },
        visualTransformation = PasswordVisualTransformation(), singleLine = true)
    SettingSwitch(stringResource(R.string.enabled), enabled) { enabled = it }
    if (kind == "reverse_proxy") {
        SettingSwitch(stringResource(R.string.proxy_apply_to_external), applyToExternal) { applyToExternal = it }
        Secondary(stringResource(R.string.proxy_scope_hint))
    }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Button(enabled = !saving, onClick = {
            scope.launch {
                saving = true
                try {
                    val request = buildServiceSaveRequest(
                        serviceId = id,
                        serviceKind = kind,
                        existing = existing,
                        addressKey = addressKey,
                        address = address,
                        userKey = userKey,
                        username = username,
                        secret = secret,
                        enabled = enabled,
                        applyToExternal = applyToExternal,
                    )
                    val error = viewRequest { vm.saveService(request) }.error
                    if (error != null) {
                        snackbar.showSnackbar(error.message)
                    } else {
                        secret = ""
                        snackbar.showSnackbar(savedMessage)
                    }
                } finally {
                    saving = false
                }
            }
        }) { Text(stringResource(R.string.save)) }
        if (existing != null && kind != "pro_license") OutlinedButton(enabled = !saving, onClick = { scope.launch {
            val result = viewRequest { vm.testService(id) }
            snackbar.showSnackbar(result.error?.message ?: result.data.asObject().string("message") ?: ok)
        } }) { Text(stringResource(R.string.test_connection)) }
    }
}

@Composable
private fun FeedbackPreferences() {
    val workspace = LocalWorkspace.current
    var title by remember { mutableStateOf("") }
    var text by remember { mutableStateOf("") }
    var revision by remember { mutableIntStateOf(0) }
    val existing by produceState(emptyList<JsonObject>(), revision) {
        value = viewRequest { workspace.core.feedback().objects() }.data.orEmpty()
    }
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    val saved = stringResource(R.string.feedback_saved)
    OutlinedTextField(title, { title = it }, label = { Text(stringResource(R.string.report_title)) }, singleLine = true)
    OutlinedTextField(text, { text = it }, label = { Text(stringResource(R.string.report_body)) }, minLines = 3)
    Button(enabled = title.isNotBlank() && text.isNotBlank(), onClick = { scope.launch {
        val result = viewRequest { workspace.core.saveFeedback(title.trim(), text.trim()) }
        if (result.data != null) { title = ""; text = ""; revision++ }
        snackbar.showSnackbar(result.error?.message ?: saved)
    } }) { Text(stringResource(R.string.save_feedback)) }
    existing.forEach { entry -> entry.string("title")?.let { Secondary(it) } }
}
