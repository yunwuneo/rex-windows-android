package com.rex.android.feature.mobile

import com.rex.android.core.model.normalizeExternalImageUri
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import com.rex.android.core.designsystem.*
import com.rex.android.feature.shared.FeedCard
import com.rex.android.feature.shared.UiState
import com.rex.android.feature.shared.isCollectionFolder
import com.rex.android.feature.shared.episodeCardSubtitle
import com.rex.android.feature.shared.localizedSubtitle
import com.rex.android.feature.shared.wideArtwork
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal enum class WindowBand { COMPACT, MEDIUM, EXPANDED;
    companion object {
        fun forWidth(width: Float) = when {
            width < 600 -> COMPACT
            width < 840 -> MEDIUM
            else -> EXPANDED
        }
    }
}
internal val LocalBand = staticCompositionLocalOf { WindowBand.COMPACT }
internal val LocalLocale = staticCompositionLocalOf { "en" }
internal val LocalWorkspace = staticCompositionLocalOf<MobileWorkspace> { error("Workspace missing") }
internal val LocalPlay = staticCompositionLocalOf<MobilePlaybackActions> { error("Playback actions missing") }
internal val LocalSnackbar = staticCompositionLocalOf<SnackbarHostState> { error("Snackbar host missing") }

@Composable internal fun ScreenTitle(title: String) = Text(title, style = LocalRexTypography.current.page)
@Composable internal fun SectionTitle(title: String, modifier: Modifier = Modifier) =
    Text(title, modifier, style = LocalRexTypography.current.section)
@Composable internal fun Secondary(text: String, modifier: Modifier = Modifier, maxLines: Int = Int.MAX_VALUE) =
    Text(text, modifier, color = LocalRexColors.current.textMuted, style = LocalRexTypography.current.caption,
        maxLines = maxLines, overflow = TextOverflow.Ellipsis)

@Composable
internal fun CoverImage(url: String?, modifier: Modifier = Modifier, crop: ContentScale = ContentScale.Crop) {
    Box(modifier.background(LocalRexColors.current.group)) {
        val image = normalizeExternalImageUri(url)
        if (image != null) {
            AsyncImage(model = image, contentDescription = null, modifier = Modifier.matchParentSize(), contentScale = crop)
        } else {
            Icon(RexIcons.Play, null, Modifier.align(Alignment.Center).size(22.dp),
                tint = LocalRexColors.current.textSubtle)
        }
    }
}

@Composable
internal fun PosterTile(card: FeedCard, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val shape = LocalRexShapes.current.card
    Column(modifier.clickable(onClick = onClick)) {
        val collection = card.item?.isCollectionFolder == true
        val artwork = if (collection) card.wideArtwork else card.poster
        CoverImage(artwork, Modifier.fillMaxWidth().aspectRatio(if (collection) 16f / 9 else 2f / 3).clip(shape)
            .border(1.dp, LocalRexColors.current.line, shape))
        Text(card.title, Modifier.padding(top = 6.dp), maxLines = 1, overflow = TextOverflow.Ellipsis,
            style = LocalRexTypography.current.bodyStrong)
        val meta = card.meta()
        if (meta.isNotEmpty()) Secondary(meta, Modifier.padding(top = 2.dp), maxLines = 1)
    }
}

@Composable
internal fun FeedCard.meta() = listOfNotNull(year, rating?.takeIf { it > 0 }?.let {
    "★ ${java.lang.String.format(java.util.Locale.ROOT, "%.1f", it)}"
}, (episodeCardSubtitle() ?: localizedSubtitle())?.takeIf { it.isNotBlank() }).joinToString(" · ")

@Composable
internal fun InlineNotice(text: String, retry: (() -> Unit)? = null, modifier: Modifier = Modifier) {
    val colors = LocalRexColors.current
    Surface(modifier.fillMaxWidth(), shape = LocalRexShapes.current.control, color = colors.warningSoft) {
        Row(Modifier.padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Text(text, Modifier.weight(1f).padding(vertical = 6.dp), color = colors.warning,
                style = LocalRexTypography.current.body)
            retry?.let { TextButton(onClick = it) { Text(stringResource(R.string.retry)) } }
        }
    }
}

@Composable
internal fun LoadFeedback(state: UiState<*>, retry: (() -> Unit)? = null) {
    if (state.loading) LinearProgressIndicator(Modifier.fillMaxWidth())
    state.error?.let { InlineNotice(it.message, retry) }
}

@Composable
internal fun EmptyPanel(title: String, description: String? = null, action: String? = null, onAction: () -> Unit = {}) {
    Box(Modifier.fillMaxWidth().padding(vertical = 36.dp), contentAlignment = Alignment.Center) {
        Column(Modifier.widthIn(max = 360.dp).padding(horizontal = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Icon(RexIcons.Library, null, Modifier.size(64.dp), tint = LocalRexColors.current.textSubtle)
            SectionTitle(title)
            description?.let { Secondary(it) }
            action?.let { Button(onClick = onAction) { Text(it) } }
        }
    }
}

@Composable
internal fun GlyphButton(glyph: String, label: String, enabled: Boolean = true, onClick: () -> Unit) {
    IconButton(onClick = onClick, enabled = enabled) {
        Text(glyph, Modifier.accessibleLabel(label), style = LocalRexTypography.current.emphasis)
    }
}

private fun Modifier.accessibleLabel(label: String): Modifier = semantics { contentDescription = label }

@Composable
internal fun DialogText(title: String, label: String, initial: String = "", onDismiss: () -> Unit,
                         onSubmit: (String) -> Unit) {
    var value by remember { mutableStateOf(initial) }
    AlertDialog(onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { OutlinedTextField(value, { value = it }, label = { Text(label) }, singleLine = true) },
        confirmButton = { TextButton(onClick = { onSubmit(value.trim()); onDismiss() }, enabled = value.isNotBlank()) {
            Text(stringResource(R.string.save))
        } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel)) } })
}

@Composable
internal fun ImportDocument(mime: Array<String>, maxBytes: Int, onRead: (String, String) -> Unit): () -> Unit {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    val errorMessage = stringResource(R.string.file_failed)
    val currentRead by rememberUpdatedState(onRead)
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            try {
                val document = withContext(Dispatchers.IO) {
                    context.documentName(uri) to context.readDocument(uri, maxBytes)
                }
                currentRead(document.first, document.second)
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                snackbar.showSnackbar(errorMessage)
            }
        }
    }
    return { launcher.launch(mime) }
}

@Composable
internal fun ExportDocument(onExport: suspend () -> String): (String) -> Unit {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    val currentExport by rememberUpdatedState(onExport)
    val errorMessage = stringResource(R.string.file_failed)
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null) scope.launch {
            try {
                val content = currentExport()
                withContext(Dispatchers.IO) {
                    requireNotNull(context.contentResolver.openOutputStream(uri, "wt")).bufferedWriter(Charsets.UTF_8).use {
                        it.write(content)
                    }
                }
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                snackbar.showSnackbar(errorMessage)
            }
        }
    }
    return { launcher.launch(it) }
}

internal fun Context.documentName(uri: Uri): String =
    contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    } ?: uri.lastPathSegment.orEmpty().substringAfterLast('/')

internal fun Context.readDocument(uri: Uri, limit: Int): String =
    requireNotNull(contentResolver.openInputStream(uri)).use { input ->
        val bytes = ByteArrayOutputStream()
        val buffer = ByteArray(8192)
        while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            require(bytes.size() + count <= limit)
            bytes.write(buffer, 0, count)
        }
        bytes.toString(Charsets.UTF_8.name())
    }
