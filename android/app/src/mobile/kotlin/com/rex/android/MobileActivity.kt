package com.rex.android

import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.util.Rational
import androidx.activity.viewModels
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import com.rex.android.feature.mobile.MobileAppRoot
import com.rex.android.feature.mobile.MobilePlatformPreferences
import com.rex.android.feature.mobile.MobilePlaybackActions
import com.rex.android.feature.mobile.MobilePlayerScreen
import com.rex.android.feature.mobile.MobileWorkspace
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

class MobileActivity : RexActivity() {
    override val tv = false
    private val workspace by viewModels<MobileWorkspace> {
        object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T = MobileWorkspace(application, rexApp.core) as T
        }
    }
    private val supportsPip get() = packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)
    private var listening = false
    private val actions = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (!isInPictureInPictureMode || !hasVideo()) return
            when (intent.action) {
                action("rewind") -> player.seek(-10_000)
                action("toggle") -> player.toggle()
                action("forward") -> player.seek(15_000)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        super.onCreate(savedInstanceState)
        if (supportsPip) {
            val filter = IntentFilter().apply {
                addAction(action("rewind")); addAction(action("toggle")); addAction(action("forward"))
            }
            ContextCompat.registerReceiver(this, actions, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
            listening = true
            lifecycleScope.launch {
                player.snapshot.map { listOf(it.paused, it.phase, it.firstFrameRendered, it.specs.width, it.specs.height) }
                    .distinctUntilChanged().collect { updatePip() }
            }
        }
        applyImmersive(hasVideo())
    }

    @Composable
    override fun Root(onOpenVideo: () -> Unit, message: String?) {
        val locale = if (LocalConfiguration.current.locales[0]?.language == "zh") "zh-Hans" else "en"
        MobileAppRoot(workspace, MobilePlaybackActions(::openCatalog, ::openPlayback, onOpenVideo, ::openScript), locale, message)
    }

    @Composable
    override fun PlayerContent(mediaId: String, pip: Boolean, active: Boolean, locale: String, onBack: () -> Unit) {
        MobilePlayerScreen(player, mediaId, pip, active, locale, supportsPip, ::enterPip, {
            workspace.openLibraries()
            onBack()
        }, onBack)
    }

    override fun playbackVisibilityChanged(playing: Boolean) {
        applyImmersive(playing)
        updatePip()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) applyImmersive(hasVideo())
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        applyImmersive(hasVideo())
        updatePip()
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        applyImmersive(hasVideo())
        updatePip()
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (Build.VERSION.SDK_INT < 31 && videoCanEnterPictureInPicture() &&
            MobilePlatformPreferences.autoPictureInPicture(this)) enterPip()
    }

    private fun applyImmersive(playing: Boolean) {
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        if (playing) {
            controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            controller.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    private fun enterPip() {
        if (!supportsPip || !hasVideo() || isInPictureInPictureMode) return
        if (!player.snapshot.value.firstFrameRendered) return
        runCatching { enterPictureInPictureMode(pipParams()) }
    }

    private fun updatePip() {
        if (supportsPip) runCatching { setPictureInPictureParams(pipParams()) }
    }

    private fun pipParams(): PictureInPictureParams {
        val state = player.snapshot.value
        val width = state.specs.width
        val height = state.specs.height
        val aspect = if (width > 0 && height > 0 && width.toDouble() / height in .42..2.38) Rational(width, height)
        else Rational(16, 9)
        val builder = PictureInPictureParams.Builder().setAspectRatio(aspect)
        if (hasVideo()) builder.setActions(listOf(
            remote(0, "rewind", android.R.drawable.ic_media_rew, R.string.pip_rewind),
            remote(1, "toggle", if (state.paused) android.R.drawable.ic_media_play else android.R.drawable.ic_media_pause,
                if (state.paused) R.string.pip_play else R.string.pip_pause),
            remote(2, "forward", android.R.drawable.ic_media_ff, R.string.pip_forward),
        ))
        if (Build.VERSION.SDK_INT >= 31) builder.setSeamlessResizeEnabled(true)
            .setAutoEnterEnabled(videoCanEnterPictureInPicture() && MobilePlatformPreferences.autoPictureInPicture(this))
        return builder.build()
    }

    private fun action(name: String) = "$packageName.pip.$name"

    private fun remote(id: Int, name: String, drawable: Int, label: Int): RemoteAction {
        val intent = Intent(action(name)).setPackage(packageName)
        val pending = PendingIntent.getBroadcast(this, id, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val title = getString(label)
        return RemoteAction(Icon.createWithResource(this, drawable), title, title, pending)
    }

    override fun onDestroy() {
        if (listening) unregisterReceiver(actions)
        super.onDestroy()
    }
}
