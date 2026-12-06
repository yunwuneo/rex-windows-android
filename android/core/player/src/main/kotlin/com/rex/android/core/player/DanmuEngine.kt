package com.rex.android.core.player

import com.rex.android.core.model.DanmuComment

enum class DanmuMode { SCROLL, TOP, BOTTOM }

data class DanmuSettings(
    val enabled: Boolean = true, val opacity: Float = .85f, val maxLines: Int = 8,
    val lineSpacing: Float = 1.12f, val allowScroll: Boolean = true, val allowTop: Boolean = true,
    val allowBottom: Boolean = true, val keywordFilters: List<String> = emptyList(),
)

class DanmuEngine(comments: List<DanmuComment>, private val settings: DanmuSettings) {
    data class Comment(val atMs: Long, val mode: DanmuMode, val color: Int, val text: String)
    data class Visible(val comment: Comment, val lane: Int, val x: Float, val width: Float,
        val speed: Float, val age: Float = 0f)

    private val timeline = comments.mapNotNull { comment ->
        val fields = comment.p.split(',', limit = 4)
        val time = fields.firstOrNull()?.toDoubleOrNull()?.takeIf { it.isFinite() && it >= 0 } ?: return@mapNotNull null
        val content = comment.m.trim().take(300)
        if (content.isBlank() || settings.keywordFilters.any { it.isNotBlank() && content.contains(it, true) }) {
            return@mapNotNull null
        }
        val mode = when (fields.getOrNull(1)) {
            "4" -> DanmuMode.BOTTOM.takeIf { settings.allowBottom }
            "5" -> DanmuMode.TOP.takeIf { settings.allowTop }
            else -> DanmuMode.SCROLL.takeIf { settings.allowScroll }
        } ?: return@mapNotNull null
        val color = fields.getOrNull(2)?.toIntOrNull()?.takeIf { it in 0..0xFFFFFF } ?: 0xFFFFFF
        Comment((time * 1000).toLong(), mode, color or 0xFF000000.toInt(), content)
    }.sortedBy { it.atMs }
    private val active = mutableListOf<Visible>()
    private var cursor = 0
    private var position = -1L
    private var previousWidth = 0f

    fun seek(toMs: Long) {
        val index = timeline.binarySearchBy(toMs) { it.atMs }
        cursor = if (index < 0) -index - 1 else index
        while (cursor > 0 && timeline[cursor - 1].atMs == toMs) cursor--
        active.clear()
        position = toMs
    }

    fun frame(positionMs: Long, elapsedSeconds: Float, width: Float, lines: Int, reducedMotion: Boolean,
        measure: (String) -> Float): List<Visible> {
        if (!settings.enabled || width <= 0 || lines <= 0) return emptyList()
        if (positionMs < position || positionMs - position > 1_500 || width != previousWidth) seek(positionMs)
        previousWidth = width
        position = positionMs
        val dt = elapsedSeconds.coerceIn(0f, .1f)
        val scale = if (reducedMotion) .6f else 1f
        active.replaceAll { it.copy(x = it.x - it.speed * scale * dt, age = it.age + dt) }
        active.removeAll {
            it.lane >= lines || if (it.speed > 0f) it.x + it.width <= 0 else it.age >= 4f
        }
        var budget = 64
        while (cursor < timeline.size && timeline[cursor].atMs <= positionMs && budget-- > 0) {
            val item = timeline[cursor++]
            if (item.atMs < positionMs - 500) continue
            val textWidth = measure(item.text)
            val scrolling = item.mode == DanmuMode.SCROLL
            val speed = if (scrolling) (textWidth + width) / 8f else 0f
            val lanes = if (item.mode == DanmuMode.BOTTOM) (lines - 1 downTo 0) else (0 until lines)
            val lane = lanes.firstOrNull { lane ->
                active.none { other ->
                    if (other.lane != lane) false
                    else if (!scrolling || other.speed == 0f) true
                    else {
                        val gap = width - (other.x + other.width)
                        val remaining = (other.x + other.width).coerceAtLeast(0f) / other.speed
                        gap < 12f || speed > other.speed && gap / (speed - other.speed) < remaining
                    }
                }
            } ?: continue
            active += Visible(item, lane, if (scrolling) width else (width - textWidth) / 2, textWidth, speed)
        }
        return active.toList()
    }
}
