package com.rex.android.feature.shared

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import coil3.compose.AsyncImagePainter
import coil3.compose.SubcomposeAsyncImage
import coil3.compose.SubcomposeAsyncImageContent
import com.rex.android.core.model.normalizeExternalImageUri

@Composable
fun DetailTitle(title: String, logoUrl: String?, logoWidth: Dp, logoHeight: Dp, text: @Composable () -> Unit) {
    val logo = normalizeExternalImageUri(logoUrl)
    if (logo == null) {
        text()
    } else {
        SubcomposeAsyncImage(
            model = logo,
            contentDescription = title,
            contentScale = ContentScale.Fit,
            alignment = Alignment.CenterStart,
        ) {
            val state by painter.state.collectAsState()
            if (state is AsyncImagePainter.State.Success) {
                SubcomposeAsyncImageContent(Modifier.widthIn(max = logoWidth).fillMaxWidth().height(logoHeight))
            } else {
                text()
            }
        }
    }
}
