package com.rex.android.feature.tv

internal enum class TvPlayerControl(val focusId: String) {
    BACK("player-top"),
    SKIP("player-skip"),
    TIMELINE("player-timeline"),
    PREVIOUS("player-previous"),
    PLAY("player-play"),
    NEXT("player-next"),
    EPISODES("player-control:EPISODES"),
    SUBTITLES("player-control:SUBTITLES"),
    AUDIO("player-control:AUDIO"),
    MORE("player-more"),
}

internal val tvPlayerActions = listOf(
    TvPlayerControl.PREVIOUS, TvPlayerControl.PLAY, TvPlayerControl.NEXT, TvPlayerControl.EPISODES,
    TvPlayerControl.SUBTITLES, TvPlayerControl.AUDIO, TvPlayerControl.MORE,
)

internal fun tvPlayerControlAfter(
    current: TvPlayerControl,
    key: TvRemote,
    actions: List<TvPlayerControl>,
    lastAction: TvPlayerControl,
    skipVisible: Boolean,
): TvPlayerControl? {
    val skip = TvPlayerControl.SKIP.takeIf { skipVisible }
    return when (current) {
        TvPlayerControl.BACK -> when (key) {
            TvRemote.DOWN -> skip ?: TvPlayerControl.TIMELINE
            TvRemote.RIGHT -> TvPlayerControl.TIMELINE
            else -> null
        }
        TvPlayerControl.SKIP -> when (key) {
            TvRemote.UP -> TvPlayerControl.BACK
            TvRemote.DOWN -> TvPlayerControl.TIMELINE
            else -> null
        }
        TvPlayerControl.TIMELINE -> when (key) {
            TvRemote.UP -> skip ?: TvPlayerControl.BACK
            TvRemote.DOWN -> lastAction.takeIf { it in actions } ?: TvPlayerControl.PLAY
            else -> null
        }
        else -> when (key) {
            TvRemote.LEFT -> actions.getOrNull(actions.indexOf(current) - 1)
            TvRemote.RIGHT -> actions.getOrNull(actions.indexOf(current) + 1)
            TvRemote.UP -> TvPlayerControl.TIMELINE
            else -> null
        }
    }
}
