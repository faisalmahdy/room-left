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

/** One snapshot for every widget. Balances and reset credits stay in the app. */
class RoomWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) =
        refresh(context)

    override fun onAppWidgetOptionsChanged(
        context: Context, manager: AppWidgetManager, id: Int, options: Bundle
    ) = refresh(context)

    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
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

    private data class Entry(
        val reading: Reading, val quota: Quota?, val stale: Boolean, val dial: (RemoteViews) -> Unit,
        val time: String, val reset: String?, val weekly: Boolean
    )

    private enum class Style { STRIP, COMPACT, GRID, MICRO, LABELED, DETAILS }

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
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, RoomWidget::class.java))
            if (ids.isEmpty()) return
            val now = System.currentTimeMillis()
            val readings = Store.load(context)
            val weekly = Store.claudeWeekly(context)
            val sizes = layouts(context, readings, now, weekly)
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

            // Expire the visible limit or mark a retained reading as stale without waking the phone.
            val next = readings.flatMap { reading ->
                listOfNotNull(reading.featured(now, weekly)?.resetAt,
                    (reading.checkedAt + FRESH + 1).takeIf { it > now })
            }.minOrNull()
            val alarms = context.getSystemService(AlarmManager::class.java) ?: return
            val pending = resetIntent(context)
            if (next == null) alarms.cancel(pending) else alarms.set(AlarmManager.RTC, next, pending)
        }

        internal fun forSize(sizes: Map<SizeF, RemoteViews>, width: Int, height: Int): RemoteViews =
            sizes.filterKeys { it.width <= width && it.height <= height }
                .maxByOrNull { it.key.width * it.key.height }?.value ?: sizes.values.first()

        private fun snapshot(context: Context, readings: List<Reading>, now: Long, weekly: Boolean, palette: WidgetPalette) =
            readings.filter { it.checkedAt > 0 || it.accountNumber != null }.map { reading ->
                val quota = reading.featured(now, weekly)
                val stale = !reading.fresh(now)
                val reset = quota?.resetAt?.let { context.getString(R.string.widget_reset, stamp(context, it, now)) }
                val time = if (reading.checkedAt > 0) stamp(context, reading.checkedAt, now) else ""
                Entry(reading, quota, stale,
                    palette.dial(reading, quota?.left, stale),
                    time, reset, reading.usesWeekly(weekly))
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
            // Only the coordinates change with size. Keep the same provider order and bitmaps.
            return buildMap {
                fun add(width: Float, height: Int, style: Style) {
                    put(SizeF(width, height.toFloat()), layout(context, entries, style, width == NARROW, palette))
                }
                // Beyond four readings, a square uses two rows. A wide strip can
                // still fit all eight. Never drop the last provider for a new account.
                add(NARROW, STRIP, if (entries.size > 5) Style.MICRO else Style.STRIP)
                if (entries.size > 5) add(WIDE, STRIP, Style.STRIP)
                add(NARROW, COMPACT, if (entries.size > 4) Style.GRID else Style.COMPACT)
                if (entries.isEmpty()) return@buildMap
                if (entries.size >= 3) {
                    add(NARROW, LABELED, Style.GRID)
                    add(WIDE, LABELED, Style.LABELED)
                }
                val rowsAt = maxOf(COMPACT, 46 + 48 * entries.size)
                if (rowsAt > COMPACT) add(WIDE, COMPACT, Style.COMPACT)
                add(WIDE, rowsAt, Style.DETAILS)
            }
        }

        private fun layout(
            context: Context, entries: List<Entry>, style: Style, narrow: Boolean, palette: WidgetPalette,
            preview: Boolean = false
        ) = RemoteViews(context.packageName, R.layout.widget).apply {
            val strip = style == Style.STRIP
            val grid = style == Style.GRID || style == Style.MICRO
            val rows = style == Style.DETAILS
            if (!preview) {
                val open = Intent.makeMainActivity(ComponentName(context, MainActivity::class.java))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED)
                setOnClickPendingIntent(R.id.widget_root,
                    PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE))
            }
            palette.surface(this)
            palette.text(this, R.id.widget_title, R.color.widget_text)
            palette.text(this, R.id.widget_subtitle, R.color.widget_muted)
            palette.text(this, R.id.widget_empty, R.color.widget_mint)
            val dense = entries.size > 4
            val pad = context.dp(if (dense && grid) 1 else if (strip) 4 else 7)
            val side = context.dp(if (dense) 4 else 10)
            setViewPadding(R.id.widget_root, side, pad, side, pad)
            setViewVisibility(R.id.widget_header, if (strip || grid) View.GONE else View.VISIBLE)
            setViewVisibility(R.id.widget_empty, if (entries.isEmpty()) View.VISIBLE else View.GONE)
            if (entries.isEmpty()) {
                val prompt = if (Store.host(context).isEmpty()) R.string.widget_connect else R.string.widget_start
                setTextViewText(R.id.widget_empty, context.getString(prompt))
                setTextViewText(R.id.widget_subtitle, "")
            } else {
                val time = entries.filter { it.time.isNotEmpty() }.minByOrNull { it.reading.checkedAt }?.time
                val status = if (entries.any { it.stale }) R.string.widget_saved else R.string.widget_updated
                setTextViewText(R.id.widget_subtitle, when {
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
            if (grid) {
                for (pair in entries.chunked((entries.size + 1) / 2)) {
                    val group = RemoteViews(context.packageName, R.layout.widget_pair)
                    for (item in pair) group.addView(R.id.widget_pair, entry(context, item, style, palette, preview))
                    addView(parent, group)
                }
            } else {
                for (item in entries) addView(parent, entry(context, item, style, palette, preview))
            }
        }

        private fun stamp(context: Context, time: Long, now: Long): String {
            val zone = ZoneId.systemDefault()
            fun day(at: Long) = Instant.ofEpochMilli(at).atZone(zone).toLocalDate()
            return if (day(time) == day(now)) DateFormat.getTimeFormat(context).format(Date(time))
            else DateUtils.formatDateTime(context, time, DateUtils.FORMAT_NO_YEAR or
                DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
        }

        private fun entry(
            context: Context, item: Entry, style: Style, palette: WidgetPalette, preview: Boolean
        ): RemoteViews {
            val (reading, quota, stale, dial, time, reset) = item
            val rows = style == Style.DETAILS
            val value = quota?.percentText() ?: context.getString(R.string.widget_dash)
            val color = when {
                quota == null || stale -> R.color.widget_muted
                quota.left <= 10 -> R.color.widget_critical
                quota.left <= 30 -> R.color.widget_low
                else -> R.color.widget_text
            }
            val captured = if (time.isEmpty()) context.getString(R.string.widget_setup)
                else context.getString(R.string.widget_saved, time)
            val missing = context.getString(when {
                item.weekly -> R.string.widget_no_week
                reading.limits.isEmpty() -> R.string.widget_missing
                else -> R.string.widget_expired
            })
            val summary = quota?.let { context.getString(R.string.widget_summary, it.label, value) } ?: missing
            val layout = when (style) {
                Style.DETAILS -> R.layout.widget_row
                Style.MICRO -> R.layout.widget_micro
                else -> R.layout.widget_column
            }
            return RemoteViews(context.packageName, layout).apply {
                if (!preview && reading.accountNumber != null) {
                    // PendingIntent ignores extras when matching. Unique actions keep
                    // taps on two subscriptions from opening the same card.
                    val intent = Intent(context, MainActivity::class.java)
                        .setAction("$ACCOUNT.${reading.id}").putExtra(ACCOUNT, reading.id)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or
                            Intent.FLAG_ACTIVITY_CLEAR_TOP)
                    setOnClickPendingIntent(R.id.widget_entry,
                        PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE))
                }
                dial(this)
                setTextViewText(R.id.widget_value, value)
                palette.text(this, R.id.widget_value, color)
                setContentDescription(R.id.widget_entry,
                    listOfNotNull(reading.name, summary, captured, reset).joinToString(". "))
                if (style == Style.MICRO) return@apply
                palette.text(this, R.id.widget_provider, if (rows) R.color.widget_text else R.color.widget_muted)
                setTextViewText(R.id.widget_provider, if (rows) reading.name else reading.nickname ?: reading.name)
                if (rows) {
                    palette.text(this, R.id.widget_saved, R.color.widget_muted)
                    palette.text(this, R.id.widget_reset, R.color.widget_muted)
                    setTextViewText(R.id.widget_saved, if (stale) captured else quota?.label ?: missing)
                    setTextViewText(R.id.widget_reset, reset.orEmpty())
                    setViewVisibility(R.id.widget_reset, if (reset == null) View.GONE else View.VISIBLE)
                } else {
                    setViewVisibility(R.id.widget_provider, if (style == Style.LABELED) View.VISIBLE else View.GONE)
                }
            }
        }
    }
}
