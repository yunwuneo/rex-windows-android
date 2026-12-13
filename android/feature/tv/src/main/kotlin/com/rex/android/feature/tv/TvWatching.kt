package com.rex.android.feature.tv

import android.text.format.DateFormat
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.rex.android.core.designsystem.LocalRexColors
import com.rex.android.core.model.*
import com.rex.android.feature.shared.*
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

private val WatchingPage.tvTitle get() = when (this) {
    WatchingPage.RESUME -> R.string.tv_watch_continue_filter
    WatchingPage.CALENDAR -> R.string.tv_calendar
    WatchingPage.WATCHLIST -> R.string.tv_watchlist
    WatchingPage.FAVORITES -> R.string.tv_favorites
    WatchingPage.SUBSCRIPTIONS -> R.string.tv_subscriptions
    WatchingPage.DOWNLOADS -> R.string.tv_downloads
}

@Composable
internal fun TvWatching(environment: ViewingEnvironment?) {
    val workspace = LocalTvWorkspace.current
    val vm = workspace.watch
    val state by vm.state.collectAsState()
    val script by workspace.scriptWatch.records.collectAsState()
    val page = workspace.watching
    val data = state.data?.takeIf { it.environment == environment?.id && it.page == page }
    val today = remember { LocalDate.now() }
    val monday = today.minusDays(today.dayOfWeek.value.toLong() - 1)
    var week by rememberSaveable { mutableLongStateOf(0) }
    var selectedDay by rememberSaveable { mutableStateOf<Long?>(null) }
    val days = List(7) { monday.plusWeeks(week).plusDays(it.toLong()) }
    fun load() { environment?.id?.let { vm.refresh(it, page) } }
    LaunchedEffect(environment?.id, page) { load() }
    val flag = when (page) {
        WatchingPage.WATCHLIST -> UserMediaFlag.WATCHLIST
        WatchingPage.FAVORITES -> UserMediaFlag.FAVORITE
        else -> null
    }
    val cards = (data?.cards.orEmpty() + script[environment?.id].orEmpty()
        .filter { flag != null && flag in it.flags }.map { it.card }).distinctBy { it.focusId }
    val filteredDate = selectedDay?.let(LocalDate::ofEpochDay)
    val visible = if (page != WatchingPage.CALENDAR) cards else cards.filter { card ->
        val date = card.item?.premiereDate?.take(10)
        when {
            filteredDate != null -> date == filteredDate.toString()
            date != null -> days.any { it.toString() == date }
            else -> true
        }
    }
    val holder = rememberSaveableStateHolder()
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            TvTitle(stringResource(R.string.tv_watch), page = true)
            TvBrowseControls(WatchingPage.entries.map { entry ->
                TvBrowseControl("watch:$entry", stringResource(entry.tvTitle),
                    weight = if (entry == WatchingPage.SUBSCRIPTIONS) 1.25f else 1f,
                    selected = entry == page) { workspace.watching = entry }
            })
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val width = (maxWidth - 32.dp).coerceAtLeast(0.dp)
            holder.SaveableStateProvider(page.name) {
                TvPage {
                    if (page == WatchingPage.CALENDAR) item("watch-calendar") {
                        TvCalendarControls(days, today, selectedDay,
                            changeWeek = { week += it; selectedDay = null },
                            showToday = { week = 0; selectedDay = today.toEpochDay() },
                            selectDay = { selectedDay = if (selectedDay == it) null else it })
                    }
                    when (page) {
                        WatchingPage.RESUME -> if (cards.isNotEmpty()) {
                            item("watch-resume-hint") { TvCaption(stringResource(R.string.tv_watch_resume_options_hint)) }
                            tvBrowseGrid(cards, tvBrowseColumnCount(width, 232.dp, 3),
                                id = { "watch-resume:${it.focusId}" }) { card, edge ->
                                TvResumeCard(card, "watch-resume:${card.focusId}", edge, ::load)
                            }
                        }
                        WatchingPage.SUBSCRIPTIONS -> tvSubscriptions(data?.subscriptions.orEmpty(), environment, vm)
                        WatchingPage.DOWNLOADS -> tvDownloads(data?.downloads.orEmpty(), environment, vm)
                        else -> {
                            tvWatchCards(visible, width, page, workspace::open)
                            tvReminders(data?.reminders.orEmpty(), environment, vm)
                        }
                    }
                    val empty = visible.isEmpty() && data?.subscriptions.isNullOrEmpty() &&
                        data?.downloads.isNullOrEmpty() && data?.reminders.isNullOrEmpty()
                    if (empty && state.error == null) item("watch-status") {
                        when {
                            state.loading || data == null && environment != null ->
                                TvCaption(stringResource(R.string.tv_loading))
                            page == WatchingPage.CALENDAR && cards.isNotEmpty() ->
                                TvNotice(stringResource(R.string.tv_empty), stringResource(R.string.tv_today),
                                    { week = 0; selectedDay = null }, "watch-calendar-empty")
                            else ->
                                TvNotice(stringResource(if (page == WatchingPage.DOWNLOADS) R.string.tv_no_downloads
                                    else R.string.tv_empty), stringResource(R.string.tv_refresh), ::load, "watch-empty")
                        }
                    }
                    state.error?.let { error ->
                        item("watch-error") { TvNotice(error.message, stringResource(R.string.tv_retry), ::load, "watch-error") }
                    }
                    if (data?.fromCache == true) item("watch-cache") {
                        TvNotice(stringResource(R.string.tv_cached), stringResource(R.string.tv_retry), ::load, "watch-cache")
                    }
                    items(data?.errors.orEmpty()) { error ->
                        TvNotice("${error.source} · ${error.message}", stringResource(R.string.tv_retry), ::load)
                    }
                }
            }
        }
    }
}

@Composable
private fun TvCalendarControls(
    days: List<LocalDate>,
    today: LocalDate,
    selectedDay: Long?,
    changeWeek: (Long) -> Unit,
    showToday: () -> Unit,
    selectDay: (Long) -> Unit,
) {
    val locale = LocalConfiguration.current.locales[0]
    val date = remember(locale) { DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, "Md"), locale) }
    val weekday = remember(locale) { DateTimeFormatter.ofPattern("EEE", locale) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        TvBrowseControls(listOf(
            TvBrowseControl("calendar-prev", stringResource(R.string.tv_earlier)) { changeWeek(-1) },
            TvBrowseControl("calendar-today", stringResource(R.string.tv_today), action = showToday),
            TvBrowseControl("calendar-next", stringResource(R.string.tv_later)) { changeWeek(1) },
        ))
        Row(Modifier.fillMaxWidth().focusGroup(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            days.forEachIndexed { index, day ->
                val epoch = day.toEpochDay()
                val selected = epoch == selectedDay
                TvTile("calendar-day:$index", Modifier.weight(1f).height(72.dp)
                    .tvBrowseEdges(index == 0, index == days.lastIndex), selected = selected, focusedScale = 1.04f,
                    onClick = { selectDay(epoch) }) {
                    Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                        TvCaption(day.format(weekday), lines = 1)
                        TvText(day.format(date), lines = 1)
                        if (selected || day == today) TvDayUnderline() else Spacer(Modifier.height(8.dp))
                    }
                }
            }
        }
    }
}

@Composable
private fun TvDayUnderline() {
    val accent = LocalRexColors.current.accent
    Canvas(Modifier.size(44.dp, 8.dp).testTag("rex_day_underline")) {
        val x = size.width / 44f
        val y = size.height / 8f
        val path = Path().apply {
            moveTo(3 * x, 5.8f * y)
            cubicTo(12.5f * x, 2.4f * y, 28.5f * x, 1.8f * y, 41f * x, 4.6f * y)
        }
        drawPath(path, accent, style = Stroke(2.4.dp.toPx(), cap = StrokeCap.Round))
    }
}

private fun LazyListScope.tvWatchCards(cards: List<FeedCard>, width: Dp, page: WatchingPage, open: (FeedCard) -> Unit) {
    val wide = page == WatchingPage.CALENDAR
    val columns = tvBrowseColumnCount(width, if (wide) 218.dp else 146.dp, if (wide) 3 else 4)
    val tile = (width - 16.dp * (columns - 1)) / columns
    tvBrowseGrid(cards, columns, { "watch:$page:${it.focusId}" }) { card, edge ->
        TvMediaCard(card, "watch:$page:${card.focusId}", edge,
            width = tile, height = if (wide) tile * 0.5625f else (tile * 1.5f).coerceAtMost(240.dp),
            wide = wide, progress = wide && card.item?.userData != null) { open(card) }
    }
}

private fun LazyListScope.tvSubscriptions(subscriptions: List<Subscription>, environment: ViewingEnvironment?, vm: WatchFeedViewModel) {
    items(subscriptions, key = { "subscription:${it.id}" }) { sub ->
        val workspace = LocalTvWorkspace.current
        val card = FeedCard(sub.title, sub.posterUrl, subtitle = sub.nextAirDate)
        val open: (() -> Unit)? = when {
            sub.catalogId != null -> ({ workspace.push(TvRoute.SavedTitle(requireNotNull(sub.catalogId), sub.externalId, card)) })
            sub.installId != null -> ({
                workspace.open(ScriptMedia(requireNotNull(sub.installId), buildJsonObject {
                    put("id", sub.externalId)
                    put("title", sub.title)
                    put("mediaType", sub.mediaType)
                    sub.posterUrl?.let { put("coverUrl", it) }
                }).toCard())
            })
            else -> null
        }
        TvWatchEntry(card.title, "subscription:${sub.id}", card.poster, sub.nextAirDate, open,
            stringResource(R.string.tv_watch_remove_subscription)) { environment?.id?.let { vm.removeSubscription(it, sub.id) } }
    }
}

private fun LazyListScope.tvDownloads(downloads: List<Download>, environment: ViewingEnvironment?, vm: WatchFeedViewModel) {
    items(downloads, key = { "download:${it.id}" }) { download ->
        val workspace = LocalTvWorkspace.current
        val progress = "${download.downloadedBytes.raw / 1024u} / ${download.totalBytes.raw / 1024u} KiB"
        val card = FeedCard(download.title, download.posterUrl, subtitle = progress)
        val open: (() -> Unit)? = if (download.catalogId != null && download.itemId != null) ({
            workspace.push(TvRoute.SavedTitle(requireNotNull(download.catalogId), requireNotNull(download.itemId), card))
        }) else null
        TvWatchEntry(card.title, "download:${download.id}", card.poster, progress, open,
            stringResource(R.string.tv_watch_remove_download)) { environment?.id?.let { vm.removeDownload(it, download.id) } }
    }
}

private fun LazyListScope.tvReminders(reminders: List<EpisodeReminder>, environment: ViewingEnvironment?, vm: WatchFeedViewModel) {
    if (reminders.isEmpty()) return
    item("watch-reminders") { TvTitle(stringResource(R.string.tv_watch_reminders_heading)) }
    items(reminders, key = { "reminder:${it.id}" }) { reminder ->
        val workspace = LocalTvWorkspace.current
        val open: (() -> Unit)? = if (reminder.catalogId != null && reminder.itemId != null) ({
            workspace.push(TvRoute.SavedTitle(requireNotNull(reminder.catalogId), requireNotNull(reminder.itemId), FeedCard(reminder.seriesTitle)))
        }) else null
        TvWatchEntry(reminder.seriesTitle, "reminder:${reminder.id}", null, null, open,
            stringResource(R.string.tv_watch_dismiss_reminder)) { environment?.id?.let { vm.dismissReminder(it, reminder.id) } }
    }
}

@Composable
private fun TvWatchEntry(title: String, id: String, poster: String?, detail: String?, open: (() -> Unit)?,
                         removeLabel: String, remove: () -> Unit) {
    var options by remember { mutableStateOf(false) }
    val showOptions = { options = true }
    TvManageableBrowseEntry(title, id, detail, manage = showOptions, open = open ?: showOptions, artwork = poster)
    if (options) TvDialog(title, { options = false }) {
        if (open != null) TvButton(stringResource(R.string.tv_details), { options = false; open() }, Modifier.fillMaxWidth())
        TvButton(removeLabel, { options = false; remove() }, Modifier.fillMaxWidth())
    }
}
