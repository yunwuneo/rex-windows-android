package com.rex.android.core.designsystem

import android.graphics.Bitmap
import android.util.LruCache
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

data class HeroPalette(val ambient: Color, val blackOverlayAlpha: Float)

private val cache = LruCache<String, HeroPalette>(96)

suspend fun extractAmbientColor(key: String, bitmap: Bitmap): HeroPalette = withContext(Dispatchers.Default) {
    cache.get(key)?.let { return@withContext it }
    val sample = Bitmap.createScaledBitmap(bitmap, 48, 48, true)
    val software = if (sample.config == Bitmap.Config.HARDWARE) sample.copy(Bitmap.Config.ARGB_8888, false) else sample
    val pixels = IntArray(48 * 48)
    try {
        software.getPixels(pixels, 0, 48, 0, 0, 48, 48)
    } finally {
        if (software !== sample) software.recycle()
        if (sample !== bitmap) sample.recycle()
    }
    val weights = DoubleArray(512)
    val channels = Array(512) { DoubleArray(3) }
    var brightest = Color.Black
    var maxLuma = 0f
    for (pixel in pixels) {
        val color = Color(pixel)
        if (color.alpha < .5f) continue
        val luma = color.luminance()
        if (luma > maxLuma) {
            brightest = color
            maxLuma = luma
        }
        val saturation = maxOf(color.red, color.green, color.blue) - minOf(color.red, color.green, color.blue)
        val weight = (0.15 + saturation) * (1 - 0.75 * luma)
        val bucket = (pixel shr 21 and 7) * 64 + (pixel shr 13 and 7) * 8 + (pixel shr 5 and 7)
        weights[bucket] += weight
        channels[bucket][0] += color.red * weight
        channels[bucket][1] += color.green * weight
        channels[bucket][2] += color.blue * weight
    }
    val bucket = weights.indices.maxBy { weights[it] }
    val ambient = if (weights[bucket] == 0.0) RexColors.Dark.page else {
        val (r, g, b) = channels[bucket].map { (it / weights[bucket]).toFloat() }
        Color(r, g, b)
    }
    HeroPalette(ambient, contrastOverlayAlpha(brightest)).also { cache.put(key, it) }
}

fun contrastOverlayAlpha(background: Color, foreground: Color = RexColors.Dark.text): Float {
    var low = 0f
    var high = 1f
    repeat(16) {
        val mid = (low + high) / 2
        val darkened = Color.Black.copy(alpha = mid).compositeOver(background).luminance()
        if ((foreground.luminance() + 0.05f) / (darkened + 0.05f) >= 4.5f) high = mid else low = mid
    }
    return high
}
