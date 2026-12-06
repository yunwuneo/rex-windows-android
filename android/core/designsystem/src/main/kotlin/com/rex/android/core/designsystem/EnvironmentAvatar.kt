package com.rex.android.core.designsystem

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp

val environmentAvatarPresets = List(24) { "rex-" + (it + 1).toString().padStart(2, '0') }

private val avatarColors = listOf(
    Color(0xFF203D72), Color(0xFF55407E), Color(0xFF185663), Color(0xFF264969),
    Color(0xFF873E46), Color(0xFF7C4B26), Color(0xFF315D4F), Color(0xFF5F3A5F),
)

@Composable
fun EnvironmentAvatar(id: String?, name: String, modifier: Modifier = Modifier) {
    val index = environmentAvatarPresets.indexOf(id)
    val color = avatarColors[(if (index < 0) 0 else index) % avatarColors.size]
    val ink = Color(0xFFF2F5FA)
    if (index < 0 || index / 8 == 2) {
        Box(modifier.clip(CircleShape).background(color), contentAlignment = Alignment.Center) {
            Text(name.firstOrNull()?.uppercase() ?: "R", color = ink, style = LocalRexTypography.current.bodyStrong)
        }
    } else Canvas(modifier.clip(CircleShape).background(color)) {
        val unit = size.minDimension
        val stroke = 1.6.dp.toPx()
        if (index / 8 == 0) {
            drawRoundRect(ink.copy(alpha = .92f), topLeft = Offset(unit * .22f, unit * .28f),
                size = Size(unit * .56f, unit * .44f), cornerRadius = androidx.compose.ui.geometry.CornerRadius(unit * .08f),
                style = Stroke(stroke))
            val mark = Path().apply {
                moveTo(unit * .43f, unit * .39f)
                lineTo(unit * .63f, unit * .5f)
                lineTo(unit * .43f, unit * .61f)
                close()
            }
            drawPath(mark, if (index % 2 == 0) ink else Color(0xFFF5B942))
        } else {
            val start = Offset(unit * .24f, unit * .64f)
            val crest = Offset(unit * (.45f + (index % 3) * .05f), unit * .36f)
            drawLine(ink, start, crest, stroke, StrokeCap.Round)
            drawLine(ink, crest, Offset(unit * .75f, unit * .64f), stroke, StrokeCap.Round)
            drawCircle(Color(0xFFF5B942), unit * .055f, Offset(unit * .71f, unit * .33f))
        }
    }
}
