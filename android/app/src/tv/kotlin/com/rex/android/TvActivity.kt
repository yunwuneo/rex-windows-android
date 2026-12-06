package com.rex.android

import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.viewModels
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import com.rex.android.feature.tv.TvAppRoot
import com.rex.android.feature.tv.TvPlaybackActions
import com.rex.android.feature.tv.TvPlayerScreen
import com.rex.android.feature.tv.TvWorkspace
import com.rex.android.feature.tv.isTvPlaybackHardwareKey
import com.rex.android.feature.tv.launchTvOptionalActivity

class TvActivity : RexActivity() {
    override val tv = true
    private val workspace by viewModels<TvWorkspace> {
        object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T = TvWorkspace(application, rexApp.core) as T
        }
    }
    private var playbackKeys: ((KeyEvent) -> Boolean)? = null
    override val preferCinemaDark: Boolean get() = workspace.cinemaDarkPriority

    override fun onCreate(savedInstanceState: Bundle?) {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        super.onCreate(savedInstanceState)
        hideSystemBars()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) hideSystemBars()
    }

    private fun hideSystemBars() {
        WindowCompat.getInsetsController(window, window.decorView).hide(WindowInsetsCompat.Type.systemBars())
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (hasVideo() && isTvPlaybackHardwareKey(event.keyCode) && playbackKeys?.invoke(event) == true) return true
        return super.dispatchKeyEvent(event)
    }

    @Composable
    override fun Root(onOpenVideo: () -> Unit, message: String?) {
        val locale = if (LocalConfiguration.current.locales[0]?.language == "zh") "zh-Hans" else "en"
        TvAppRoot(workspace, TvPlaybackActions(::openCatalog, ::openPlayback, onOpenVideo, ::openScript), locale, message,
            ::consumeDocumentPickerMessage, ::finish)
    }

    @Composable
    override fun PlayerContent(mediaId: String, pip: Boolean, active: Boolean, locale: String, onBack: () -> Unit) {
        TvPlayerScreen(player, mediaId, active, locale, { playbackKeys = it }, {
            workspace.openLibraries()
            onBack()
        }, onBack)
    }

    override fun launchDocumentPicker(resolves: Boolean, launch: () -> Unit) = launchTvOptionalActivity(resolves, launch)
}
