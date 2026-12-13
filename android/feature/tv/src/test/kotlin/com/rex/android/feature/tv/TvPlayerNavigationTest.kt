package com.rex.android.feature.tv

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TvPlayerNavigationTest {
    @Test fun actionsFollowTheirVisibleOrderInBothDirections() {
        tvPlayerActions.zipWithNext().forEach { (left, right) ->
            assertEquals(right, move(left, TvRemote.RIGHT))
            assertEquals(left, move(right, TvRemote.LEFT))
        }
        assertNull(move(tvPlayerActions.first(), TvRemote.LEFT))
        assertNull(move(tvPlayerActions.last(), TvRemote.RIGHT))
    }

    @Test fun timelineRestoresLastActionAndEveryActionReturnsUpToTimeline() {
        tvPlayerActions.forEach { action ->
            assertEquals(TvPlayerControl.TIMELINE, move(action, TvRemote.UP))
            assertEquals(action, move(TvPlayerControl.TIMELINE, TvRemote.DOWN, last = action))
        }
    }

    @Test fun unavailableEpisodesAreSkippedAndCannotBecomeTheTimelineReturnTarget() {
        val actions = tvPlayerActions - setOf(TvPlayerControl.PREVIOUS, TvPlayerControl.NEXT)
        assertNull(move(TvPlayerControl.PLAY, TvRemote.LEFT, actions))
        assertEquals(TvPlayerControl.EPISODES, move(TvPlayerControl.PLAY, TvRemote.RIGHT, actions))
        assertEquals(TvPlayerControl.PLAY, move(TvPlayerControl.TIMELINE, TvRemote.DOWN, actions, TvPlayerControl.NEXT))
    }

    @Test fun skipPromptIsReachableAboveTimelineAndBelowTopBar() {
        assertEquals(TvPlayerControl.SKIP, move(TvPlayerControl.TIMELINE, TvRemote.UP, skip = true))
        assertEquals(TvPlayerControl.SKIP, move(TvPlayerControl.BACK, TvRemote.DOWN, skip = true))
        assertEquals(TvPlayerControl.TIMELINE, move(TvPlayerControl.SKIP, TvRemote.DOWN, skip = true))
        assertEquals(TvPlayerControl.BACK, move(TvPlayerControl.SKIP, TvRemote.UP, skip = true))
        assertEquals(TvPlayerControl.BACK, move(TvPlayerControl.TIMELINE, TvRemote.UP))
        assertEquals(TvPlayerControl.TIMELINE, move(TvPlayerControl.BACK, TvRemote.DOWN))
    }

    @Test fun seekRecencyDoesNotAcceptAnExpiredOrEarlierClock() {
        val seek = TvSeek(50_000L, 1, 1, 1_000L)
        assertTrue(seek.isRecent(1_000L))
        assertTrue(seek.isRecent(1_800L))
        assertFalse(seek.isRecent(1_801L))
        assertFalse(seek.isRecent(999L))
    }

    private fun move(
        current: TvPlayerControl, key: TvRemote, actions: List<TvPlayerControl> = tvPlayerActions,
        last: TvPlayerControl = TvPlayerControl.PLAY, skip: Boolean = false,
    ) = tvPlayerControlAfter(current, key, actions, last, skip)
}
