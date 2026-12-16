@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import android.media.AudioFormat
import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.*
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.LocalRexColors
import com.rex.android.core.designsystem.LocalRexShapes
import com.rex.android.core.designsystem.LocalRexTypography
import com.rex.android.core.model.ServiceConfig
import com.rex.android.core.player.DeviceCapabilityProber
import com.rex.android.core.player.EngineCapabilities
import com.rex.android.feature.shared.*
import com.rex.android.feature.shared.R as SharedR
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

private enum class TvSettingsGroup(val label: Int) {
    PLAYBACK(R.string.tv_playback), AV(R.string.tv_av), OVERLAYS(R.string.tv_settings_subtitles_danmu),
    INTERFACE(R.string.tv_interface_group), CACHE(R.string.tv_cache), SERVICES(R.string.tv_services)
}

private val LocalSettingsFocus = compositionLocalOf<TvFocusTargets?> { null }

internal fun Map<String, JsonElement>.tvString(key: String) = (get(key) as? JsonPrimitive)?.contentOrNull
internal fun Map<String, JsonElement>.tvBool(key: String, default: Boolean = false) =
    (get(key) as? JsonPrimitive)?.booleanOrNull ?: default
internal fun Map<String, JsonElement>.tvNumber(key: String, default: Float) =
    (get(key) as? JsonPrimitive)?.floatOrNull?.takeIf { it.isFinite() } ?: default

@Composable
internal fun TvSettings() {
    val workspace = LocalTvWorkspace.current
    val vm = workspace.settings
    val state by vm.state.collectAsState()
    val context = LocalContext.current
    val prober = remember(context.applicationContext) { DeviceCapabilityProber(context.applicationContext) }
    DisposableEffect(prober) { onDispose(prober::close) }
    val capabilities by prober.capabilities.collectAsState()
    val mpv = mpvAvailable()
    val values = state.data?.settings.orEmpty().associate { it.key to it.value }
    var group by rememberSaveable { mutableStateOf(TvSettingsGroup.PLAYBACK) }
    val activeGroup by rememberUpdatedState(group)
    var lastRows by rememberSaveable {
        mutableStateOf(ArrayList(TvSettingsGroup.entries.map { "" }))
    }
    val rightTargets = remember {
        TvFocusTargets { id ->
            val index = activeGroup.ordinal
            if (lastRows[index] != id) lastRows = ArrayList(lastRows).apply { set(index, id) }
        }
    }
    val rightPane = remember { FocusRequester() }
    val categories = remember { TvSettingsGroup.entries.map { FocusRequester() } }
    val holder = rememberSaveableStateHolder()
    var rightFocused by remember { mutableStateOf(false) }
    fun enter() {
        if (!rightTargets.request(lastRows[group.ordinal])) rightPane.tryFocus()
    }
    fun returnToCategory() {
        categories[group.ordinal].tryFocus()
    }
    BackHandler(enabled = rightFocused, onBack = ::returnToCategory)
    LaunchedEffect(Unit) { vm.refresh() }
    Row(Modifier.fillMaxSize().padding(horizontal = 10.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        val colors = LocalRexColors.current
        Column(Modifier.width(232.dp).fillMaxHeight().testTag(TvTags.SETTINGS_LEFT)
            .focusGroup().verticalScroll(rememberScrollState()).padding(horizontal = 4.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)) {
            TvTitle(stringResource(R.string.tv_settings), page = true)
            Spacer(Modifier.height(4.dp))
            TvSettingsGroup.entries.forEachIndexed { index, entry ->
                val selected = entry == group
                TvTile("settings:$entry", Modifier.fillMaxWidth().heightIn(min = 48.dp)
                    .focusRequester(categories[index]).onFocusChanged { if (it.isFocused) group = entry }
                    .tvBrowseEdges(last = false).focusProperties {
                        up = categories.getOrNull(index - 1) ?: FocusRequester.Cancel
                        down = categories.getOrNull(index + 1) ?: FocusRequester.Cancel
                    }.onPreviewKeyEvent {
                        val event = it.nativeKeyEvent
                        if (tvRemote(event.keyCode) != TvRemote.RIGHT) false else {
                            if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) enter()
                            true
                        }
                    }, selected = selected, focusedScale = 1.03f, corner = 10.dp, onClick = ::enter) {
                    if (selected) Box(Modifier.align(Alignment.CenterStart).padding(start = 4.dp)
                        .size(3.dp, 22.dp).background(colors.accent, LocalRexShapes.current.control))
                    Row(Modifier.fillMaxWidth().align(Alignment.CenterStart).padding(horizontal = 14.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TvText(stringResource(entry.label), Modifier.weight(1f),
                            style = LocalRexTypography.current.bodyStrong, lines = 2)
                        if (selected) TvCaption("›", color = colors.accent)
                    }
                }
            }
        }
        Spacer(Modifier.fillMaxHeight().width(1.dp).background(colors.line))
        Column(Modifier.weight(1f).fillMaxHeight().testTag(TvTags.SETTINGS_RIGHT)
            .focusRequester(rightPane).onFocusChanged { rightFocused = it.hasFocus }
            .focusProperties {
                exit = { direction ->
                    if (direction == FocusDirection.Up || direction == FocusDirection.Down) FocusRequester.Cancel
                    else FocusRequester.Default
                }
            }
            .onPreviewKeyEvent {
                val event = it.nativeKeyEvent
                when (tvRemote(event.keyCode)) {
                    TvRemote.LEFT -> {
                        if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0) returnToCategory()
                        true
                    }
                    TvRemote.RIGHT -> true
                    else -> false
                }
            }.focusGroup(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            TvTitle(stringResource(group.label))
            holder.SaveableStateProvider(group.name) {
                CompositionLocalProvider(LocalTvDrawer provides null, LocalSettingsFocus provides rightTargets) {
                    Column(Modifier.fillMaxWidth().weight(1f).focusGroup()
                        .verticalScroll(rememberScrollState()).padding(horizontal = 6.dp, vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        state.error?.let { error ->
                            TvCaption(error.message, lines = 3)
                            TvSettingControl(stringResource(R.string.tv_retry), "settings-retry", click = vm::refresh)
                        }
                        when (group) {
                            TvSettingsGroup.PLAYBACK -> TvEngineSettings(values, vm, mpv)
                            TvSettingsGroup.AV -> TvAvSettings(values, vm, capabilities)
                            TvSettingsGroup.OVERLAYS -> TvOverlaySettings(values, vm)
                            TvSettingsGroup.INTERFACE -> TvAppearanceSettings(values, workspace)
                            TvSettingsGroup.CACHE -> TvCacheSettings(vm)
                            TvSettingsGroup.SERVICES -> TvServiceSettings(values, state.data?.services.orEmpty(), vm)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TvSettingControl(
    label: String,
    id: String,
    value: String? = null,
    selected: Boolean = false,
    enabled: Boolean = true,
    click: () -> Unit,
) {
    val targets = LocalSettingsFocus.current
    if (targets == null) {
        val text = if (value == null) label else "$label · $value"
        TvButton(text, click, Modifier.fillMaxWidth().heightIn(min = 58.dp).tvEdges(true), id,
            selected = selected, enabled = enabled)
        return
    }
    val requester = remember(targets, id) { FocusRequester() }
    DisposableEffect(targets, id, requester) {
        targets.attach(id, requester)
        onDispose { targets.detach(id, requester) }
    }
    val colors = LocalRexColors.current
    TvTile(id, Modifier.fillMaxWidth().heightIn(min = 58.dp).focusRequester(requester)
        .onFocusChanged { targets.changed(id, it.isFocused) },
        selected = selected, enabled = enabled, focusedScale = 1.02f, corner = 10.dp, onClick = click) {
        Row(Modifier.fillMaxWidth().align(Alignment.Center).padding(horizontal = 14.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            TvText(label, Modifier.weight(1f), style = LocalRexTypography.current.bodyStrong, lines = 2)
            val status = if (enabled) value else stringResource(R.string.tv_unsupported)
            status?.let { TvCaption(it, Modifier.widthIn(max = 188.dp), lines = 2,
                color = if (selected) colors.accent else colors.textMuted) }
        }
    }
}

@Composable
private fun TvEngineSettings(values: Map<String, JsonElement>, vm: SettingsViewModel, mpv: Boolean) {
    TvPreferenceChoice(stringResource(R.string.tv_engine), "player.androidEngine",
        values.tvString("player.androidEngine") ?: "auto",
        listOf("auto" to stringResource(R.string.tv_auto), "media3" to "Media3", "libmpv" to "libmpv"),
        enabled = { it != "libmpv" || mpv }) { vm.set("player.androidEngine", JsonPrimitive(it)) }
    if (!mpv) TvCaption("libmpv · ${stringResource(R.string.tv_unsupported)}")
    if (mpv && values.tvString("player.androidEngine") != "media3") {
        val automatic = stringResource(R.string.tv_auto)
        TvValueSetting(R.string.tv_hwdec, "player.hwdec", "auto", values, vm,
            listOf("auto" to automatic, "mediacodec-copy" to "MediaCodec (copy)", "mediacodec" to "MediaCodec",
                "no" to stringResource(R.string.tv_off)))
        TvValueSetting(R.string.tv_audio_output, "audio.engine", "auto", values, vm,
            listOf("auto" to automatic, "audiotrack" to "AudioTrack", "opensles" to "OpenSL ES", "aaudio" to "AAudio"))
    }
    val skip = listOf("off" to stringResource(R.string.tv_off), "manual" to stringResource(R.string.tv_manual),
        "auto" to stringResource(R.string.tv_auto))
    TvValueSetting(R.string.tv_hide_intro, "player.skipIntroMode", "off", values, vm, skip)
    TvValueSetting(R.string.tv_hide_outro, "player.skipCreditsMode", "off", values, vm, skip)
    TvValueSetting(R.string.tv_speed, "controls.defaultRate", "1", values, vm,
        listOf("0.75", "1", "1.25", "1.5", "2").map { it to "${it}×" }, numeric = true)
    TvBooleanSetting(stringResource(R.string.tv_timeline), "player.timelinePreview", values.tvBool("player.timelinePreview", true)) {
        vm.set("player.timelinePreview", JsonPrimitive(it))
    }
}

@Composable
private fun TvAvSettings(values: Map<String, JsonElement>, vm: SettingsViewModel, capabilities: EngineCapabilities) {
    val verified = capabilities.hdrFormats.toMutableList()
    if (capabilities.supportsAutoFrameRate) verified.add("AFR")
    if (capabilities.supportsAudioPassthrough) verified.add(stringResource(R.string.tv_passthrough))
    if (AudioFormat.ENCODING_E_AC3_JOC in capabilities.passthroughEncodings) verified.add("Atmos")
    if (AudioFormat.ENCODING_DOLBY_TRUEHD in capabilities.passthroughEncodings) verified.add("TrueHD")
    if (AudioFormat.ENCODING_DTS_HD in capabilities.passthroughEncodings) verified.add("DTS-HD")
    if (verified.isNotEmpty()) TvCaption(verified.joinToString(" · "))
    if (values.tvString("player.androidEngine") != "libmpv") {
        TvValueSetting(R.string.tv_afr, "player.autoFrameRate", "seamless", values, vm,
            listOf("off" to stringResource(R.string.tv_off), "seamless" to stringResource(R.string.tv_seamless),
                "always" to stringResource(R.string.tv_always)), enabled = capabilities.supportsAutoFrameRate)
        TvBooleanSetting(stringResource(R.string.tv_passthrough), "audio.passthrough", values.tvBool("audio.passthrough"),
            capabilities.supportsAudioPassthrough) { vm.set("audio.passthrough", JsonPrimitive(it)) }
    }
    TvValueSetting(R.string.tv_fit, "video.aspectMode", "fit", values, vm,
        listOf("fit" to stringResource(R.string.tv_fit), "fill" to stringResource(R.string.tv_zoom),
            "stretch" to stringResource(R.string.tv_stretch), "original" to stringResource(R.string.tv_original)))
}

@Composable
private fun TvOverlaySettings(values: Map<String, JsonElement>, vm: SettingsViewModel) {
    TvTitle(stringResource(R.string.tv_subtitles))
    TvValueSetting(R.string.tv_subtitle_size, "subtitle.fontSize", "42", values, vm,
        listOf(28, 34, 42, 50, 60).map { "$it" to "$it sp" }, numeric = true)
    val language = stringResource(R.string.tv_subtitle_language)
    TvPreferenceChoice(language, "subtitle.preferredLang", values.tvString("subtitle.preferredLang")?.takeIf { it.isNotBlank() } ?: "auto",
        listOf("auto" to stringResource(R.string.tv_auto), "eng" to "English", "zho" to "简体中文", "jpn" to "日本語")) {
        vm.set("subtitle.preferredLang", JsonPrimitive(it))
    }
    TvTitle(stringResource(R.string.tv_danmu))
    TvBooleanSetting(stringResource(R.string.tv_danmu), "danmu.enabled", values.tvBool("danmu.enabled", true)) {
        vm.set("danmu.enabled", JsonPrimitive(it))
    }
    TvValueSetting(R.string.tv_opacity, "danmu.opacity", "0.85", values, vm,
        listOf("0.25" to "25%", "0.5" to "50%", "0.7" to "70%", "0.85" to "85%", "1" to "100%"), numeric = true)
    TvValueSetting(R.string.tv_danmu_lines, "danmu.maxLines", "8", values, vm,
        listOf(4, 6, 8, 10, 12).map { "$it" to "$it" }, numeric = true)
}

@Composable
private fun TvAppearanceSettings(values: Map<String, JsonElement>, workspace: TvWorkspace) {
    val vm = workspace.settings
    TvBooleanSetting(stringResource(R.string.tv_cinema), "tv.cinemaDarkPriority", workspace.cinemaDarkPriority,
        change = workspace::setCinemaDark)
    TvValueSetting(R.string.tv_theme, "appearance.theme", "system", values, vm,
        listOf("system" to stringResource(R.string.tv_system), "dark" to stringResource(R.string.tv_dark),
            "light" to stringResource(R.string.tv_light)))
    TvValueSetting(R.string.tv_language, "appearance.language", "zh-CN", values, vm,
        listOf("en" to "English", "zh-CN" to "简体中文"))
    TvValueSetting(R.string.tv_reduced_motion, "interface.reducedMotion", "system", values, vm,
        listOf("system" to stringResource(R.string.tv_system), "on" to stringResource(R.string.tv_on), "off" to stringResource(R.string.tv_off)))
    TvBooleanSetting(stringResource(R.string.tv_reduced_transparency), "interface.reducedTransparency",
        values.tvBool("interface.reducedTransparency")) { vm.set("interface.reducedTransparency", JsonPrimitive(it)) }
}

@Composable
private fun TvCacheSettings(vm: SettingsViewModel) {
    val workspace = LocalTvWorkspace.current
    val scope = rememberCoroutineScope()
    var rev by remember { mutableIntStateOf(0) }
    var clear by remember { mutableStateOf<String?>(null) }
    val stats by produceState(UiState<JsonObject>(loading = true), rev) { value = tvRequest { vm.cacheStats() } }
    val cleared = stringResource(R.string.tv_cleared_cache)
    TvCaption("${stringResource(R.string.tv_cache_stats)} · ${tvBytes(stats.data?.string("totalBytes"))}")
    if (stats.loading) TvCaption(stringResource(R.string.tv_loading))
    stats.error?.let { TvCaption(it.message, lines = 3) }
    TvSettingControl(stringResource(if (stats.error == null) R.string.tv_refresh else R.string.tv_retry),
        "cache-refresh") { rev++ }
    stats.data?.get("categories").objects().forEach { entry ->
        val category = entry.string("category") ?: return@forEach
        TvSettingControl(category, "cache:$category", tvBytes(entry.string("sizeBytes"))) { clear = category }
    }
    clear?.let { category ->
        TvDialog(stringResource(R.string.tv_clear_cache), { clear = null }) {
            TvText(category)
            TvButton(stringResource(R.string.tv_clear_cache), {
                clear = null
                scope.launch {
                    val result = tvRequest { vm.clearCache(category, false) }
                    workspace.notice = TvNoticeMessage(result.error?.message ?: cleared)
                    rev++
                }
            })
        }
    }
}

private fun tvBytes(bytes: String?): String {
    val size = bytes?.toLongOrNull() ?: return "—"
    return if (size < 1024) "$size B" else if (size < 1024 * 1024) "%.1f KiB".format(size / 1024.0)
    else "%.1f MiB".format(size / 1048576.0)
}

@Composable
private fun TvServiceSettings(values: Map<String, JsonElement>, services: List<ServiceConfig>, vm: SettingsViewModel) {
    var edit by remember { mutableStateOf<String?>(null) }
    var about by remember { mutableStateOf(false) }
    TvBooleanSetting(
        stringResource(R.string.tv_proxy_enabled),
        "proxy.enabled",
        values.tvBool("proxy.enabled"),
    ) { vm.set("proxy.enabled", JsonPrimitive(it)) }
    TvSettingControl(stringResource(R.string.tv_proxy), "settings-proxy") { edit = "reverse_proxy" }
    TvSettingControl(stringResource(R.string.tv_self_hosted), "settings-host") { edit = "self_hosted_sub" }
    TvSettingControl(stringResource(R.string.tv_about), "settings-about") { about = true }
    edit?.let { kind ->
        val config = if (kind == "reverse_proxy") {
            selectReverseProxyConfig(services, "proxy:tv")
        } else {
            services.firstOrNull { it.serviceKind == kind }
        }
        TvServiceDialog(kind, config, vm) { edit = null }
    }
    if (about) {
        val data by produceState(UiState<JsonObject>(loading = true)) { value = tvRequest { vm.about() } }
        TvDialog(stringResource(R.string.tv_about), { about = false }) {
            TvTitle(stringResource(SharedR.string.port_notice_title))
            TvCaption(stringResource(SharedR.string.port_notice_body), lines = Int.MAX_VALUE)
            data.data?.forEach { (key, value) -> if (value is JsonPrimitive) TvText("$key · ${value.content}") }
            data.error?.let { TvText(it.message) }
            if (data.loading) TvCaption(stringResource(R.string.tv_loading))
            LocalAppUpdater.current?.let { TvAppUpdates(it) }
        }
    }
}

@Composable
private fun TvAppUpdates(updater: AppUpdaterController) {
    val state by updater.state.collectAsState()
    val colors = LocalRexColors.current
    val checkFocus = remember { FocusRequester() }
    val installFocus = remember { FocusRequester() }
    TvTitle(stringResource(SharedR.string.update_channel))
    Row(Modifier.fillMaxWidth().focusGroup(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        appUpdateChannels().forEach { (channel, label) ->
            TvButton(label, { updater.setChannel(channel) }, Modifier.weight(1f),
                id = "update-channel-$channel", selected = state.channel == channel, enabled = !state.busy)
        }
    }
    TvButton(stringResource(SharedR.string.update_check), updater::checkForUpdates,
        Modifier.fillMaxWidth().focusRequester(checkFocus), id = "update-check", enabled = state.tokenConfigured)
    appUpdateStatus(state)?.let { TvCaption(it, lines = Int.MAX_VALUE) }
    if (state.phase == AppUpdatePhase.Available && state.critical) {
        TvText(stringResource(SharedR.string.update_critical))
    }
    val installLabel = when (state.phase) {
        AppUpdatePhase.Available -> SharedR.string.update_download_install
        AppUpdatePhase.PermissionRequired, AppUpdatePhase.ReadyToInstall -> SharedR.string.update_install
        AppUpdatePhase.Error -> SharedR.string.update_install.takeIf { state.downloadedSha256 != null }
        else -> null
    }
    if (installLabel != null) {
        TvButton(stringResource(installLabel), {
            checkFocus.tryFocus()
            if (state.phase == AppUpdatePhase.Available) updater.downloadAndInstall() else updater.retryInstall()
        }, Modifier.fillMaxWidth().focusRequester(installFocus), id = "update-install")
    }
    when (state.phase) {
        AppUpdatePhase.Available -> if (state.changelog.isNotBlank()) TvUpdateChangelog(state.changelog)
        AppUpdatePhase.Downloading -> {
            val fraction = state.downloadFraction
            if (fraction == null) LinearProgressIndicator(Modifier.fillMaxWidth(), color = colors.accent)
            else LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth(), color = colors.accent)
        }
        AppUpdatePhase.PermissionRequired -> {
            TvButton(stringResource(SharedR.string.update_open_settings), {
                installFocus.tryFocus()
                updater.openInstallPermissionSettings()
            }, Modifier.fillMaxWidth(), id = "update-permission")
        }
        else -> Unit
    }
    if (!state.tokenConfigured || state.phase == AppUpdatePhase.Error) {
        TvCaption(stringResource(SharedR.string.update_portal_hint, state.portalUrl), lines = Int.MAX_VALUE)
    }
}

@Composable
private fun TvUpdateChangelog(changelog: String) {
    val scroll = rememberScrollState()
    val step = with(LocalDensity.current) { 44.dp.toPx() }
    var focused by remember { mutableStateOf(false) }
    val overflow = scroll.maxValue in 1 until Int.MAX_VALUE
    val modifier = if (overflow) {
        Modifier.onFocusChanged { focused = it.isFocused }.onPreviewKeyEvent {
            val key = it.nativeKeyEvent
            if (key.action != KeyEvent.ACTION_DOWN) return@onPreviewKeyEvent false
            when (key.keyCode) {
                KeyEvent.KEYCODE_DPAD_UP -> scroll.canScrollBackward && scroll.dispatchRawDelta(-step) != 0f
                KeyEvent.KEYCODE_DPAD_DOWN -> scroll.canScrollForward && scroll.dispatchRawDelta(step) != 0f
                else -> false
            }
        }.focusable()
    } else Modifier
    val border = if (focused) Modifier.border(2.dp, TvFocusBlue) else Modifier
    TvText(changelog, modifier.fillMaxWidth().heightIn(max = 136.dp).then(border)
        .verticalScroll(scroll).padding(8.dp))
}

@Composable
private fun TvServiceDialog(kind: String, prior: ServiceConfig?, vm: SettingsViewModel, close: () -> Unit) {
    val title = stringResource(if (kind == "reverse_proxy") R.string.tv_proxy else R.string.tv_self_hosted)
    val config = prior?.config.asObject()
    val urlKey = if (kind == "reverse_proxy") "proxyUrl" else "serverUrl"
    val serviceId = prior?.serviceId ?: if (kind == "reverse_proxy") "proxy:tv" else kind
    val scope = rememberCoroutineScope()
    var url by remember(prior?.serviceId, prior?.rev) { mutableStateOf(config.string(urlKey).orEmpty()) }
    var user by remember(prior?.serviceId, prior?.rev) { mutableStateOf(config.string("username").orEmpty()) }
    var secret by remember(serviceId) { mutableStateOf("") }
    var enabled by remember(prior?.serviceId, prior?.rev) { mutableStateOf(config.flag("enabled")) }
    var applyToExternal by remember(prior?.serviceId, prior?.rev) {
        mutableStateOf(if (kind == "reverse_proxy") (if (prior == null) true else config.flag("applyToExternal")) else false)
    }
    var message by remember(prior?.serviceId, prior?.rev) { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }
    val ok = stringResource(R.string.tv_connection_ok)
    val saveFailed = stringResource(R.string.tv_save_failed)
    TvDialog(title, close, closeEnabled = !saving, status = message, footer = {
        if (prior != null) TvButton(stringResource(R.string.tv_test_connection), {
            scope.launch { message = tvRequest { vm.testService(prior.serviceId) }.error?.message ?: ok }
        }, enabled = !saving)
        TvButton(stringResource(R.string.tv_save), {
            scope.launch {
                saving = true
                message = null
                try {
                    val request = buildServiceSaveRequest(
                        serviceId = serviceId,
                        serviceKind = kind,
                        existing = prior,
                        addressKey = urlKey,
                        address = url,
                        userKey = "username",
                        username = user,
                        secret = secret,
                        enabled = enabled,
                        applyToExternal = applyToExternal,
                    )
                    val error = tvRequest { vm.saveService(request) }.error
                    if (error != null) {
                        message = error.message.ifBlank { saveFailed }
                    } else {
                        close()
                    }
                } finally {
                    saving = false
                }
            }
        }, enabled = !saving)
    }) {
        TvInput(stringResource(R.string.tv_address), url, { url = it }, Modifier.fillMaxWidth(), showLabel = true)
        if (kind == "reverse_proxy") {
            TvCaption(stringResource(R.string.tv_proxy_url_hint), lines = Int.MAX_VALUE)
        }
        TvInput(stringResource(R.string.tv_user), user, { user = it }, Modifier.fillMaxWidth(), showLabel = true)
        TvInput(stringResource(R.string.tv_service_key), secret, { secret = it }, Modifier.fillMaxWidth(),
            password = true, showLabel = true)
        CompositionLocalProvider(LocalSettingsFocus provides null) {
            TvBooleanSetting(stringResource(R.string.tv_enable_service), "service-enabled", enabled, change = { enabled = it })
            if (kind == "reverse_proxy") {
                TvBooleanSetting(stringResource(R.string.tv_proxy_apply_to_external), "service-apply-external", applyToExternal,
                    change = { applyToExternal = it })
            }
        }
    }
}

@Composable
private fun TvValueSetting(label: Int, id: String, default: String, values: Map<String, JsonElement>,
                           vm: SettingsViewModel, items: List<Pair<String, String>>, enabled: Boolean = true,
                           numeric: Boolean = false) {
    TvPreferenceChoice(stringResource(label), id, values.tvString(id) ?: default, items, active = enabled) {
        val value = if (!numeric) JsonPrimitive(it) else it.toIntOrNull()?.let(::JsonPrimitive) ?: JsonPrimitive(it.toDouble())
        vm.set(id, value)
    }
}

@Composable
internal fun TvPreferenceChoice(label: String, id: String, value: String, items: List<Pair<String, String>>,
                                active: Boolean = true, enabled: (String) -> Boolean = { true }, change: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val current = items.firstOrNull { it.first == value }?.second ?: value
    val settingsPane = LocalSettingsFocus.current != null
    TvSettingControl(label, id, current, enabled = active) { open = true }
    if (open) TvDialog(label, { open = false }) {
        val selected = remember { FocusRequester() }
        val initial = items.firstOrNull { it.first == value && enabled(it.first) }?.first
        items.forEach { (key, name) ->
            val modifier = if (settingsPane && key == initial) Modifier.focusRequester(selected) else Modifier
            TvButton(if (enabled(key)) name else "$name · ${stringResource(R.string.tv_unsupported)}", {
                change(key)
                open = false
            }, modifier.fillMaxWidth(), "option:$id:$key", selected = value == key, enabled = enabled(key))
        }
        if (settingsPane && initial != null) LaunchedEffect(initial) {
            repeat(2) { withFrameNanos { } }
            selected.tryFocus()
        }
    }
}

@Composable
internal fun TvBooleanSetting(label: String, id: String, value: Boolean, enabled: Boolean = true, change: (Boolean) -> Unit) {
    val status = stringResource(if (value) R.string.tv_on else R.string.tv_off)
    TvSettingControl(label, id, status, selected = value, enabled = enabled) { change(!value) }
}
