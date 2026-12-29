package io.github.faisalmahdy.roomleft

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import java.time.Instant
import java.time.ZoneId
import java.util.Date

/** One snapshot for every widget. API balances and reset credits stay in the app. */
class RoomWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) =
        refresh(context)

    override fun onAppWidgetOptionsChanged(
        context: Context, manager: AppWidgetManager, id: Int, options: Bundle
    ) = refresh(context)

    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            WidgetRefresh.QUOTAS -> WidgetRefresh.request(context, WidgetRefresh.QUOTAS)
            RESET, Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED -> refresh(context)
            Intent.ACTION_MY_PACKAGE_REPLACED -> {
                SyncJob.schedule(context)
                refresh(context)
            }
            else -> super.onReceive(context, intent)
        }
    }

    override fun onDisabled(context: Context) {
        context.getSystemService(AlarmManager::class.java)?.cancel(resetIntent(context))
    }

    private class Entry(
        val id: String, val name: String, val checkedAt: Long, val stale: Boolean,
        val dial: (RemoteViews) -> Unit, val time: String, val date: PlanEvent?,
        val value: String, val color: Int, val summary: String, val detail: String,
        val nickname: String? = null, val resetAt: Long? = null, val reset: String? = null,
        val credits: Double? = null
    )

    private enum class Style { STRIP, COMPACT, GRID, MICRO, LABELED, CARDS, DETAILS }

    companion object {
        private const val RESET = "io.github.faisalmahdy.roomleft.WIDGET_RESET"
        internal const val ACCOUNT = "io.github.faisalmahdy.roomleft.ACCOUNT"
        private const val NARROW = 180f
        private const val WIDE = 264f
        private const val STRIP = 56
        private const val COMPACT = 100
        private const val LABELED = 144

        private fun resetIntent(context: Context) = PendingIntent.getBroadcast(
            context, 0, Intent(context, RoomWidget::class.java).setAction(RESET),
            PendingIntent.FLAG_IMMUTABLE
        )

        fun refresh(context: Context) {
            OverviewWidget.refresh(context)
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, RoomWidget::class.java))
            if (ids.isEmpty()) return
            val now = System.currentTimeMillis()
            val palette = WidgetPalette(context, Store.widgetAppearance(context))
            val entries = snapshot(context, Store.load(context), now, Store.claudeWeekly(context), palette)
            val sizes = layouts(context, entries, palette)
            if (Build.VERSION.SDK_INT >= 31) {
                val views = RemoteViews(sizes)
                manager.updateAppWidget(ids, views)
            } else {
                for (id in ids) {
                    val options = manager.getAppWidgetOptions(id)
                    val height = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, COMPACT)
                    val width = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, WIDE.toInt())
                    manager.updateAppWidget(id, forSize(sizes, width, height))
                }
            }

            // Redraw from disk at the next change. This never wakes the phone or starts a sync.
            val next = buildList {
                for (entry in entries) {
                    entry.resetAt?.let { add(it) }
                    if (!entry.stale) add(entry.checkedAt + FRESH + 1)
                }
                if (entries.any { it.date != null }) {
                    add(Subscriptions.today(now).plusDays(1).atStartOfDay(ZoneId.systemDefault())
                        .toInstant().toEpochMilli())
                }
            }.minOrNull()
            val alarms = context.getSystemService(AlarmManager::class.java) ?: return
            val pending = resetIntent(context)
            if (next == null) alarms.cancel(pending) else alarms.set(AlarmManager.RTC, next, pending)
        }

        internal fun forSize(sizes: Map<SizeF, RemoteViews>, width: Int, height: Int): RemoteViews =
            sizes.filterKeys { it.width <= width && it.height <= height }
                .maxByOrNull { it.key.width * it.key.height }?.value ?: sizes.values.first()

        private fun snapshot(
            context: Context, readings: List<Reading>, now: Long, weekly: Boolean, palette: WidgetPalette
        ) = buildList {
            fun stampAt(at: Long) = if (at > 0) stamp(context, at, now) else ""
            val dash = context.getString(R.string.widget_dash)
            for (reading in readings) {
                val date = Subscriptions.next(context, reading.id, now)
                if (reading.checkedAt <= 0 && reading.accountNumber == null && date == null) continue
                val quota = reading.featured(now, weekly)
                val stale = !reading.fresh(now)
                val reset = quota?.resetAt?.let { context.getString(R.string.widget_reset, stamp(context, it, now)) }
                val value = quota?.percentText() ?: dash
                val color = when {
                    quota == null || stale -> R.color.widget_muted
                    quota.left <= 10 -> R.color.widget_critical
                    quota.left <= 30 -> R.color.widget_low
                    else -> R.color.widget_text
                }
                val detail = quota?.label ?: context.getString(when {
                    reading.usesWeekly(weekly) -> R.string.widget_no_week
                    reading.limits.isEmpty() -> R.string.widget_missing
                    else -> R.string.widget_expired
                })
                val summary = if (quota == null) detail else context.getString(R.string.widget_summary, detail, value)
                add(Entry(reading.id, reading.name, reading.checkedAt, stale,
                    palette.dial(reading, quota?.left, stale), stampAt(reading.checkedAt), date,
                    value, color, summary, detail, reading.nickname, quota?.resetAt, reset))
            }
            Store.higgsfield(context)?.let { balance ->
                val stale = !balance.fresh(now)
                val amount = balance.credits?.let(::creditAmount)
                val color = when {
                    stale -> R.color.widget_muted
                    balance.credits == 0.0 -> R.color.widget_critical
                    else -> R.color.widget_text
                }
                val dial = palette.image(R.id.widget_logo) { context.widgetDial(HIGGSFIELD, null, stale, null, it) }
                add(Entry(HIGGSFIELD, context.getString(R.string.widget_higgsfield), balance.checkedAt, stale,
                    dial, stampAt(balance.checkedAt), Subscriptions.next(context, HIGGSFIELD, now),
                    amount?.let { context.getString(R.string.widget_credits, it) } ?: dash, color,
                    amount?.let { context.getString(R.string.widget_credits_left, it) }
                        ?: context.getString(R.string.widget_credits_missing),
                    context.getString(R.string.widget_credits_label), credits = balance.credits))
            }
        }

        internal fun stylePreview(context: Context): (WidgetAppearance) -> RemoteViews {
            val readings = Store.load(context)
            val weekly = Store.claudeWeekly(context)
            val now = System.currentTimeMillis()
            return { style ->
                val palette = WidgetPalette(context, style)
                val entries = snapshot(context, readings, now, weekly, palette)
                val size = if (entries.size > 4) Style.GRID else Style.COMPACT
                layout(context, entries, size, false, palette, preview = true)
            }
        }

        internal fun layouts(
            context: Context, readings: List<Reading>, now: Long,
            weekly: Boolean = Store.claudeWeekly(context)
        ): Map<SizeF, RemoteViews> {
            val palette = WidgetPalette(context, Store.widgetAppearance(context))
            val entries = snapshot(context, readings, now, weekly, palette)
            return layouts(context, entries, palette)
        }

        private fun layouts(context: Context, entries: List<Entry>, palette: WidgetPalette): Map<SizeF, RemoteViews> {
            // All sizes share provider order and bitmaps.
            return buildMap {
                fun add(width: Float, height: Int, style: Style) {
                    put(SizeF(width, height.toFloat()), layout(context, entries, style, width == NARROW, palette))
                }
                // Beyond four readings, a square uses two rows. Never drop an account.
                add(NARROW, STRIP, if (entries.size > 5) Style.MICRO else Style.STRIP)
                if (entries.size > 5) add(WIDE, STRIP, Style.STRIP)
                add(NARROW, COMPACT, if (entries.size > 4) Style.GRID else Style.COMPACT)
                if (entries.isEmpty()) return@buildMap
                val dated = entries.any { it.date != null }
                if (entries.size >= 3) {
                    add(NARROW, LABELED, Style.GRID)
                    // Give long account names two rows once there is room for their dials.
                    add(WIDE, LABELED, if (entries.size > 6 && !dated) Style.CARDS else Style.LABELED)
                }
                if (entries.size > 4) {
                    add(NARROW, 190, Style.CARDS)
                    add(WIDE, 190, Style.CARDS)
                }
                val rowHeight = if (dated) 56 else 48
                val rowsAt = maxOf(COMPACT, 46 + rowHeight * entries.size)
                if (rowsAt > COMPACT) add(WIDE, COMPACT, Style.COMPACT)
                add(WIDE, rowsAt, Style.DETAILS)
            }
        }

        private fun layout(
            context: Context, entries: List<Entry>, style: Style, narrow: Boolean, palette: WidgetPalette,
            preview: Boolean = false
        ) = RemoteViews(context.packageName, R.layout.widget).apply {
            val strip = style == Style.STRIP
            val grid = style == Style.GRID || style == Style.MICRO || style == Style.CARDS
            val rows = style == Style.DETAILS
            val header = !strip && !grid
            val connected = Store.host(context).isNotBlank()
            val busy = connected && !preview && WidgetRefresh.quotasBusy
            val action = if (header) R.id.widget_refresh else R.id.widget_side_refresh
            setViewVisibility(R.id.widget_refresh, if (connected && header) View.VISIBLE else View.GONE)
            setViewVisibility(R.id.widget_side_refresh, if (connected && !header) View.VISIBLE else View.GONE)
            if (connected) {
                palette.refreshIcon(this, action, busy)
                setContentDescription(action, context.getString(
                    if (busy) R.string.widget_refreshing else R.string.widget_refresh))
            }
            if (!preview) {
                val open = Intent.makeMainActivity(ComponentName(context, MainActivity::class.java))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED)
                val launch = PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE)
                setOnClickPendingIntent(R.id.widget_root, launch)
                val refresh = if (connected) WidgetRefresh.pending(context, WidgetRefresh.QUOTAS) else null
                if (refresh != null) setOnClickPendingIntent(action, refresh)
                if (entries.isEmpty()) setOnClickPendingIntent(R.id.widget_empty, refresh ?: launch)
            }
            palette.surface(this)
            palette.text(this, R.id.widget_title, R.color.widget_text)
            palette.text(this, R.id.widget_subtitle, R.color.widget_muted)
            palette.text(this, R.id.widget_empty, R.color.widget_mint)
            val dense = entries.size > 4
            val pad = context.dp(if (dense && grid) 1 else if (strip) 4 else 7)
            val inset = when {
                connected && style == Style.MICRO -> 8 // keep the first dial inside the corner
                dense -> 4
                else -> 10
            }
            val side = context.dp(inset)
            setViewPadding(R.id.widget_root, side, if (header) 0 else pad, side, pad)
            setViewVisibility(R.id.widget_header, if (header) View.VISIBLE else View.GONE)
            setViewVisibility(R.id.widget_title, if (connected && narrow) View.GONE else View.VISIBLE)
            setViewVisibility(R.id.widget_empty, if (entries.isEmpty()) View.VISIBLE else View.GONE)
            val feedback = when {
                busy -> context.getString(R.string.phone_widget_checking)
                connected && !preview && Store.error(context) != null -> context.getString(R.string.widget_refresh_failed)
                else -> null
            }
            if (entries.isEmpty()) {
                val prompt = if (connected) R.string.widget_start else R.string.widget_connect
                setTextViewText(R.id.widget_empty, feedback ?: context.getString(prompt))
                setTextViewText(R.id.widget_subtitle, "")
            } else {
                val time = entries.filter { it.time.isNotEmpty() }.minByOrNull { it.checkedAt }?.time
                val status = if (entries.any { it.stale }) R.string.widget_saved else R.string.widget_updated
                setTextViewText(R.id.widget_subtitle, feedback ?: when {
                    time == null -> context.getString(R.string.widget_setup)
                    narrow -> time
                    else -> context.getString(status, time)
                })
            }
            for (container in listOf(R.id.widget_rows, R.id.widget_columns)) {
                removeAllViews(container)
                setViewVisibility(container, View.GONE)
            }
            val parent = if (rows || grid) R.id.widget_rows else R.id.widget_columns
            if (entries.isNotEmpty()) setViewVisibility(parent, View.VISIBLE)
            val dated = entries.any { it.date != null }
            val beside = connected && !header
            val buttonWidth = if (beside) context.resources.getDimension(R.dimen.widget_refresh_width) /
                context.resources.displayMetrics.density else 0f
            val available = (if (narrow) NARROW else WIDE) - inset * 2 - buttonWidth
            fun column(item: Entry, count: Int): RemoteViews {
                val width = available / count
                return entry(context, item, style, palette, preview, dated,
                    compact = style == Style.MICRO || (!rows && width < 36)).apply {
                    if (width < 26 || (item.credits != null && width in 36f..38f)) {
                        setViewPadding(R.id.widget_entry, context.dp(1), 0, context.dp(1), 0)
                    }
                }
            }
            if (grid) {
                // Three short rows keep the icon and a full 100% legible beside
                // the refresh target even at 180 × 56 dp with nine subscriptions.
                val micro = beside && style == Style.MICRO
                val columns = if (micro || (beside && narrow && style == Style.CARDS && !dated)) 3
                    else (entries.size + 1) / 2
                for (pair in entries.chunked(columns)) {
                    val group = RemoteViews(context.packageName, R.layout.widget_pair)
                    if (micro) {
                        val margin = context.dp((available * (columns - pair.size) / columns / 2).toInt())
                        group.setViewPadding(R.id.widget_pair, margin, 0, margin, 0)
                    }
                    for (item in pair) group.addView(R.id.widget_pair, column(item, pair.size))
                    addView(parent, group)
                }
            } else {
                for (item in entries) addView(parent, column(item, entries.size))
            }
        }

        private fun stamp(context: Context, time: Long, now: Long): String {
            val zone = ZoneId.systemDefault()
            fun day(at: Long) = Instant.ofEpochMilli(at).atZone(zone).toLocalDate()
            return if (day(time) == day(now)) DateFormat.getTimeFormat(context).format(Date(time))
            else DateUtils.formatDateTime(context, time, DateUtils.FORMAT_NO_YEAR or
                DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
        }

        // Very small cells show whole credits, rounded down. Tapping opens the exact amount.
        private fun compactCredits(value: Double) = when {
            value > 0 && value < 1 -> "<1cr"
            value < 1_000 -> "${value.toInt()}cr"
            value < 100_000 -> "${(value / 1_000).toInt()}kcr"
            else -> "99k+"
        }

        private fun entry(
            context: Context, item: Entry, style: Style, palette: WidgetPalette,
            preview: Boolean, dated: Boolean, compact: Boolean
        ): RemoteViews {
            val rows = style == Style.DETAILS
            val named = style == Style.LABELED || style == Style.CARDS
            val captured = if (item.time.isEmpty()) context.getString(R.string.widget_setup)
                else context.getString(R.string.widget_saved, item.time)
            val layout = when (style) {
                Style.DETAILS -> R.layout.widget_row
                Style.MICRO -> R.layout.widget_micro
                else -> R.layout.widget_column
            }
            return RemoteViews(context.packageName, layout).apply {
                if (!preview) {
                    // PendingIntent ignores extras when matching. Unique actions keep
                    // taps on two subscriptions from opening the same card.
                    val intent = Intent(context, MainActivity::class.java)
                        .setAction("$ACCOUNT.${item.id}").putExtra(ACCOUNT, item.id)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or
                            Intent.FLAG_ACTIVITY_CLEAR_TOP)
                    setOnClickPendingIntent(R.id.widget_entry,
                        PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE))
                }
                item.dial(this)
                val value = if (compact && item.credits != null) compactCredits(item.credits) else item.value
                setTextViewText(R.id.widget_value, value)
                palette.text(this, R.id.widget_value, item.color)
                setContentDescription(R.id.widget_entry,
                    listOfNotNull(item.name, item.summary, captured, item.reset, item.date?.label).joinToString(". "))
                if (style == Style.MICRO) return@apply
                palette.text(this, R.id.widget_provider, if (rows) R.color.widget_text else R.color.widget_muted)
                setTextViewText(R.id.widget_provider, if (rows) item.name else item.nickname ?: item.name)
                if (rows || (named && dated)) {
                    // Reserve equal space under each name to align the logos in a row.
                    palette.text(this, R.id.widget_date, R.color.widget_mint)
                    setTextViewText(R.id.widget_date, if (rows) item.date?.title else item.date?.shortLabel)
                    setViewVisibility(R.id.widget_date, when {
                        item.date != null -> View.VISIBLE
                        rows -> View.GONE
                        else -> View.INVISIBLE
                    })
                }
                if (rows) {
                    palette.text(this, R.id.widget_saved, R.color.widget_muted)
                    palette.text(this, R.id.widget_reset, R.color.widget_muted)
                    setTextViewText(R.id.widget_saved, if (item.stale) captured else item.detail)
                    setTextViewText(R.id.widget_reset, item.reset.orEmpty())
                    setViewVisibility(R.id.widget_reset, if (item.reset == null) View.GONE else View.VISIBLE)
                } else {
                    setViewVisibility(R.id.widget_provider, if (named) View.VISIBLE else View.GONE)
                }
            }
        }
    }
}
