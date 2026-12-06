@file:OptIn(kotlinx.serialization.ExperimentalSerializationApi::class)

package com.rex.android.core.model

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNames
import kotlinx.serialization.json.JsonObject

@Serializable
data class CatalogView(
    val id: String,
    val kind: String,
    val name: String,
    val serverUrl: String,
    val latestServerUrl: String,
    val backupUrls: List<String>,
    val allowHttp: Boolean,
    val userName: String,
    val userId: String,
    val serverId: String,
    val deviceId: String,
    val hasPassword: Boolean,
    val hasToken: Boolean,
    val authState: String,
    val preferOriginalStrm: Boolean,
    val rev: Long,
    val createdAt: Long,
    val modifiedAt: Long,
)

@Serializable
data class MediaItem(
    val id: String,
    val catalogId: String,
    val name: String,
    val itemType: String,
    val isFolder: Boolean,
    val serverId: String? = null,
    val parentId: String? = null,
    val collectionType: String? = null,
    val sortName: String? = null,
    val overview: String? = null,
    val productionYear: Int? = null,
    val premiereDate: String? = null,
    val dateCreated: String? = null,
    val runTimeTicks: Ticks? = null,
    val providerIds: Map<String, String> = emptyMap(),
    val genres: List<String>,
    val studios: List<String>,
    val images: ItemImages,
    val userData: MediaUserData? = null,
    val mediaSources: List<MediaSource>,
    val seriesId: String? = null,
    val seriesName: String? = null,
    val seasonId: String? = null,
    val seasonName: String? = null,
    val parentIndexNumber: Int? = null,
    val indexNumber: Int? = null,
    val indexNumberEnd: Int? = null,
    val childCount: Int? = null,
    val communityRating: Double? = null,
    val people: List<MediaPerson>,
    val chapters: List<MediaChapter>,
    val trickplay: Map<String, Map<String, TrickplayInfo>> = emptyMap(),
)

@Serializable
data class ItemImages(
    val primaryUrl: String? = null,
    val backdropUrl: String? = null,
    val logoUrl: String? = null,
)

@Serializable
data class MediaUserData(
    val key: String? = null,
    val isFavorite: Boolean,
    val isWatchlisted: Boolean,
    val played: Boolean,
    val playbackPositionTicks: Ticks,
    val playCount: Long,
    val lastPlayedDate: String? = null,
    val playedPercentage: Double? = null,
    val unplayedItemCount: Long? = null,
)

@Serializable
data class MediaPerson(
    val id: String? = null,
    val name: String,
    val role: String? = null,
    val kind: String? = null,
    val primaryUrl: String? = null,
)

@Serializable
data class MediaChapter(
    val startPositionTicks: Ticks,
    val name: String? = null,
    val markerType: String? = null,
    val imageTag: String? = null,
)

@Serializable
data class MediaSource(
    val id: String,
    val name: String? = null,
    val container: String? = null,
    val size: Bytes? = null,
    val runTimeTicks: Ticks? = null,
    val protocol: String? = null,
    val isSmb: Boolean,
    val originDrive: String? = null,
    val originDirectory: String? = null,
    val originFileName: String? = null,
    val mediaStreams: List<Track>,
)

@Serializable
data class Track(
    val index: Int? = null,
    val kind: String? = null,
    val codec: String? = null,
    val isExternal: Boolean,
    val isTextSubtitleStream: Boolean,
    val displayTitle: String? = null,
    val language: String? = null,
    val isDefault: Boolean,
    val bitRate: Bytes? = null,
    val width: Int? = null,
    val height: Int? = null,
    val channels: Int? = null,
    val channelLayout: String? = null,
    val sampleRate: Int? = null,
    val videoRange: String? = null,
    val videoRangeType: String? = null,
    val profile: String? = null,
    val realFrameRate: Double? = null,
    val colorSpace: String? = null,
    val colorPrimaries: String? = null,
    val bitDepth: Int? = null,
)

@Serializable
data class PlaybackInfo(
    val mediaSources: List<MediaSource>,
    val playSessionId: String? = null,
    val errorCode: String? = null,
)

@Serializable
data class Watch(
    val id: String,
    val itemId: String,
    val name: String,
    val mediaSourceId: String? = null,
    val sourceName: String? = null,
    val client: String? = null,
    val deviceName: String? = null,
    val startedAt: String? = null,
    val stoppedAt: String? = null,
    val playbackPositionTicks: Ticks,
    val runTimeTicks: Ticks? = null,
    val completed: Boolean = false,
    val playedPercentage: Double? = null,
)

@Serializable
data class TrickplayInfo(
    @SerialName("Width") @JsonNames("width") val width: Int,
    @SerialName("Height") @JsonNames("height") val height: Int,
    @SerialName("TileWidth") @JsonNames("tileWidth") val tileWidth: Int,
    @SerialName("TileHeight") @JsonNames("tileHeight") val tileHeight: Int,
    @SerialName("ThumbnailCount") @JsonNames("thumbnailCount") val thumbnailCount: Int,
    @SerialName("Interval") @JsonNames("interval") val interval: Int,
)

@Serializable
data class BoardSection(
    @JsonNames("id") val sectionId: String,
    val title: String,
    val subtitle: String? = null,
    val style: BoardWidgetStyle,
    val variant: String? = null,
    val visible: Boolean = true,
    @JsonNames("limit") val maxItems: Int? = null,
    @JsonNames("dataSource") val source: JsonObject,
)

@Serializable
data class HomeBoard(
    val id: String,
    val environmentId: String,
    val name: String,
    val sourceType: String,
    val sourceUrl: String? = null,
    val locked: Boolean,
    val schemaVersion: Long,
    val sections: List<BoardSection>,
    val lastSyncedAt: Long? = null,
    val lastSyncError: String? = null,
    val sortOrder: Long,
    val rev: Long,
    val createdAt: Long,
    val modifiedAt: Long,
)

@Serializable
data class ViewingEnvironment(
    val id: String,
    val name: String,
    val avatarId: String,
    val customAvatarPath: String? = null,
    val customAvatarUrl: String? = null,
    val activeBoardId: String? = null,
    val sidebarConfig: JsonElement,
    val lastRouteJson: String,
    val sortOrder: Long,
    val rev: Long,
    val createdAt: Long,
    val modifiedAt: Long,
)

@Serializable
data class RexModule(
    val installId: String,
    val sourceId: String? = null,
    val widgetId: String,
    val title: String,
    val version: String,
    val requiredVersion: String,
    val description: String? = null,
    val author: String? = null,
    val site: String? = null,
    val iconUrl: String? = null,
    val locationKind: String,
    val sourceUrl: String? = null,
    val originalFileName: String? = null,
    val isDisabled: Boolean,
    val hasPreviousVersion: Boolean,
    val installRev: Long,
    val rev: Long,
    val capabilities: List<String>,
    val metadata: JsonObject,
)

@Serializable
data class DanmuComment(
    val p: String,
    val m: String,
)

@Serializable
data class DanmuComments(
    val comments: List<DanmuComment>,
)

@Serializable
data class SkipSegment(
    val id: String,
    val kind: String,
    val start: Double,
    val end: Double,
    val source: String,
)

@Serializable
data class SkipSegments(
    val segments: List<SkipSegment>,
    val manualRecords: List<ManualSkipSegment>,
)

@Serializable
data class ManualSkipSegment(
    val id: String,
    val kind: String,
    val anchor: String,
    val startSec: Double,
    val endSec: Double,
    val scope: String,
    val title: String? = null,
)

@Serializable
data class ServiceConfig(
    val serviceId: String,
    val serviceKind: String,
    val config: JsonElement,
    val hasSecret: Boolean,
    val hasSecondarySecret: Boolean,
    val maskedHint: String? = null,
    val rev: Long,
    val createdAt: Long,
    val modifiedAt: Long,
)

@Serializable
data class SmbShare(
    val id: String,
    val name: String,
    val host: String,
    val port: Int,
    val share: String,
    val rootPath: String,
    val authMode: String,
    val userName: String? = null,
    val domain: String? = null,
    val hasPassword: Boolean,
    val aliases: List<String>,
    val rev: Long,
    val createdAt: Long,
    val modifiedAt: Long,
)

@Serializable
data class PlaybackReport(
    val kind: String,
    val sessionUuid: String,
    val catalogId: String,
    val itemId: String,
    val mediaSourceId: String? = null,
    val playSessionId: String,
    val positionTicks: Ticks,
    val runtimeTicks: Ticks? = null,
    val isPaused: Boolean = false,
    val completed: Boolean = false,
)

@Serializable
data class Subscription(
    val id: String,
    val environmentId: String,
    val sourceKind: String,
    val catalogId: String? = null,
    val installId: String? = null,
    val externalId: String,
    val mediaType: String,
    val title: String,
    val posterUrl: String? = null,
    val tmdbId: String? = null,
    val imdbId: String? = null,
    val status: String,
    val nextAirDate: String? = null,
    val nextSeason: Long? = null,
    val nextEpisode: Long? = null,
    val notifyEnabled: Boolean,
    val metadata: JsonElement,
    val rev: Long,
    val createdAt: Long,
    val modifiedAt: Long,
)

@Serializable
data class EpisodeReminder(
    val id: String,
    val subscriptionId: String? = null,
    val catalogId: String? = null,
    val itemId: String? = null,
    val seriesTitle: String,
    val seasonNumber: Long? = null,
    val episodeNumber: Long? = null,
    val airAt: Long? = null,
    val remindOffsetMin: Long,
    val triggerKind: String,
    val status: String,
    val notifiedAt: Long? = null,
    val createdAt: Long,
    val modifiedAt: Long,
)

@Serializable
data class Download(
    val id: String,
    val environmentId: String? = null,
    val sourceKind: String,
    val catalogId: String? = null,
    val itemId: String? = null,
    val mediaSourceId: String? = null,
    val title: String,
    val subtitle: String? = null,
    val posterUrl: String? = null,
    val localRelPath: String? = null,
    val status: String,
    val totalBytes: Bytes,
    val downloadedBytes: Bytes,
    val errorMessage: String? = null,
    val createdAt: Long,
    val modifiedAt: Long,
    val completedAt: Long? = null,
)

@Serializable
enum class BoardWidgetStyle {
    @SerialName("banner") BANNER,
    @SerialName("stack") STACK,
    @SerialName("stackEditorial") STACK_EDITORIAL,
    @SerialName("posterCollage") POSTER_COLLAGE,
    @SerialName("cover") COVER,
    @SerialName("list") LIST,
    @SerialName("listCompact") LIST_COMPACT,
    @SerialName("posterWall") POSTER_WALL,
    @SerialName("backdropFeature") BACKDROP_FEATURE,
    @SerialName("fullWidthBackdrop") FULL_WIDTH_BACKDROP,
    @SerialName("fullWidthPoster") FULL_WIDTH_POSTER,
    @SerialName("fullWidthWatchProgress") FULL_WIDTH_WATCH_PROGRESS,
    @SerialName("personRail") PERSON_RAIL,
}

typealias Catalog = CatalogView
typealias Season = MediaItem
typealias Episode = MediaItem
@Serializable
data class SettingRecord(val key: String, val value: JsonElement, val rev: Long, val modifiedAt: Long)

@Serializable
data class MediaList(val items: List<MediaItem>, val totalRecordCount: Long = 0, val fromCache: Boolean = false)

@Serializable
data class PlaybackTarget(
    val mediaSourceId: String,
    val playSessionId: String? = null,
    val uri: String,
    val headers: Map<String, String> = emptyMap(),
    val subtitles: List<String> = emptyList(),
    val allowHttp: Boolean = false,
    val allowPrivateSource: Boolean = false,
    val runTimeTicks: Ticks? = null,
    val subtitleFailures: Int = 0,
) {
    override fun toString() = "PlaybackTarget"
}
