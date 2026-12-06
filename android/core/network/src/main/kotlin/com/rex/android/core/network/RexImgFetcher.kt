package com.rex.android.core.network

import coil3.Uri
import coil3.decode.DataSource
import coil3.decode.ImageSource
import coil3.fetch.Fetcher
import coil3.fetch.SourceFetchResult
import coil3.ImageLoader
import coil3.intercept.Interceptor
import coil3.request.CachePolicy
import coil3.request.ImageRequest
import coil3.request.ImageResult
import coil3.request.Options
import com.rex.android.core.nativebridge.RexCoreRepository
import okio.Path.Companion.toPath

class RexImgFetcher private constructor(
    private val uri: Uri,
    private val options: Options,
    private val repository: RexCoreRepository,
) : Fetcher {
    override suspend fun fetch(): SourceFetchResult {
        val file = repository.fetchRexImgFile(uri.toString())
        return SourceFetchResult(
            source = ImageSource(file.filePath.toPath(), options.fileSystem),
            mimeType = file.contentType,
            dataSource = DataSource.DISK,
        )
    }

    class Factory(private val repository: RexCoreRepository) : Fetcher.Factory<Uri> {
        override fun create(data: Uri, options: Options, imageLoader: ImageLoader): Fetcher? =
            if (data.scheme == "rex-img") RexImgFetcher(data, options, repository) else null
    }
}

class RexImgCachePolicy : Interceptor {
    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val data = chain.request.data
        val isRexImage = when (data) {
            is Uri -> data.scheme == "rex-img"
            is String -> data.startsWith("rex-img://")
            is android.net.Uri -> data.scheme == "rex-img"
            else -> false
        }
        if (!isRexImage) return chain.proceed()
        val builder = chain.request.newBuilder().diskCachePolicy(CachePolicy.DISABLED)
        return chain.withRequest(builder.build()).proceed()
    }
}
