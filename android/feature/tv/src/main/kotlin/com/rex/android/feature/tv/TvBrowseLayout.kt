@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.rex.android.feature.tv

import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.LocalRexColors
import com.rex.android.core.designsystem.LocalRexTypography
import com.rex.android.feature.shared.UiState
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first

@Composable
internal fun Modifier.tvBrowseEdges(first: Boolean = true, last: Boolean = true): Modifier {
    val drawer = LocalTvDrawer.current
    return focusProperties {
        if (first) left = drawer ?: FocusRequester.Cancel
        if (last) right = FocusRequester.Cancel
    }
}

internal data class TvBrowseControl(
    val id: String,
    val label: String,
    val weight: Float = 1f,
    val selected: Boolean = false,
    val action: () -> Unit,
)

@Composable
internal fun TvBrowseControls(controls: List<TvBrowseControl>) {
    Row(Modifier.fillMaxWidth().focusGroup(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        controls.forEachIndexed { index, control ->
            key(control.id) {
                TvButton(control.label, control.action,
                    Modifier.weight(control.weight).tvBrowseEdges(index == 0, index == controls.lastIndex),
                    control.id, selected = control.selected)
            }
        }
    }
}

@Composable
internal fun TvBrowseEntry(
    title: String,
    id: String,
    modifier: Modifier = Modifier,
    detail: String? = null,
    status: String? = null,
    warning: Boolean = false,
    enabled: Boolean = true,
    artwork: String? = null,
    onLongClick: (() -> Unit)? = null,
    open: () -> Unit,
) {
    val colors = LocalRexColors.current
    TvTile(id, modifier.heightIn(min = 56.dp), enabled = enabled, focusedScale = 1.02f,
        onLongClick = onLongClick, onClick = open) {
        Row(Modifier.fillMaxWidth().align(Alignment.Center).padding(horizontal = 14.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            artwork?.let { TvArtwork(it, Modifier.size(40.dp, 54.dp).clip(RoundedCornerShape(6.dp))) }
            Column(Modifier.weight(1f)) {
                TvText(title, style = LocalRexTypography.current.bodyStrong, lines = 2)
                detail?.takeIf { it.isNotBlank() }?.let { TvCaption(it, lines = 1) }
            }
            status?.let { TvCaption(it, Modifier.widthIn(max = 176.dp), lines = 2,
                color = if (warning) colors.warning else colors.textMuted) }
        }
    }
}

@Composable
internal fun TvManageableBrowseEntry(
    title: String,
    id: String,
    detail: String? = null,
    status: String? = null,
    warning: Boolean = false,
    artwork: String? = null,
    manage: () -> Unit,
    open: () -> Unit,
) {
    val manageLabel = stringResource(R.string.tv_library_manage_entry, title)
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        TvBrowseEntry(title, id, Modifier.weight(1f).tvBrowseEdges(last = false), detail, status, warning, artwork = artwork,
            onLongClick = manage, open = open)
        TvButton(stringResource(R.string.tv_more), manage, Modifier.heightIn(min = 56.dp).tvBrowseEdges(first = false)
            .semantics { contentDescription = manageLabel }, "$id:options")
    }
}

internal fun <T> LazyListScope.tvBrowseGrid(
    entries: List<T>,
    columns: Int,
    id: (T) -> String,
    content: @Composable RowScope.(T, Modifier) -> Unit,
) {
    items(entries.chunked(columns), key = { id(it.first()) }) { row ->
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            row.forEachIndexed { index, entry ->
                key(id(entry)) { content(entry, Modifier.tvBrowseEdges(index == 0, index == row.lastIndex)) }
            }
        }
    }
}

@Composable
internal fun <T> tvBrowseResult(
    updates: StateFlow<UiState<T>>,
    query: String,
    revision: Int,
    request: () -> Unit,
): UiState<T> {
    val state by updates.collectAsState()
    var loaded by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(updates, query, revision) {
        request()
        val result = updates.first { !it.loading }
        if (result.error == null) loaded = query
    }
    return if (loaded == query && state.data != null) state
    else state.copy(data = null, loading = state.error == null)
}

internal fun tvBrowseColumnCount(width: Dp, minTile: Dp, maxColumns: Int): Int =
    ((width + 16.dp) / (minTile + 16.dp)).toInt().coerceIn(1, maxColumns)
