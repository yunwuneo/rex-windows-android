package com.rex.android.feature.shared

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import com.rex.android.core.model.CatalogView
import com.rex.android.core.model.MediaItem

const val DEFAULT_DRIVEMBY_URL = "https://drivemby.com"
const val DEFAULT_DRIVEMBY_NAME = "Drivemby"

val CatalogView.isConnected: Boolean get() = hasToken && authState.equals("ok", ignoreCase = true)

@Composable
fun CatalogView.connectionStatusText(): String = stringResource(when {
    isConnected -> R.string.catalog_status_connected
    authState.equals("password_invalid", ignoreCase = true) -> R.string.catalog_status_password_invalid
    else -> R.string.catalog_status_needs_login
})

val MediaItem.isCollectionFolder: Boolean get() = itemType.equals("CollectionFolder", ignoreCase = true)

private val FeedCard.mediaType get() = (item?.itemType ?: script?.type)?.lowercase()
val FeedCard.wideArtwork: String?
    get() = if (mediaType == "episode") poster ?: backdrop else backdrop ?: poster

private val FeedCard.episodeSeason get() = item?.parentIndexNumber
    ?: script?.value?.string("season")?.toIntOrNull()
private val FeedCard.episodeNumber get() = item?.indexNumber
    ?: script?.value?.string("episode")?.toIntOrNull()

@Composable
fun FeedCard.localizedSubtitle(): String? = subtitle?.takeIf { it.isNotBlank() } ?: when (mediaType) {
    "movie" -> stringResource(R.string.media_type_movie)
    "series", "tv" -> stringResource(R.string.media_type_series)
    "episode" -> stringResource(R.string.media_type_episode)
    "person" -> stringResource(R.string.media_type_person)
    else -> null
}

@Composable
fun FeedCard.episodeCardSubtitle(): String? {
    if (mediaType != "episode") return null
    val series = (item?.seriesName ?: script?.value?.string("seriesName"))?.takeIf { it.isNotBlank() }
    val code = episodeCode(episodeSeason, episodeNumber)
    val runtime = if (series == null || code == null) episodeRuntime() else null
    return listOfNotNull(series, code, runtime).joinToString(" · ")
        .ifEmpty { stringResource(R.string.media_type_episode) }
}

@Composable
fun FeedCard.seasonEpisodeSubtitle(seasonNumber: Int?): String {
    if (mediaType == "season") return localizedSubtitle().orEmpty()
    val episode = episodeNumber
    val season = episodeSeason
    val number = when {
        season != null && season != seasonNumber -> episodeCode(season, episode)
        episode != null -> stringResource(R.string.episode_number, episode)
        else -> null
    }
    return listOfNotNull(number, episodeRuntime()).joinToString(" · ")
        .ifEmpty { stringResource(R.string.media_type_episode) }
}

private fun episodeCode(season: Int?, episode: Int?): String? = when {
    season != null && episode != null -> "S${season}E$episode"
    episode != null -> "E$episode"
    season != null -> "S$season"
    else -> null
}

@Composable
private fun FeedCard.episodeRuntime(): String? {
    val minutes = item?.runTimeTicks?.raw?.takeIf { it > 0 }?.div(600_000_000)?.coerceAtLeast(1)
    return minutes?.let { stringResource(R.string.episode_runtime_minutes, it) }
        ?: script?.value?.string("durationText")?.takeIf { it.isNotBlank() }
}
