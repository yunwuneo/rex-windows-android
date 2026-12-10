package com.rex.android.core.designsystem

import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

data class RexColors(
    val isDark: Boolean,
    val page: Color,
    val surface: Color,
    val group: Color,
    val text: Color,
    val textMuted: Color,
    val textSubtle: Color,
    val accent: Color,
    val accentSoft: Color,
    val onAccent: Color,
    val line: Color,
    val lineStrong: Color,
    val success: Color,
    val successSoft: Color,
    val warning: Color,
    val warningSoft: Color,
    val danger: Color,
    val dangerSoft: Color,
    val scrim: Color,
    val mediaScrim: Color,
    val glassTier1: Color,
    val glassTier2: Color,
    val glassTier3: Color,
    val reducedTransparencySolid: Color,
) {
    fun material(): ColorScheme = (if (isDark) darkColorScheme() else lightColorScheme()).copy(
        primary = accent, onPrimary = onAccent, primaryContainer = accentSoft, onPrimaryContainer = accent,
        secondary = accent, onSecondary = onAccent, secondaryContainer = group, onSecondaryContainer = text,
        tertiary = accent, onTertiary = onAccent, tertiaryContainer = group, onTertiaryContainer = text,
        background = page, onBackground = text, surface = surface, onSurface = text,
        surfaceVariant = group, onSurfaceVariant = textMuted, outline = line, outlineVariant = lineStrong,
        error = danger, onError = if (isDark) Color(0xFF1C0908) else Color.White,
        errorContainer = dangerSoft, onErrorContainer = danger, scrim = scrim,
        surfaceTint = Color.Transparent, surfaceContainer = group,
        surfaceContainerLow = surface, surfaceContainerLowest = page,
        surfaceContainerHigh = group, surfaceContainerHighest = group,
    )

    companion object {
        val Light = RexColors(
            isDark = false,
            page = Color(0xFFF4F3EF),
            surface = Color(0xFFFFFFFF),
            group = Color(0xFFEBEDF2),
            text = Color(0xFF1C2433),
            textMuted = Color(0xFF526075),
            textSubtle = Color(0xFF66748A),
            accent = Color(0xFF2457D5),
            accentSoft = Color(0x1F2457D5),
            onAccent = Color(0xFFFFFFFF),
            line = Color(0x1A000000),
            lineStrong = Color(0x29000000),
            success = Color(0xFF1B7F45),
            successSoft = Color(0x1F1B7F45),
            warning = Color(0xFFA15C00),
            warningSoft = Color(0x1AA15C00),
            danger = Color(0xFFC2362F),
            dangerSoft = Color(0x1AC2362F),
            scrim = Color(0x660C1018),
            mediaScrim = Color(0x8C000000),
            glassTier1 = Color(0xDBFFFFFF),
            glassTier2 = Color(0xE0FFFFFF),
            glassTier3 = Color(0xE6FFFFFF),
            reducedTransparencySolid = Color(0xFFFFFFFF),
        )

        val Dark = RexColors(
            isDark = true,
            page = Color(0xFF121723),
            surface = Color(0xFF1C2434),
            group = Color(0xFF242F44),
            text = Color(0xFFF2F5FA),
            textMuted = Color(0xFFABB7CA),
            textSubtle = Color(0xFF8999B0),
            accent = Color(0xFF9AB5FF),
            accentSoft = Color(0x269AB5FF),
            onAccent = Color(0xFF0E1A3A),
            line = Color(0x24FFFFFF),
            lineStrong = Color(0x38FFFFFF),
            success = Color(0xFF6FD69A),
            successSoft = Color(0x296FD69A),
            warning = Color(0xFFF2B866),
            warningSoft = Color(0x24F2B866),
            danger = Color(0xFFFF8A80),
            dangerSoft = Color(0x24FF8A80),
            scrim = Color(0x8F04060A),
            mediaScrim = Color(0x8C000000),
            glassTier1 = Color(0xDB1C2434),
            glassTier2 = Color(0xE01C2434),
            glassTier3 = Color(0xE61C2434),
            reducedTransparencySolid = Color(0xFF1C2434),
        )

        val CinemaDark = RexColors(
            isDark = true,
            page = Color(0xFF0D111A),
            surface = Color(0xE6121723),
            group = Color(0x14FFFFFF),
            text = Color(0xFFF2F5FA),
            textMuted = Color(0xBDF2F5FA),
            textSubtle = Color(0x8FF2F5FA),
            accent = Color(0xFF9AB5FF),
            accentSoft = Color(0x2E9AB5FF),
            onAccent = Color(0xFF0E1A3A),
            line = Color(0x24FFFFFF),
            lineStrong = Color(0x3DFFFFFF),
            success = Color(0xFF6FD69A),
            successSoft = Color(0x296FD69A),
            warning = Color(0xFFF2B866),
            warningSoft = Color(0x29F2B866),
            danger = Color(0xFFFF8A80),
            dangerSoft = Color(0x29FF8A80),
            scrim = Color(0x9904060A),
            mediaScrim = Color(0x8C000000),
            glassTier1 = Color(0xDB121723),
            glassTier2 = Color(0xE0121723),
            glassTier3 = Color(0xE6121723),
            reducedTransparencySolid = Color(0xFF141A27),
        )
    }
}

object RexExtendedColors {
    val skip = mapOf(
        "intro" to Color(0xFFF5B942), "credits" to Color(0xFF8B7CFF), "recap" to Color(0xFF4CC9F0),
        "preview" to Color(0xFF6FD69A), "clips" to Color(0xFFF48FB1),
    )
}

data class RexTypography(val tv: Boolean, val wide: Boolean = false) {
    private fun style(mobile: Int, mobileLine: Int, large: Int, largeLine: Int, weight: FontWeight) =
        TextStyle(fontSize = (if (tv) large else mobile).sp, lineHeight = (if (tv) largeLine else mobileLine).sp,
            fontFamily = FontFamily.SansSerif, fontWeight = weight)
    val microBadge = style(11, 14, 13, 18, FontWeight.SemiBold)
    val caption = style(12, 18, 16, 22, FontWeight.Medium).let {
        if (tv) it else it.copy(lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None))
    }
    val body = style(14, 21, 18, 26, FontWeight.Normal)
    val bodyStrong = style(14, 20, 18, 24, FontWeight.SemiBold)
    val emphasis = style(16, 22, 20, 28, FontWeight.SemiBold)
    val section = style(20, 28, 24, 32, FontWeight.SemiBold)
    val page = style(if (wide) 28 else 26, if (wide) 34 else 32, 32, 40, FontWeight.Bold)
    val hero = style(if (wide) 40 else 32, if (wide) 44 else 38, 44, 50, FontWeight.Bold)
        .copy(letterSpacing = (-0.01).let { (it * if (tv) 44 else if (wide) 40 else 32).sp })
    val path = caption.copy(fontFamily = FontFamily.Monospace)
}

fun TextStyle.tabular(): TextStyle = copy(fontFeatureSettings = "tnum")

data class RexShapes(val tv: Boolean) {
    val control = RoundedCornerShape(if (tv) 10.dp else 8.dp)
    val badge = RoundedCornerShape(6.dp)
    val card = RoundedCornerShape(14.dp)
    val panel = RoundedCornerShape(20.dp)
    val pill = RoundedCornerShape(999.dp)
}

data class RexSpacing(val tv: Boolean = false, val widthDp: Int = 0) {
    val xxs = 4.dp
    val xs = 8.dp
    val sm = 12.dp
    val md = 16.dp
    val lg = 24.dp
    val xl = 32.dp
    val xxl = 48.dp
    val pageHorizontal = when {
        tv -> 48.dp
        widthDp >= 840 -> 28.dp
        widthDp >= 600 -> 24.dp
        else -> 16.dp
    }
    val pageVertical = if (tv) 27.dp else 0.dp
    val sectionGap = if (tv || widthDp >= 600) 32.dp else 24.dp
    val sectionHeaderGap = if (tv) 16.dp else 12.dp
    val cardGap = if (tv) 20.dp else if (widthDp >= 600) 16.dp else 12.dp
}

val LocalRexColors = staticCompositionLocalOf { RexColors.Dark }
val LocalRexTypography = staticCompositionLocalOf { RexTypography(false) }
val LocalRexShapes = staticCompositionLocalOf { RexShapes(false) }
val LocalRexSpacing = staticCompositionLocalOf { RexSpacing() }
val LocalRexReducedMotion = staticCompositionLocalOf { false }
val LocalRexReducedTransparency = staticCompositionLocalOf { false }

@Composable
fun RexTheme(
    tv: Boolean = false, dark: Boolean = isSystemInDarkTheme(), cinema: Boolean = false,
    tvCinemaPriority: Boolean = true, reducedMotion: Boolean = false, reducedTransparency: Boolean = false,
    followSystemMotion: Boolean = true,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val resolver = context.contentResolver
    val width = LocalConfiguration.current.screenWidthDp
    val colors = when {
        cinema -> RexColors.CinemaDark
        dark || tv && tvCinemaPriority -> RexColors.Dark
        else -> RexColors.Light
    }
    var systemReduced by remember(resolver) { mutableStateOf(false) }
    DisposableEffect(resolver) {
        fun readScale() {
            systemReduced = Settings.Global.getFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
        }
        val observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
            override fun onChange(selfChange: Boolean) = readScale()
        }
        resolver.registerContentObserver(Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE), false, observer)
        readScale()
        onDispose { resolver.unregisterContentObserver(observer) }
    }
    val type = remember(tv, width >= 600) { RexTypography(tv, width >= 600) }
    val shapes = remember(tv) { RexShapes(tv) }
    CompositionLocalProvider(
        LocalRexColors provides colors, LocalRexTypography provides type, LocalRexShapes provides shapes,
        LocalRexSpacing provides RexSpacing(tv, width), LocalRexReducedMotion provides (reducedMotion || followSystemMotion && systemReduced),
        LocalRexReducedTransparency provides reducedTransparency,
    ) {
        MaterialTheme(
            colorScheme = colors.material(),
            typography = Typography(bodyLarge = type.body, bodyMedium = type.body, titleMedium = type.emphasis,
                headlineSmall = type.section, headlineMedium = type.page, labelSmall = type.microBadge),
        ) {
            Surface(
                modifier = Modifier.fillMaxSize().testTag("rex_theme_root"),
                color = colors.page,
                contentColor = colors.text,
            ) {
                CompositionLocalProvider(LocalContentColor provides colors.text) {
                    content()
                }
            }
        }
    }
}

@Composable
fun Modifier.rexOverlaySurface(tier: Int = 2): Modifier {
    val colors = LocalRexColors.current
    val solid = LocalRexReducedTransparency.current
    val shape = LocalRexShapes.current.card
    val tint = if (solid) colors.reducedTransparencySolid else when (tier) {
        1 -> colors.glassTier1
        3 -> colors.glassTier3
        else -> colors.glassTier2
    }
    return background(tint, shape).border(1.dp, if (solid || tier == 3) colors.lineStrong else colors.line, shape)
}
