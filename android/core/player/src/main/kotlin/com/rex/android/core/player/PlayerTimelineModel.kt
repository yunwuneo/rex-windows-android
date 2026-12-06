package com.rex.android.core.player

import com.rex.android.core.model.MediaChapter
import com.rex.android.core.model.SkipSegment
import com.rex.android.core.model.TrickplayInfo
import java.net.URLEncoder

data class PlayerTimelineModel(
    val durationMs: Long,
    val positionMs: Long,
    val bufferedMs: Long,
    val chapters: List<MediaChapter> = emptyList(),
    val segments: List<SkipSegment> = emptyList(),
    val trickplay: TrickplayInfo? = null,
    val catalogId: String? = null,
    val itemId: String? = null,
    val mediaSourceId: String? = null,
) {
    fun fraction(ms: Long): Float = if (durationMs <= 0) 0f
        else (ms.toDouble() / durationMs).coerceIn(0.0, 1.0).toFloat()

    fun chapterAt(ms: Long): MediaChapter? =
        chapters.filter { it.startPositionTicks.raw / 10_000 <= ms }.maxByOrNull { it.startPositionTicks.raw }

    fun trickplayAt(ms: Long): TrickplayTile? {
        val (w, h, columns, rows, count, interval) = trickplay ?: return null
        val catalog = catalogId ?: return null
        val item = itemId ?: return null
        if (w !in 64..1920 || h <= 0 || rows !in 1..128 || columns !in 1..128 || count <= 0 || interval <= 0) return null
        val cell = (ms.coerceAtLeast(0) / interval).coerceAtMost(count.toLong() - 1).toInt()
        val perTile = rows * columns
        val tile = cell / perTile
        val index = cell % perTile
        fun encode(s: String) = URLEncoder.encode(s, "UTF-8").replace("+", "%20")
        val query = mediaSourceId?.let { "?msid=${encode(it)}" }.orEmpty()
        val uri = "rex-img://localhost/trickplay/${encode(catalog)}/${encode(item)}/$w/$tile$query"
        return TrickplayTile(uri, (index % columns) * w, (index / columns) * h, w, h)
    }
}

data class TrickplayTile(val uri: String, val x: Int, val y: Int, val width: Int, val height: Int)
