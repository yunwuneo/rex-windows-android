package com.rex.android.core.player

import com.rex.android.core.model.SkipSegment

enum class SkipMode { OFF, MANUAL, AUTO }
enum class SkipNotice { NONE, BEFORE, AFTER }
enum class SkipAction { TICK, JUMP, CANCEL, UNDO }

sealed interface SkipPrompt {
    val segment: SkipSegment
    data class Manual(override val segment: SkipSegment) : SkipPrompt
    data class Countdown(override val segment: SkipSegment, val remainingMs: Long) : SkipPrompt
    data class Undo(override val segment: SkipSegment, val remainingMs: Long, val returnMs: Long) : SkipPrompt
}

class SkipOverlayStateMachine {
    private var key: Pair<Long, String>? = null
    private val handled = mutableSetOf<String>()
    var prompt: SkipPrompt? = null
        private set

    fun advance(
        generation: Long,
        mediaId: String,
        positionMs: Long,
        segments: List<SkipSegment>,
        mode: (String) -> SkipMode,
        notice: SkipNotice,
        elapsedMs: Long = 0,
        paused: Boolean = false,
        seeking: Boolean = false,
        keepManual: Boolean = true,
        action: SkipAction = SkipAction.TICK,
    ): Long? {
        val session = generation to mediaId
        if (key != session) {
            key = session
            handled.clear()
            prompt = null
        }
        val active = prompt
        when (action) {
            SkipAction.JUMP -> if (active != null && active !is SkipPrompt.Undo) {
                return jump(active.segment, positionMs, if (active is SkipPrompt.Countdown) notice else SkipNotice.NONE)
            }
            SkipAction.CANCEL -> if (active is SkipPrompt.Countdown) {
                handled.add(active.segment.id)
                prompt = if (keepManual) SkipPrompt.Manual(active.segment) else null
                return null
            }
            SkipAction.UNDO -> if (active is SkipPrompt.Undo) {
                prompt = null
                return active.returnMs
            }
            SkipAction.TICK -> Unit
        }
        if (active is SkipPrompt.Undo && active.remainingMs > elapsedMs && !seeking) {
            prompt = active.copy(remainingMs = active.remainingMs - elapsedMs)
            return null
        }
        if (seeking) {
            prompt = null
            return null
        }
        for (segment in segments) {
            val selected = mode(segment.kind)
            val alreadyHandled = segment.id in handled
            val position = positionMs / 1000.0
            val end = if (alreadyHandled) segment.end else segment.end - .5
            if (selected == SkipMode.OFF || position < segment.start || position >= end ||
                alreadyHandled && !keepManual || paused && active?.segment?.id != segment.id) continue

            if (alreadyHandled || selected == SkipMode.MANUAL) {
                prompt = SkipPrompt.Manual(segment)
                return null
            }
            if (notice != SkipNotice.BEFORE) return jump(segment, positionMs, notice)
            val remaining = if (active is SkipPrompt.Countdown && active.segment.id == segment.id) {
                active.remainingMs - if (paused) 0 else elapsedMs
            } else 3_000
            if (remaining <= 0) return jump(segment, positionMs, notice)
            prompt = SkipPrompt.Countdown(segment, remaining)
            return null
        }
        prompt = null
        return null
    }

    private fun jump(segment: SkipSegment, positionMs: Long, notice: SkipNotice): Long {
        handled.add(segment.id)
        prompt = if (notice == SkipNotice.AFTER) SkipPrompt.Undo(segment, 4_000, positionMs) else null
        return (segment.end * 1000).toLong()
    }
}
