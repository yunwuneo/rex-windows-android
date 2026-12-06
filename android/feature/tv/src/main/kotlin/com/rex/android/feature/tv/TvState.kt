package com.rex.android.feature.tv

import android.view.KeyEvent
import com.rex.android.core.model.BoardWidgetStyle
import com.rex.android.core.player.SkipAction
import com.rex.android.core.player.SkipPrompt

internal object TvTags {
    const val ROOT = "tv_overscan_root"
    const val DRAWER = "tv_nav_drawer"
    const val SETTINGS_LEFT = "tv_settings_left_pane"
    const val SETTINGS_RIGHT = "tv_settings_right_pane"
    const val TIMELINE = "player_timeline"
    const val PLAYER_DRAWER = "player_drawer"
    const val SKIP = "player_skip_overlay"
    const val ENGINE = "player_engine_switch_btn"
    const val BITMAP_WARNING = "player_dual_bitmap_warning"
    fun card(id: String) = "tv_focus_card_$id"
    fun section(style: BoardWidgetStyle, id: String) = "board_section_${style.tvLayout.wireName}_$id"
}

internal enum class TvBoardLayout(val wireName: String, val focusRows: Int = 1) {
    BANNER("banner"), STACK("stack"), EDITORIAL("stackEditorial", 2), COLLAGE("posterCollage"),
    COVER("cover"), LIST("list", 2), COMPACT("listCompact"), WALL("posterWall", 2),
    FEATURE("backdropFeature"), BACKDROP("fullWidthBackdrop"), POSTER("fullWidthPoster"),
    PROGRESS("fullWidthWatchProgress"), PERSON("personRail")
}

internal val BoardWidgetStyle.tvLayout get() = when (this) {
    BoardWidgetStyle.BANNER -> TvBoardLayout.BANNER
    BoardWidgetStyle.STACK -> TvBoardLayout.STACK
    BoardWidgetStyle.STACK_EDITORIAL -> TvBoardLayout.EDITORIAL
    BoardWidgetStyle.POSTER_COLLAGE -> TvBoardLayout.COLLAGE
    BoardWidgetStyle.COVER -> TvBoardLayout.COVER
    BoardWidgetStyle.LIST -> TvBoardLayout.LIST
    BoardWidgetStyle.LIST_COMPACT -> TvBoardLayout.COMPACT
    BoardWidgetStyle.POSTER_WALL -> TvBoardLayout.WALL
    BoardWidgetStyle.BACKDROP_FEATURE -> TvBoardLayout.FEATURE
    BoardWidgetStyle.FULL_WIDTH_BACKDROP -> TvBoardLayout.BACKDROP
    BoardWidgetStyle.FULL_WIDTH_POSTER -> TvBoardLayout.POSTER
    BoardWidgetStyle.FULL_WIDTH_WATCH_PROGRESS -> TvBoardLayout.PROGRESS
    BoardWidgetStyle.PERSON_RAIL -> TvBoardLayout.PERSON
}

internal class TvFocusStack<K> {
    private val entries = mutableMapOf<K, String>()
    fun record(page: K, target: String) { entries[page] = target }
    fun target(page: K) = entries[page]
    fun remove(page: K) { entries.remove(page) }
    fun clear() = entries.clear()
}

internal enum class TvShellBack { DISMISS, POP, COLLAPSE, HOME, FOCUS_DRAWER, CONFIRM, EXIT }

internal fun tvShellBack(modal: Boolean, nested: Boolean, drawer: Boolean, home: Boolean,
                         confirm: Boolean, atHomeRoot: Boolean = false) = when {
    modal -> TvShellBack.DISMISS
    drawer -> TvShellBack.COLLAPSE
    nested -> TvShellBack.POP
    !home -> TvShellBack.HOME
    confirm -> TvShellBack.EXIT
    atHomeRoot -> TvShellBack.CONFIRM
    else -> TvShellBack.FOCUS_DRAWER
}

/** Launchers may still disappear between the package-manager lookup and launch. */
fun launchTvOptionalActivity(resolves: Boolean, launch: () -> Unit): Boolean {
    if (!resolves) return false
    return try {
        launch()
        true
    } catch (_: android.content.ActivityNotFoundException) {
        false
    }
}

internal enum class TvOsd { HIDDEN, TOP, CONTROLS, TIMELINE }
internal enum class TvPanel { SOURCE, EPISODES, AUDIO, SUBTITLES, DANMU, VIDEO, INFO, SEGMENTS }
internal enum class TvRemote { OK, LEFT, RIGHT, UP, DOWN, TOGGLE, PLAY, PAUSE, REWIND, FORWARD, MENU, CAPTIONS, NEXT, PREVIOUS, BACK }

internal fun tvRemote(code: Int) = when (code) {
    KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> TvRemote.OK
    KeyEvent.KEYCODE_DPAD_LEFT -> TvRemote.LEFT
    KeyEvent.KEYCODE_DPAD_RIGHT -> TvRemote.RIGHT
    KeyEvent.KEYCODE_DPAD_UP -> TvRemote.UP
    KeyEvent.KEYCODE_DPAD_DOWN -> TvRemote.DOWN
    KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE, KeyEvent.KEYCODE_HEADSETHOOK -> TvRemote.TOGGLE
    KeyEvent.KEYCODE_MEDIA_PLAY -> TvRemote.PLAY
    KeyEvent.KEYCODE_MEDIA_PAUSE -> TvRemote.PAUSE
    KeyEvent.KEYCODE_MEDIA_REWIND -> TvRemote.REWIND
    KeyEvent.KEYCODE_MEDIA_FAST_FORWARD -> TvRemote.FORWARD
    KeyEvent.KEYCODE_MENU, KeyEvent.KEYCODE_INFO, KeyEvent.KEYCODE_BOOKMARK -> TvRemote.MENU
    KeyEvent.KEYCODE_CAPTIONS -> TvRemote.CAPTIONS
    KeyEvent.KEYCODE_MEDIA_NEXT -> TvRemote.NEXT
    KeyEvent.KEYCODE_MEDIA_PREVIOUS -> TvRemote.PREVIOUS
    KeyEvent.KEYCODE_BACK -> TvRemote.BACK
    else -> null
}

fun isTvPlaybackHardwareKey(code: Int): Boolean = tvRemote(code) in setOf(
    TvRemote.TOGGLE, TvRemote.PLAY, TvRemote.PAUSE, TvRemote.REWIND, TvRemote.FORWARD,
    TvRemote.MENU, TvRemote.CAPTIONS, TvRemote.NEXT, TvRemote.PREVIOUS,
)

internal data class TvSeek(val position: Long, val direction: Int, val presses: Int, val lastAt: Long) {
    companion object {
        fun step(previous: TvSeek?, direction: Int, now: Long, position: Long, duration: Long): TvSeek {
            val streak = previous?.takeIf { it.direction == direction && now - it.lastAt in 0..800 }
            val presses = (streak?.presses ?: 0).coerceAtMost(7) + 1
            val seconds = when (presses) { in 1..3 -> 10; in 4..7 -> 30; else -> 60 }
            val base = previous?.position ?: position
            return TvSeek((base + direction * seconds * 1000L).coerceIn(0L, duration.coerceAtLeast(0)),
                direction, presses, now)
        }
    }
}

internal enum class TvPlayerBack { CLOSE_DRAWER, CANCEL_SEEK, HIDE_OSD, CANCEL_SKIP, CONFIRM, EXIT }
internal fun tvPlayerBack(drawer: Boolean, seeking: Boolean, osd: TvOsd, skip: SkipPrompt?, confirmed: Boolean) = when {
    drawer -> TvPlayerBack.CLOSE_DRAWER
    seeking -> TvPlayerBack.CANCEL_SEEK
    osd != TvOsd.HIDDEN -> TvPlayerBack.HIDE_OSD
    skip is SkipPrompt.Countdown -> TvPlayerBack.CANCEL_SKIP
    confirmed -> TvPlayerBack.EXIT
    else -> TvPlayerBack.CONFIRM
}

internal fun tvSkipShortcut(key: TvRemote, osd: TvOsd, panel: TvPanel?, seeking: Boolean, prompt: SkipPrompt?) =
    when {
        key != TvRemote.OK || panel != null || seeking || osd != TvOsd.HIDDEN -> null
        prompt is SkipPrompt.Undo -> SkipAction.UNDO
        prompt != null -> SkipAction.JUMP
        else -> null
    }
