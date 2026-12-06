package com.rex.android.feature.mobile

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import kotlin.math.abs
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

internal enum class TouchAction { PENDING, SEEK, BRIGHTNESS, VOLUME, HOLD, PINCH }
internal enum class DoubleTapAction { REWIND, TOGGLE, FORWARD }

internal fun touchAxis(dx: Float, dy: Float, slop: Float, x: Float, width: Float, pointers: Int): TouchAction = when {
    pointers >= 2 -> TouchAction.PINCH
    maxOf(abs(dx), abs(dy)) <= slop -> TouchAction.PENDING
    abs(dx) >= abs(dy) -> TouchAction.SEEK
    x < width / 2 -> TouchAction.BRIGHTNESS
    else -> TouchAction.VOLUME
}

internal fun doubleTapAction(x: Float, width: Float) = when {
    x < width / 3 -> DoubleTapAction.REWIND
    x > width * 2 / 3 -> DoubleTapAction.FORWARD
    else -> DoubleTapAction.TOGGLE
}

internal data class TouchCallbacks(
    val tap: () -> Unit,
    val doubleTap: (DoubleTapAction) -> Unit,
    val hold: (Boolean) -> Unit,
    val seekPreview: (Float?) -> Unit,
    val seek: (Float) -> Unit,
    val vertical: (TouchAction, Float, Boolean) -> Unit,
    val pinch: (Boolean) -> Unit,
)

@Composable
internal fun Modifier.playerTouch(enabled: Boolean, identity: Any, callbacks: TouchCallbacks): Modifier {
    val actions by rememberUpdatedState(callbacks)
    val scope = rememberCoroutineScope()
    if (!enabled) return this
    return pointerInput(identity) {
        var firstTap: Pair<Long, Offset>? = null
        var singleTap: Job? = null
        try {
            awaitEachGesture {
                val down = awaitFirstDown()
                val slop = viewConfiguration.touchSlop
                var action = TouchAction.PENDING
                var displacement = Offset.Zero
                var cumulativeZoom = 1f
                var pinched = false
                var wasReleased = false
                var canceled = false
                var releaseTime = down.uptimeMillis
                val start = down.position
                try {
                    val threshold = withTimeoutOrNull(320) {
                        while (action == TouchAction.PENDING && !wasReleased && !canceled) {
                            val event = awaitPointerEvent()
                            val pointer = event.changes.firstOrNull { it.id == down.id }
                            if (pointer == null || pointer.isConsumed) {
                                canceled = true
                            } else {
                                displacement = pointer.position - start
                                val pointers = event.changes.count { it.pressed }
                                wasReleased = pointers == 0
                                releaseTime = pointer.uptimeMillis
                                if (!wasReleased) {
                                    action = touchAxis(displacement.x, displacement.y, slop, start.x, size.width.toFloat(), pointers)
                                    if (action != TouchAction.PENDING) event.changes.forEach { it.consume() }
                                }
                            }
                        }
                        true
                    }
                    if (threshold == null) {
                        action = TouchAction.HOLD
                        actions.hold(true)
                    } else if (action == TouchAction.PENDING && wasReleased && !canceled) {
                        val previous = firstTap
                        if (previous != null && releaseTime - previous.first in 40..viewConfiguration.doubleTapTimeoutMillis &&
                            (start - previous.second).getDistance() < slop * 5) {
                            singleTap?.cancel()
                            firstTap = null
                            actions.doubleTap(doubleTapAction(start.x, size.width.toFloat()))
                        } else {
                            firstTap = releaseTime to start
                            singleTap?.cancel()
                            singleTap = scope.launch {
                                delay(viewConfiguration.doubleTapTimeoutMillis)
                                firstTap = null
                                actions.tap()
                            }
                        }
                    }
                    if (action == TouchAction.SEEK) actions.seekPreview(displacement.x / size.width.coerceAtLeast(1))
                    if (action == TouchAction.BRIGHTNESS || action == TouchAction.VOLUME) {
                        actions.vertical(action, -displacement.y / size.height.coerceAtLeast(1), true)
                    }
                    while (!wasReleased && !canceled && action != TouchAction.PENDING) {
                        val event = awaitPointerEvent()
                        val pointer = event.changes.firstOrNull { it.id == down.id }
                        if (event.changes.any { it.isConsumed }) { canceled = true; break }
                        val pointers = event.changes.count { it.pressed }
                        if (pointers == 0) { wasReleased = true; break }
                        if (pointers >= 2 && action != TouchAction.PINCH) {
                            if (action == TouchAction.HOLD) actions.hold(false)
                            if (action == TouchAction.SEEK) actions.seekPreview(null)
                            action = TouchAction.PINCH
                        }
                        if (pointer != null) displacement = pointer.position - start
                        when (action) {
                            TouchAction.SEEK -> actions.seekPreview(displacement.x / size.width.coerceAtLeast(1))
                            TouchAction.BRIGHTNESS, TouchAction.VOLUME -> actions.vertical(action, -displacement.y / size.height.coerceAtLeast(1), false)
                            TouchAction.PINCH -> {
                                cumulativeZoom *= event.calculateZoom()
                                if (!pinched && (cumulativeZoom > 1.13f || cumulativeZoom < .89f)) {
                                    pinched = true
                                    actions.pinch(cumulativeZoom > 1f)
                                }
                            }
                            else -> Unit
                        }
                        event.changes.forEach { it.consume() }
                    }
                    if (action == TouchAction.SEEK && wasReleased && !canceled) {
                        actions.seek(displacement.x / size.width.coerceAtLeast(1))
                    }
                } finally {
                    if (action == TouchAction.HOLD) actions.hold(false)
                    if (action == TouchAction.SEEK) actions.seekPreview(null)
                }
            }
        } finally {
            singleTap?.cancel()
        }
    }
}
