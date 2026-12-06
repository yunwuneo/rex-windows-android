package com.rex.android.core.player

import com.rex.android.core.model.DanmuComment
import com.rex.android.core.model.SkipSegment
import com.rex.android.core.model.TrickplayInfo
import org.junit.Assert.*
import org.junit.Test

class OverlayStateTest {
    @Test fun countdownFreezesWhilePausedAndDoesNotRepeatWithinGeneration() {
        val machine = SkipOverlayStateMachine()
        val segment = SkipSegment("one", "intro", 0.0, 90.0, "emby")
        fun advance(generation: Long = 1, elapsed: Long = 0, paused: Boolean = false) =
            machine.advance(generation, "movie", 20_000, listOf(segment), { SkipMode.AUTO }, SkipNotice.BEFORE,
                elapsed, paused, keepManual = false)
        assertNull(advance())
        assertEquals(3_000L, (machine.prompt as SkipPrompt.Countdown).remainingMs)
        assertNull(advance(elapsed = 1200, paused = true))
        assertEquals(3_000L, (machine.prompt as SkipPrompt.Countdown).remainingMs)
        assertEquals(90_000L, advance(elapsed = 3000))
        assertNull(advance())
        assertNull(machine.prompt)
        assertNull(advance(generation = 2))
        assertTrue(machine.prompt is SkipPrompt.Countdown)
    }

    @Test fun supportsSingleUndoAndCancel() {
        val machine = SkipOverlayStateMachine()
        val segments = listOf(SkipSegment("one", "intro", 0.0, 20.0, "manual"))
        fun step(notice: SkipNotice, action: SkipAction = SkipAction.TICK) =
            machine.advance(1, "movie", 5_000, segments, { SkipMode.AUTO }, notice, action = action)
        assertEquals(20_000L, step(SkipNotice.AFTER))
        assertEquals(5_000L, step(SkipNotice.AFTER, SkipAction.UNDO))
        assertNull(step(SkipNotice.AFTER))
        assertTrue(machine.prompt is SkipPrompt.Manual)
    }

    @Test fun danmuAllocatesLanesAndFiltersAndResetsOnSeek() {
        val engine = DanmuEngine(listOf(
            DanmuComment("0,1,16777215", "scroll"),
            DanmuComment("0,5,16777215", "top"),
            DanmuComment("0,4,16777215", "bottom"),
            DanmuComment("0,5,0", "blocked"),
            DanmuComment("10,5,0", "next"),
        ), DanmuSettings(keywordFilters = listOf("blocked")))
        val frame = engine.frame(0, 0f, 300f, 3, false) { 50f }
        assertEquals(listOf(0, 1, 2), frame.map { it.lane })
        assertEquals(listOf("scroll", "top", "bottom"), frame.map { it.comment.text })
        val slower = engine.frame(100, .1f, 300f, 3, true) { 50f }
        assertEquals(297.375f, slower[0].x, .001f)
        engine.seek(10_000)
        assertEquals(listOf("next"), engine.frame(10_000, 0f, 300f, 3, false) { 50f }.map { it.comment.text })
    }

    @Test fun mapsTrickplayAtlasAndRejectsHeaderInjection() {
        val timeline = PlayerTimelineModel(100_000, 0, 0,
            trickplay = TrickplayInfo(320, 180, 4, 3, 26, 1000),
            catalogId = "cat", itemId = "episode", mediaSourceId = "one")
        assertEquals(TrickplayTile("rex-img://localhost/trickplay/cat/episode/320/1?msid=one",
            640, 0, 320, 180), timeline.trickplayAt(14_000))
        assertEquals("Rex", fileHeaderOptions(mapOf("User-Agent" to "Rex"))["user-agent"])
        assertThrows(IllegalArgumentException::class.java) { fileHeaderOptions(mapOf("X-Source" to "2\r\n3")) }
    }
}
