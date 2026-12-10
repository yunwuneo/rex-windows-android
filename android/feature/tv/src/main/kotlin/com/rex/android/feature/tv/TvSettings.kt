@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import android.media.AudioFormat
import android.view.KeyEvent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.*
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.LocalRexColors
import com.rex.android.core.model.ServiceConfig
import com.rex.android.core.player.DeviceCapabilityProber
import com.rex.android.core.player.EngineCapabilities
import com.rex.android.feature.shared.*
import com.rex.android.feature.shared.R as SharedR
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*

private enum class TvSettingsGroup(val label: Int) {
    PLAYBACK(R.string.tv_playback), AV(R.string.tv_av), OVERLAYS(R.string.tv_subtitles),
    INTERFACE(R.string.tv_interface_group), CACHE(R.string.tv_cache), SERVICES(R.string.tv_services)
}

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
    val right = remember { FocusRequester() }
    val left = remember { FocusRequester() }
    LaunchedEffect(Unit) { vm.refresh() }
    Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        LazyColumn(Modifier.width(280.dp).fillMaxHeight().testTag(TvTags.SETTINGS_LEFT)
            .focusRestorer().focusGroup().padding(horizontal = 8.dp),
            contentPadding = PaddingValues(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            item { TvTitle(stringResource(R.string.tv_settings), page = true) }
            items(TvSettingsGroup.entries) { entry ->
                val active = entry == group
                TvButton(stringResource(entry.label), {
                    if (active) right.tryFocus() else group = entry
                }, Modifier.fillMaxWidth().tvEdges(true).focusProperties { this.right = right }
                    .then(if (active) Modifier.focusRequester(left) else Modifier), "settings:$entry", selected = active)
            }
        }
        Spacer(Modifier.fillMaxHeight().width(1.dp).background(LocalRexColors.current.line))
        CompositionLocalProvider(LocalTvDrawer provides left) {
            TvPage(Modifier.weight(1f).testTag(TvTags.SETTINGS_RIGHT).focusRequester(right).focusGroup()) {
                item {
                    TvTitle(if (group == TvSettingsGroup.OVERLAYS)
                        "${stringResource(R.string.tv_subtitles)} · ${stringResource(R.string.tv_danmu)}"
                    else stringResource(group.label))
                    state.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), vm::refresh) }
                }
                item(group.name) {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        when (group) {
                            TvSettingsGroup.PLAYBACK -> TvEngineSettings(values, vm, mpv)
                            TvSettingsGroup.AV -> TvAvSettings(values, vm, capabilities)
                            TvSettingsGroup.OVERLAYS -> TvOverlaySettings(values, vm)
                            TvSettingsGroup.INTERFACE -> TvAppearanceSettings(values, workspace)
                            TvSettingsGroup.CACHE -> TvCacheSettings(vm)
                            TvSettingsGroup.SERVICES -> TvServiceSettings(state.data?.services.orEmpty(), vm)
                        }
                    }
                }
            }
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
    stats.error?.let { TvNotice(it.message, stringResource(R.string.tv_retry), { rev++ }) }
    stats.data?.get("categories").objects().forEach { entry ->
        val category = entry.string("category") ?: return@forEach
        TvButton("$category · ${tvBytes(entry.string("sizeBytes"))}", { clear = category },
            Modifier.fillMaxWidth().heightIn(min = 58.dp).tvEdges(true), id = "cache:$category")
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
private fun TvServiceSettings(services: List<ServiceConfig>, vm: SettingsViewModel) {
    var edit by remember { mutableStateOf<String?>(null) }
    var about by remember { mutableStateOf(false) }
    TvButton(stringResource(R.string.tv_proxy), { edit = "reverse_proxy" }, Modifier.fillMaxWidth().heightIn(min = 58.dp)
        .tvEdges(true), id = "settings-proxy")
    TvButton(stringResource(R.string.tv_self_hosted), { edit = "self_hosted_sub" }, Modifier.fillMaxWidth().heightIn(min = 58.dp)
        .tvEdges(true), id = "settings-host")
    TvButton(stringResource(R.string.tv_about), { about = true }, Modifier.fillMaxWidth().heightIn(min = 58.dp)
        .tvEdges(true), id = "settings-about")
    edit?.let { kind ->
        val config = services.firstOrNull { it.serviceKind == kind }
        TvServiceDialog(kind, config, vm) { edit = null }
    }
    if (about) {
        val data by produceState(UiState<JsonObject>(loading = true)) { value = tvRequest { vm.about() } }
        TvDialog(stringResource(R.string.tv_about), { about = false }) {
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
    val scope = rememberCoroutineScope()
    var url by remember { mutableStateOf(config.string(urlKey).orEmpty()) }
    var user by remember { mutableStateOf(config.string("username").orEmpty()) }
    var secret by remember { mutableStateOf("") }
    var enabled by remember { mutableStateOf(config.flag("enabled")) }
    var message by remember { mutableStateOf<String?>(null) }
    val ok = stringResource(R.string.tv_connection_ok)
    TvDialog(title, close) {
        TvInput(stringResource(R.string.tv_address), url, { url = it }, Modifier.fillMaxWidth())
        TvInput(stringResource(R.string.tv_user), user, { user = it }, Modifier.fillMaxWidth())
        TvInput(stringResource(R.string.tv_service_key), secret, { secret = it }, Modifier.fillMaxWidth(), password = true)
        TvBooleanSetting(stringResource(R.string.tv_enable_service), "service-enabled", enabled, change = { enabled = it })
        if (prior != null) TvButton(stringResource(R.string.tv_test_connection), {
            scope.launch { message = tvRequest { vm.testService(prior.serviceId) }.error?.message ?: ok }
        })
        message?.let { TvText(it) }
        TvButton(stringResource(R.string.tv_save), {
            vm.service(buildJsonObject {
                put("serviceId", prior?.serviceId ?: kind); put("serviceKind", kind)
                prior?.let { put("expectedRev", it.rev) }
                put("config", buildJsonObject {
                    config.forEach { (key, value) -> put(key, value) }
                    put(urlKey, url.trim()); put("username", user.trim()); put("enabled", enabled)
                })
                put("secretAction", if (secret.isEmpty()) "keep" else "set")
                if (secret.isNotEmpty()) put("secretValue", secret)
            })
            close()
        })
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
    TvButton("$label · $current", { open = true }, Modifier.fillMaxWidth().heightIn(min = 58.dp).tvEdges(true),
        id, enabled = active)
    if (open) TvDialog(label, { open = false }) {
        items.forEach { (key, name) ->
            TvButton(if (enabled(key)) name else "$name · ${stringResource(R.string.tv_unsupported)}", {
                change(key); open = false
            }, Modifier.fillMaxWidth(), "option:$id:$key", selected = value == key, enabled = enabled(key))
        }
    }
}

@Composable
internal fun TvBooleanSetting(label: String, id: String, value: Boolean, enabled: Boolean = true, change: (Boolean) -> Unit) {
    val status = stringResource(if (value) R.string.tv_on else R.string.tv_off)
    TvButton("$label · $status", { change(!value) }, Modifier.fillMaxWidth().heightIn(min = 58.dp).tvEdges(true),
        id, selected = value, enabled = enabled)
}
