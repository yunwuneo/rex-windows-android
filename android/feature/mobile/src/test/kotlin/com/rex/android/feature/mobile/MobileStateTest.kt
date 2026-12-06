package com.rex.android.feature.mobile

import com.rex.android.core.model.BoardWidgetStyle
import org.junit.Assert.*
import org.junit.Test

class MobileStateTest {
    @Test fun windowBreakpointsMatchTheNavigationContract() {
        assertEquals(WindowBand.COMPACT, WindowBand.forWidth(599.9f))
        assertEquals(WindowBand.MEDIUM, WindowBand.forWidth(600f))
        assertEquals(WindowBand.MEDIUM, WindowBand.forWidth(839.9f))
        assertEquals(WindowBand.EXPANDED, WindowBand.forWidth(840f))
    }

    @Test fun allBoardLayoutsHaveAStableWireTagAndGeometry() {
        val spec = listOf("banner", "stack", "stackEditorial", "posterCollage", "cover", "list", "listCompact",
            "posterWall", "backdropFeature", "fullWidthBackdrop", "fullWidthPoster", "fullWidthWatchProgress", "personRail")
        assertEquals(spec, BoardWidgetStyle.entries.map { MobileTags.board(it, "id").removePrefix("board_section_").removeSuffix("_id") })
        WindowBand.entries.forEach { band ->
            BoardWidgetStyle.entries.forEach { style ->
                val layout = boardGeometry(style, band, 680f, null)
                assertTrue(layout.cardDp > 0 && layout.aspect > 0 && layout.columns >= 1 && layout.rows >= 1)
            }
        }
        assertEquals(3, boardGeometry(BoardWidgetStyle.POSTER_COLLAGE, WindowBand.COMPACT, 350f, "4x4").columns)
        assertEquals(3, boardGeometry(BoardWidgetStyle.STACK, WindowBand.COMPACT, 350f, "4x4").rows)
        assertEquals(2, boardGeometry(BoardWidgetStyle.POSTER_WALL, WindowBand.EXPANDED, 840f, null).rows)
        assertEquals(240f, boardGeometry(BoardWidgetStyle.FULL_WIDTH_WATCH_PROGRESS, WindowBand.EXPANDED, 840f, null).cardDp)
        assertEquals("home_editor_bar", MobileTags.editor)
        assertEquals("style_picker_sheet", MobileTags.stylePicker)
        assertEquals("player_drawer", MobileTags.drawer)
        assertEquals("player_dual_bitmap_warning", MobileTags.dualBitmap)
        assertEquals("player_engine_switch_btn", MobileTags.engineSwitch)
    }

    @Test fun gesturesChooseAnAxisOnlyAfterSlopAndGivePinchPriority() {
        assertEquals(TouchAction.PENDING, touchAxis(2f, 2f, 8f, 0f, 300f, 1))
        assertEquals(TouchAction.SEEK, touchAxis(-24f, 12f, 8f, 20f, 300f, 1))
        assertEquals(TouchAction.BRIGHTNESS, touchAxis(12f, -24f, 8f, 20f, 300f, 1))
        assertEquals(TouchAction.VOLUME, touchAxis(12f, -24f, 8f, 180f, 300f, 1))
        assertEquals(TouchAction.PINCH, touchAxis(0f, 0f, 8f, 180f, 300f, 2))
        assertEquals(DoubleTapAction.REWIND, doubleTapAction(20f, 300f))
        assertEquals(DoubleTapAction.TOGGLE, doubleTapAction(150f, 300f))
        assertEquals(DoubleTapAction.FORWARD, doubleTapAction(250f, 300f))
    }

    @Test fun settingsAndPlayerPanelsHaveTheExpectedCoverage() {
        assertEquals(18, PreferencePage.entries.size)
        assertEquals(7, PlayerPanel.entries.count { it != PlayerPanel.SEGMENTS })
        assertEquals(6, com.rex.android.feature.shared.WatchingPage.entries.size)
    }

    @Test fun danmuImportsBothWireFormats() {
        val source = """<i><d p="1.5,1,25,16711680,0,0,0">a &amp; b</d></i>"""
        assertEquals("1.5,1,16711680", parseDanmu(source).single().p)
        assertEquals("a & b", parseDanmu(source).single().m)
        assertEquals("hello", parseDanmu("""{"comments":[{"p":"1,1,42","m":"hello"}]}""").single().m)
    }
}
