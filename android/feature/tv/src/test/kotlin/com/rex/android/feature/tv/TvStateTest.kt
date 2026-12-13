package com.rex.android.feature.tv

import android.view.KeyEvent
import com.rex.android.core.model.BoardWidgetStyle
import com.rex.android.core.model.SkipSegment
import com.rex.android.core.player.SkipAction
import com.rex.android.core.player.SkipMode
import com.rex.android.core.player.SkipNotice
import com.rex.android.core.player.SkipOverlayStateMachine
import com.rex.android.core.player.SkipPrompt
import org.junit.Assert.*
import org.junit.Test

class TvStateTest {
    @Test fun catalogLoginIncludesEveryInvalidCredentialState() {
        assertTrue(catalogNeedsLogin("password_invalid", true))
        assertTrue(catalogNeedsLogin("passwordInvalid", true))
        assertTrue(catalogNeedsLogin("ok", false))
        assertFalse(catalogNeedsLogin("ok", true))
    }

    @Test fun remoteKeysMapToPlaybackAndNavigation() {
        val mapping = mapOf(
            KeyEvent.KEYCODE_DPAD_CENTER to TvRemote.OK,
            KeyEvent.KEYCODE_ENTER to TvRemote.OK,
            KeyEvent.KEYCODE_NUMPAD_ENTER to TvRemote.OK,
            KeyEvent.KEYCODE_DPAD_LEFT to TvRemote.LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT to TvRemote.RIGHT,
            KeyEvent.KEYCODE_DPAD_UP to TvRemote.UP,
            KeyEvent.KEYCODE_DPAD_DOWN to TvRemote.DOWN,
            KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE to TvRemote.TOGGLE,
            KeyEvent.KEYCODE_HEADSETHOOK to TvRemote.TOGGLE,
            KeyEvent.KEYCODE_MEDIA_PLAY to TvRemote.PLAY,
            KeyEvent.KEYCODE_MEDIA_PAUSE to TvRemote.PAUSE,
            KeyEvent.KEYCODE_MEDIA_FAST_FORWARD to TvRemote.FORWARD,
            KeyEvent.KEYCODE_MEDIA_REWIND to TvRemote.REWIND,
            KeyEvent.KEYCODE_MEDIA_NEXT to TvRemote.NEXT,
            KeyEvent.KEYCODE_MEDIA_PREVIOUS to TvRemote.PREVIOUS,
            KeyEvent.KEYCODE_MENU to TvRemote.MENU,
            KeyEvent.KEYCODE_INFO to TvRemote.MENU,
            KeyEvent.KEYCODE_BOOKMARK to TvRemote.MENU,
            KeyEvent.KEYCODE_CAPTIONS to TvRemote.CAPTIONS,
            KeyEvent.KEYCODE_BACK to TvRemote.BACK,
        )
        mapping.forEach { (key, action) -> assertEquals(action, tvRemote(key)) }
        assertTrue(isTvPlaybackHardwareKey(KeyEvent.KEYCODE_INFO))
        assertTrue(isTvPlaybackHardwareKey(KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE))
        assertFalse(isTvPlaybackHardwareKey(KeyEvent.KEYCODE_DPAD_LEFT))
        assertFalse(isTvPlaybackHardwareKey(KeyEvent.KEYCODE_BACK))
        assertNull(tvRemote(KeyEvent.KEYCODE_VOLUME_UP))
    }

    @Test fun seekAcceleratesAndClampsBeforeCommit() {
        var pending: TvSeek? = null
        val steps = (1L..8L).map { number ->
            val old = pending?.position ?: 20_000
            pending = TvSeek.step(pending, 1, number * 100, 20_000, 500_000)
            requireNotNull(pending).position - old
        }
        assertEquals(listOf(10_000L, 10_000L, 10_000L, 30_000L, 30_000L, 30_000L, 30_000L, 60_000L), steps)
        val turn = TvSeek.step(pending, -1, 900, 20_000, 500_000)
        assertEquals(1, turn.presses)
        assertEquals(requireNotNull(pending).position - 10_000, turn.position)
        val expired = TvSeek.step(turn, -1, 1_701, turn.position, 500_000)
        assertEquals(1, expired.presses)
        assertEquals(0L, TvSeek.step(null, -1, 0, 2_000, 500_000).position)
        assertEquals(500_000L, TvSeek.step(null, 1, 0, 499_000, 500_000).position)
    }

    @Test fun focusMemoryKeepsParentCardWhenChildIsPopped() {
        val focus = TvFocusStack<Int>()
        focus.record(1, "home-series-7")
        focus.record(2, "episode-3")
        focus.record(3, "player-more")
        focus.remove(3)
        assertEquals("episode-3", focus.target(2))
        focus.remove(2)
        assertNull(focus.target(2))
        assertEquals("home-series-7", focus.target(1))
        focus.clear()
        assertNull(focus.target(1))
    }

    @Test fun shellBackPrefersModalDrawerAndDetailBeforeExit() {
        assertEquals(TvShellBack.DISMISS, tvShellBack(true, true, true, false, false))
        assertEquals(TvShellBack.POP, tvShellBack(false, true, false, false, false))
        assertEquals(TvShellBack.FOCUS_DRAWER, tvShellBack(false, false, false, false, false))
        assertEquals(TvShellBack.FOCUS_DRAWER, tvShellBack(false, false, false, true, true))
        assertEquals(TvShellBack.HOME, tvShellBack(false, false, true, false, false))
        assertEquals(TvShellBack.CONFIRM, tvShellBack(false, false, true, true, false))
        assertEquals(TvShellBack.EXIT, tvShellBack(false, false, true, true, true))
    }

    @Test fun playerBackClosesDrawerCancelsSeekHidesOsdAndThenExits() {
        val intro = SkipSegment("intro", "intro", 3.0, 40.0, "manual")
        val countdown = SkipPrompt.Countdown(intro, 2_000)
        assertEquals(TvPlayerBack.CLOSE_DRAWER, tvPlayerBack(true, true, TvOsd.CONTROLS, countdown, true))
        assertEquals(TvPlayerBack.CANCEL_SEEK, tvPlayerBack(false, true, TvOsd.TIMELINE, countdown, true))
        assertEquals(TvPlayerBack.HIDE_OSD, tvPlayerBack(false, false, TvOsd.TOP, countdown, true))
        assertEquals(TvPlayerBack.CANCEL_SKIP, tvPlayerBack(false, false, TvOsd.HIDDEN, countdown, false))
        assertEquals(TvPlayerBack.CONFIRM, tvPlayerBack(false, false, TvOsd.HIDDEN, null, false))
        assertEquals(TvPlayerBack.EXIT, tvPlayerBack(false, false, TvOsd.HIDDEN, null, true))
    }

    @Test fun centerSkipsImmediatelyAndNeverStealsDrawerOrTimelineFocus() {
        val intro = SkipSegment("intro", "intro", 3.0, 40.0, "manual")
        val machine = SkipOverlayStateMachine()
        fun step(action: SkipAction) =
            machine.advance(1, "movie", 12_000, listOf(intro), { SkipMode.MANUAL }, SkipNotice.BEFORE, action = action)
        assertNull(step(SkipAction.TICK))
        val action = tvSkipShortcut(TvRemote.OK, TvOsd.HIDDEN, null, false, machine.prompt)
        assertEquals(SkipAction.JUMP, action)
        assertNull(tvSkipShortcut(TvRemote.OK, TvOsd.CONTROLS, TvPanel.AUDIO, false, machine.prompt))
        assertNull(tvSkipShortcut(TvRemote.OK, TvOsd.TIMELINE, null, true, machine.prompt))
        assertEquals(40_000L, step(requireNotNull(action)))
        assertEquals(SkipAction.UNDO, tvSkipShortcut(TvRemote.OK, TvOsd.HIDDEN, null, false, SkipPrompt.Undo(intro, 4_000, 12_000)))
    }

    @Test fun everyBoardStyleHasAStableNameAndAtMostTwoFocusableRows() {
        val canonical = listOf("banner", "stack", "stackEditorial", "posterCollage", "cover", "list", "listCompact",
            "posterWall", "backdropFeature", "fullWidthBackdrop", "fullWidthPoster", "fullWidthWatchProgress", "personRail")
        val layouts = BoardWidgetStyle.entries.map { it.tvLayout }
        assertEquals(canonical, layouts.map { it.wireName })
        assertEquals(13, layouts.toSet().size)
        assertTrue(layouts.all { it.focusRows in 1..2 })
        assertEquals(setOf(TvBoardLayout.LIST, TvBoardLayout.WALL, TvBoardLayout.EDITORIAL), layouts.filter { it.focusRows == 2 }.toSet())
        assertEquals("board_section_fullWidthWatchProgress_continue", TvTags.section(BoardWidgetStyle.FULL_WIDTH_WATCH_PROGRESS, "continue"))
    }

    @Test fun tvWithoutDocumentsUiNeverCallsTheLauncher() {
        var launches = 0
        assertFalse(launchTvOptionalActivity(false) { launches++ })
        assertEquals(0, launches)
        assertTrue(launchTvOptionalActivity(true) { launches++ })
        assertEquals(1, launches)
    }

    @Test fun tagsUsedByTvAutomationAreStable() {
        assertEquals("tv_overscan_root", TvTags.ROOT)
        assertEquals("tv_nav_drawer", TvTags.DRAWER)
        assertEquals("tv_focus_card_show:42", TvTags.card("show:42"))
        assertEquals("tv_settings_left_pane", TvTags.SETTINGS_LEFT)
        assertEquals("tv_settings_right_pane", TvTags.SETTINGS_RIGHT)
        assertEquals("player_timeline", TvTags.TIMELINE)
        assertEquals("player_drawer", TvTags.PLAYER_DRAWER)
        assertEquals("player_skip_overlay", TvTags.SKIP)
        assertEquals("player_engine_switch_btn", TvTags.ENGINE)
        assertEquals("player_dual_bitmap_warning", TvTags.BITMAP_WARNING)
    }
}
