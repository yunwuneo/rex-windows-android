package com.rex.android

import android.app.Application
import android.content.Context
import coil3.ImageLoader
import coil3.SingletonImageLoader
import com.rex.android.core.nativebridge.RexCoreRepository
import com.rex.android.core.network.RexImgCachePolicy
import com.rex.android.core.network.RexImgFetcher
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

class RexApplication : Application(), SingletonImageLoader.Factory {
    val core by lazy {
        RexCoreRepository(this, if (packageName.endsWith(".tv")) "android-tv" else "android-mobile")
    }

    override fun newImageLoader(context: Context): ImageLoader =
        ImageLoader.Builder(context).components {
            add(RexImgCachePolicy())
            add(RexImgFetcher.Factory(core))
        }.build()

    private val lifecycle = Mutex()
    suspend fun shutdown() = lifecycle.withLock { core.shutdown() }
}
