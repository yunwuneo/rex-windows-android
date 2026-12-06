package com.rex.android

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.view.WindowManager
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.lifecycleScope
import com.rex.android.core.designsystem.LocalRexColors
import com.rex.android.core.player.PlayerEngineKind
import com.rex.android.core.player.PlayerSnapshot
import com.rex.android.core.player.shouldKeepPlaybackScreenOn
import kotlinx.coroutines.flow.combine
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import com.rex.android.core.designsystem.RexTheme
import com.rex.android.core.model.MediaItem
import com.rex.android.core.player.AndroidPlaybackCoordinator
import com.rex.android.core.player.PlaybackMediaRequest
import com.rex.android.core.player.PlaybackPhase
import com.rex.android.feature.shared.PlayerViewModel
import com.rex.android.feature.shared.SharedPlayer
import com.rex.android.feature.shared.ScriptPlaybackSelection
import java.util.UUID
import java.util.Locale
import kotlinx.coroutines.*
import kotlinx.serialization.json.*

abstract class RexActivity : ComponentActivity() {
    protected abstract val tv: Boolean
    protected val rexApp get() = application as RexApplication
    private val runtime by viewModels<PlaybackRuntime> {
        object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T = PlaybackRuntime(rexApp) as T
        }
    }
    protected val player by viewModels<PlayerViewModel> {
        object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T = PlayerViewModel(runtime.coordinator, rexApp.core) as T
        }
    }
    private var playingId: String?
        get() = runtime.mediaId
        set(value) { runtime.mediaId = value }
    private var foreground by mutableStateOf(false)
    private var pip by mutableStateOf(false)
    private var message by mutableStateOf<String?>(null)
    private var mpvSession: MediaSession? = null
    private val openVideo = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            val id = UUID.randomUUID().toString()
            runCatching { contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
            val name = runCatching {
                contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                    if (it.moveToFirst()) it.getString(0) else null
                }
            }.getOrNull().orEmpty()
            openPlayback(PlaybackMediaRequest(uri.toString(), id), name)
        }
    }

    @Composable
    protected abstract fun Root(onOpenVideo: () -> Unit, message: String?)

    @Composable
    protected open fun PlayerContent(
        mediaId: String, pip: Boolean, active: Boolean, locale: String, onBack: () -> Unit,
    ) = SharedPlayer(player, mediaId, pip, active, onBack)

    protected open fun playbackVisibilityChanged(playing: Boolean) = Unit
    protected open val preferCinemaDark: Boolean get() = true
    protected fun consumeDocumentPickerMessage() { message = null }
    protected open fun launchDocumentPicker(resolves: Boolean, launch: () -> Unit): Boolean {
        if (!resolves) return false
        return try {
            launch()
            true
        } catch (_: ActivityNotFoundException) {
            false
        }
    }

    protected fun openPlayback(request: PlaybackMediaRequest, title: String) {
        player.open(request, title = title)
        playingId = request.mediaId
        playbackVisibilityChanged(true)
    }

    protected fun openCatalog(item: MediaItem, sourceId: String?, fromStart: Boolean, episodes: List<MediaItem>) {
        player.openCatalog(item, sourceId, startOver = fromStart, episodes = episodes)
        playingId = item.id
        playbackVisibilityChanged(true)
    }

    protected fun openScript(selection: ScriptPlaybackSelection) {
        player.openScript(selection)
        playingId = selection.item.id
        playbackVisibilityChanged(true)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        lifecycleScope.launch {
            combine(player.snapshot, player.presentation) { state, media -> state to media.title }.collect { (state, title) ->
                syncMpvMediaSession(state, title)
            }
        }
        setContent {
            val current = playingId
            val snapshot by player.snapshot.collectAsState()
            val degraded by rexApp.core.secretsDegraded.collectAsState()
            val keepScreenOn = shouldKeepPlaybackScreenOn(snapshot, current != null && (foreground || pip))
            LaunchedEffect(keepScreenOn) {
                val flags = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
                if (keepScreenOn) {
                    window.addFlags(flags)
                } else {
                    window.clearFlags(flags)
                }
            }
            val navigationState = rememberSaveableStateHolder()
            val settings by produceState(emptyMap<String, JsonElement>()) {
                suspend fun refresh() {
                    try {
                        value = rexApp.core.settings().associate { it.key to it.value }
                    } catch (error: CancellationException) {
                        throw error
                    } catch (_: Exception) {
                        // Keep defaults available while storage initializes.
                    }
                }
                refresh()
                rexApp.core.events.collect { if (it.name.contains("setting")) refresh() }
            }
            val systemDark = androidx.compose.foundation.isSystemInDarkTheme()
            val dark = when ((settings["appearance.theme"] as? JsonPrimitive)?.content) {
                "light" -> false
                "dark" -> true
                else -> systemDark
            }
            fun flag(key: String, default: Boolean = false) =
                (settings[key] as? JsonPrimitive)?.booleanOrNull ?: default
            val context = LocalContext.current
            val configuration = LocalConfiguration.current
            val locale = when ((settings["appearance.language"] as? JsonPrimitive)?.content) {
                "zh-Hans", "zh-CN" -> "zh-Hans"
                "en" -> "en"
                else -> if (configuration.locales[0]?.language == "zh") "zh-Hans" else "en"
            }
            val localized = remember(configuration, locale) {
                Configuration(configuration).apply { setLocale(Locale.forLanguageTag(locale)) }
            }
            val resources = remember(context, localized) { LocalizedRexContext(context, localized) }
            val motion = (settings["interface.reducedMotion"] as? JsonPrimitive)?.content
            CompositionLocalProvider(LocalContext provides resources, LocalConfiguration provides localized) {
                RexTheme(tv = tv, dark = dark, cinema = current != null,
                    tvCinemaPriority = flag("tv.cinemaDarkPriority", preferCinemaDark),
                    reducedMotion = motion == "on" || motion == "true", followSystemMotion = motion != "off",
                    reducedTransparency = flag("interface.reducedTransparency")) {
                    Column(Modifier.fillMaxSize()) {
                        if (degraded && !pip) {
                            val colors = LocalRexColors.current
                            Text(stringResource(R.string.secrets_degraded), color = colors.text,
                                modifier = Modifier.fillMaxWidth().background(colors.warningSoft)
                                    .statusBarsPadding().padding(horizontal = 20.dp, vertical = 12.dp))
                        }
                        Box(Modifier.weight(1f).fillMaxWidth(), propagateMinConstraints = true) {
                            if (current == null) {
                                if (tv) navigationState.SaveableStateProvider("tv-navigation") { Root(::pickVideo, message) }
                                else Root(::pickVideo, message)
                            } else {
                                BackHandler { closeVideo() }
                                PlayerContent(current, pip, foreground || pip, locale, ::closeVideo)
                            }
                        }
                    }
                }
            }
        }
    }

    private fun pickVideo() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("video/*")
        if (!launchDocumentPicker(intent.resolveActivity(packageManager) != null) { openVideo.launch(arrayOf("video/*")) }) {
            message = "This device has no document picker. Use a network library."
        }
    }

    private fun closeVideo() {
        player.stop()
        playingId = null
        releaseMpvSession()
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        playbackVisibilityChanged(false)
    }

    override fun onStart() {
        super.onStart()
        foreground = true
    }

    override fun onStop() {
        if (!isInPictureInPictureMode && playingId != null) player.coordinator.background()
        foreground = false
        if (!isInPictureInPictureMode) window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        super.onStop()
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        pip = isInPictureInPictureMode
        if (!pip && !foreground && playingId != null) player.coordinator.background()
    }

    protected fun videoCanEnterPictureInPicture(): Boolean {
        if (playingId == null) return false
        val state = player.snapshot.value
        return !state.paused && state.firstFrameRendered && state.phase == PlaybackPhase.PLAYING
    }
    protected fun hasVideo(): Boolean = playingId != null

    private fun syncMpvMediaSession(state: PlayerSnapshot, title: String) {
        if (!hasVideo() || state.engineKind != PlayerEngineKind.LIBMPV || state.phase == PlaybackPhase.IDLE) {
            releaseMpvSession()
            return
        }
        val session = mpvSession ?: MediaSession(this, "Rex libmpv").also { created ->
            created.setCallback(object : MediaSession.Callback() {
                override fun onPlay() = player.coordinator.play()
                override fun onPause() = player.coordinator.pause()
                override fun onRewind() = player.seek(-10_000)
                override fun onFastForward() = player.seek(15_000)
                override fun onSeekTo(pos: Long) = player.seekTo(pos)
            })
            created.isActive = true
            mpvSession = created
        }
        val tick = player.tick.value
        val playbackState = when (state.phase) {
            PlaybackPhase.FAILED -> PlaybackState.STATE_ERROR
            PlaybackPhase.ENDED -> PlaybackState.STATE_STOPPED
            PlaybackPhase.LOADING, PlaybackPhase.WAITING_SURFACE, PlaybackPhase.BUFFERING -> PlaybackState.STATE_BUFFERING
            else -> if (state.paused) PlaybackState.STATE_PAUSED else PlaybackState.STATE_PLAYING
        }
        session.setMetadata(MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, tick.durationMs).build())
        session.setPlaybackState(PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_PLAY or
            PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_REWIND or PlaybackState.ACTION_FAST_FORWARD)
            .setState(playbackState, tick.positionMs, if (state.paused) 0f else state.rate).build())
    }

    private fun releaseMpvSession() {
        mpvSession?.release()
        mpvSession = null
    }

    override fun onDestroy() {
        releaseMpvSession()
        super.onDestroy()
    }

    private class PlaybackRuntime(app: RexApplication) : ViewModel() {
        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        var mediaId by mutableStateOf<String?>(null)
        val coordinator = AndroidPlaybackCoordinator(app, scope, app.core)
        override fun onCleared() {
            scope.launch {
                try {
                    coordinator.shutdown()
                } finally {
                    scope.cancel()
                }
            }
        }
    }
}

private class LocalizedRexContext(base: Context, configuration: Configuration) : ContextWrapper(base) {
    private val localized = base.createConfigurationContext(configuration)
    override fun getResources() = localized.resources
    override fun getAssets() = localized.assets
}
