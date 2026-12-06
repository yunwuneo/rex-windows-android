package com.rex.android.core.designsystem

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

object RexIcons {
    val Home = icon("Home") {
        moveTo(3f, 10f); lineTo(12f, 3f); lineTo(21f, 10f); verticalLineTo(20f)
        horizontalLineTo(15f); verticalLineTo(14f); horizontalLineTo(9f); verticalLineTo(20f)
        horizontalLineTo(3f); close()
    }
    val Play = icon("Play") { moveTo(8f, 4f); lineTo(20f, 12f); lineTo(8f, 20f); close() }
    val Pause = icon("Pause") { moveTo(9f, 5f); verticalLineTo(19f); moveTo(15f, 5f); verticalLineTo(19f) }
    val Search = icon("Search") {
        moveTo(15.5f, 10f); quadTo(15.5f, 4.5f, 10f, 4.5f); quadTo(4.5f, 4.5f, 4.5f, 10f)
        quadTo(4.5f, 15.5f, 10f, 15.5f); quadTo(15.5f, 15.5f, 15.5f, 10f)
        moveTo(14f, 14f); lineTo(20f, 20f)
    }
    val Library = icon("Library") {
        moveTo(4f, 4f); verticalLineTo(19f); horizontalLineTo(20f)
        moveTo(8f, 6f); verticalLineTo(16f); moveTo(12f, 5f); verticalLineTo(16f)
        moveTo(16f, 6f); lineTo(20f, 16f)
    }
    val Captions = icon("Captions") {
        moveTo(3f, 6f); horizontalLineTo(21f); verticalLineTo(18f); horizontalLineTo(3f); close()
        moveTo(6f, 12f); horizontalLineTo(10f); moveTo(13f, 12f); horizontalLineTo(18f)
        moveTo(6f, 15f); horizontalLineTo(14f)
    }
    val Discover = icon("Discover") {
        moveTo(12f, 3f); lineTo(21f, 12f); lineTo(12f, 21f); lineTo(3f, 12f); close()
        moveTo(9f, 15f); lineTo(10f, 10f); lineTo(15f, 9f); lineTo(14f, 14f); close()
    }
    val Settings = icon("Settings") {
        moveTo(4f, 6f); horizontalLineTo(20f); moveTo(8f, 3f); verticalLineTo(9f)
        moveTo(4f, 12f); horizontalLineTo(20f); moveTo(16f, 9f); verticalLineTo(15f)
        moveTo(4f, 18f); horizontalLineTo(20f); moveTo(10f, 15f); verticalLineTo(21f)
    }
    private fun icon(name: String, draw: androidx.compose.ui.graphics.vector.PathBuilder.() -> Unit): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
            path(stroke = SolidColor(Color.Black), strokeLineWidth = 1.75f,
                strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round, pathBuilder = draw)
        }.build()
}

/** Rows of 32 logical pixels. Each player frame adds a separate leg and eye layer. */
object PixelDinoMatrix {
    data class Run(val x: Int, val y: Int, val width: Int, val color: Color)
    private val ink = Color(0xFF253A63)
    private val skin = Color(0xFFA8C2FF)
    private val shade = Color(0xFF6083D3)
    private val light = Color(0xFFF2F5FA)
    private val spark = Color(0xFFF5B942)

    private val silhouette = listOf(
        Run(16, 4, 11, ink), Run(14, 5, 14, ink), Run(13, 6, 16, ink),
        Run(13, 7, 17, ink), Run(12, 8, 18, ink), Run(12, 9, 18, ink),
        Run(12, 10, 18, ink), Run(12, 11, 18, ink), Run(12, 12, 16, ink),
        Run(12, 13, 10, ink), Run(12, 14, 13, ink), Run(2, 15, 2, ink), Run(11, 15, 13, ink),
        Run(2, 16, 3, ink), Run(10, 16, 14, ink), Run(2, 17, 21, ink),
        Run(3, 18, 19, ink), Run(4, 19, 18, ink), Run(5, 20, 17, ink),
        Run(7, 21, 14, ink), Run(9, 22, 11, ink), Run(10, 23, 9, ink), Run(11, 24, 7, ink),
    )
    private val body = listOf(
        Run(16, 5, 11, skin), Run(15, 6, 13, skin), Run(14, 7, 15, skin),
        Run(13, 8, 16, skin), Run(13, 9, 16, skin), Run(13, 10, 16, skin),
        Run(13, 11, 15, skin), Run(13, 12, 8, skin), Run(13, 13, 6, shade),
        Run(13, 14, 10, shade), Run(12, 15, 9, skin), Run(11, 16, 9, skin),
        Run(4, 17, 17, skin), Run(5, 18, 16, skin), Run(6, 19, 15, skin),
        Run(7, 20, 13, shade), Run(9, 21, 10, shade), Run(11, 22, 7, shade),
        Run(12, 23, 5, shade), Run(20, 9, 8, light), Run(23, 10, 5, light),
    )
    private val legs = listOf(
        listOf(Run(10, 25, 4, shade), Run(10, 26, 3, ink), Run(17, 25, 3, shade), Run(18, 26, 4, ink)),
        listOf(Run(12, 25, 4, shade), Run(11, 26, 4, ink), Run(17, 25, 4, shade), Run(19, 26, 3, ink)),
        listOf(Run(13, 25, 5, shade), Run(14, 26, 4, ink), Run(14, 27, 6, ink)),
    )

    fun frame(index: Int): List<Run> = silhouette + body + legs[index.mod(legs.size)] +
        if (index.mod(12) == 11) listOf(Run(17, 8, 2, ink)) else
            listOf(Run(17, 7, 2, ink), Run(17, 8, 1, spark), Run(18, 8, 1, ink))
}
