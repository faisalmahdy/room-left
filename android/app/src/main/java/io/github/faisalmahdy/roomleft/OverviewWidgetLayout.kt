package io.github.faisalmahdy.roomleft

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.text.SpannableString
import android.text.Spanned
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import java.text.NumberFormat
import java.time.format.TextStyle
import java.util.Locale

/** All launcher sizes share one snapshot. Only the explicit Refresh action requests a check.
 * The widget says what the app's home screen says: the same sentence, the same rows. */
internal class OverviewWidgetLayout(
    private val context: Context, private val data: Overview, private val glance: Glance,
    private val now: Long = System.currentTimeMillis()
) {
    private val palette = WidgetPalette(context, Store.widgetAppearance(context))
    private val open = launch(Intent(context, MainActivity::class.java))
    private val devices = launch(Intent(context, DevicesActivity::class.java))
    private val refresh = WidgetRefresh.pending(context, WidgetRefresh.OVERVIEW)
    private val checking = WidgetRefresh.quotasBusy || PhoneWidget.devicesBusy
    private val issue = Store.error(context)
    private val accounts = mutableMapOf<String, PendingIntent>()
    private val bars = mutableMapOf<OverviewAI, (RemoteViews) -> Unit>()
    private val icons = mutableMapOf<String, Bitmap>()
    private val numbers = NumberFormat.getNumberInstance().apply {
        isGroupingUsed = false
        maximumFractionDigits = 1
    }
    private val dash = context.getString(R.string.widget_dash)
    private val busyToday = glance.today.isNotEmpty()
    private val busyWeek = glance.week.any { it.marks.isNotEmpty() }

    /** What a height has room for. */
    private data class Fit(val rows: Int, val today: Boolean = false, val week: Boolean = false)

    private fun launch(intent: Intent) = PendingIntent.getActivity(context, 0,
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or
            Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE)

    private fun account(id: String?) = if (id == null) open else accounts.getOrPut(id) {
        launch(Intent(context, MainActivity::class.java)
            .setAction("${RoomWidget.ACCOUNT}.$id").putExtra(RoomWidget.ACCOUNT, id))
    }

    fun layouts(): Map<SizeF, RemoteViews> = buildMap {
        // Weighted data rows share all remaining height, including between
        // launcher size breakpoints. Rows come first, then today, then the week.
        val fixed = HEAD + (if (data.ai.isNotEmpty()) SECTION else 0) + (if (data.devices.isNotEmpty()) SECTION else 0)
        fun need(fit: Fit) = fixed + ROW * fit.rows + (if (fit.today) TODAY else 0) + (if (fit.week) WEEK else 0)
        val total = data.ai.size + data.devices.size
        val initial = ((180 - fixed) / ROW).coerceAtLeast(2).coerceAtMost(total)
        val last = maxOf(initial, minOf(12, total))
        val steps = buildList {
            add(Fit(initial))
            // A system-themed RemoteViews sends both day and night bars over
            // Binder. Use fewer intermediate sizes for short lists.
            for (count in initial + 1..last) {
                if (count != last && (count > 9 || (data.ai.size < 5 && count % 2 != 0))) continue
                add(Fit(count))
            }
            if (busyToday) add(Fit(last, today = true))
            if (busyWeek) add(Fit(last, busyToday, week = true))
        }
        // Few rows leave room for more, even at the smallest size.
        val start = steps.indexOfLast { need(it) <= 180 }.coerceAtLeast(0)
        put(SizeF(240f, 180f), render(steps[start]))
        for (step in steps.drop(start + 1)) put(SizeF(240f, need(step).toFloat()), render(step))
    }

    private fun render(fit: Fit) = RemoteViews(context.packageName, R.layout.overview_widget).apply {
        palette.surface(this)
        setOnClickPendingIntent(R.id.widget_root, open)
        setOnClickPendingIntent(R.id.overview_refresh, refresh)
        palette.refreshIcon(this, R.id.overview_refresh, checking)
        setContentDescription(R.id.overview_refresh, context.getString(
            if (checking) R.string.phone_widget_checking else R.string.overview_widget_refresh))

        // The sentence leads to what it names.
        val verdict = glance.verdict
        val subject = if (verdict.device) devices else account(verdict.id)
        setTextViewText(R.id.overview_verdict, verdict.title)
        // One color for the whole sentence, so it survives a switch between day and night.
        palette.text(this, R.id.overview_verdict, when {
            verdict.key.isEmpty() -> R.color.widget_text
            verdict.tone == Tone.BAD -> R.color.widget_critical
            verdict.tone == Tone.WARN -> R.color.widget_low
            else -> R.color.widget_mint
        })
        setOnClickPendingIntent(R.id.overview_verdict, subject)
        setTextViewText(R.id.overview_detail, verdict.detail)
        palette.text(this, R.id.overview_detail, R.color.widget_muted)
        setOnClickPendingIntent(R.id.overview_note, subject)
        setTextViewText(R.id.overview_stamp, when {
            checking -> context.getString(R.string.phone_widget_checking)
            issue != null -> context.getString(R.string.overview_widget_retry)
            else -> data.stamp
        })
        palette.text(this, R.id.overview_stamp, R.color.widget_muted)

        removeAllViews(R.id.overview_rows)
        show(R.id.overview_empty, fit.rows == 0)
        palette.text(this, R.id.overview_empty, R.color.widget_muted)
        // Reserve a row in each populated section. Loan spare slots to the other section.
        val reserved = minOf(data.devices.size, maxOf(1, (fit.rows + 1) / 3))
        val aiCount = minOf(fit.rows - reserved, data.ai.size)
        val deviceCount = fit.rows - aiCount
        if (aiCount > 0) {
            addView(R.id.overview_rows, columns(true, data.ai.size - aiCount))
            for (item in data.ai.take(aiCount)) addView(R.id.overview_rows, aiRow(item))
        }
        if (deviceCount > 0) {
            val shown = data.devices.take(deviceCount)
            // A column none of these rows fills would only push the names aside.
            val cpu = shown.any { it.cpu != null }
            addView(R.id.overview_rows, columns(false, data.devices.size - deviceCount, cpu))
            for (item in shown) addView(R.id.overview_rows, deviceRow(item, cpu))
        }
        today(fit.today)
        week(fit.week)
    }

    private fun RemoteViews.show(id: Int, visible: Boolean) =
        setViewVisibility(id, if (visible) View.VISIBLE else View.GONE)

    private fun columns(ai: Boolean, more: Int, cpu: Boolean = false) =
        RemoteViews(context.packageName, R.layout.overview_columns).apply {
            setOnClickPendingIntent(R.id.overview_columns, if (ai) open else devices)
            var title = context.getString(if (ai) R.string.overview_widget_ai else R.string.overview_widget_devices)
            if (more > 0) title = context.getString(R.string.overview_widget_more, title, more)
            // With a CPU column the unit moves to the title, and the two headings get short.
            val wide = !ai && cpu
            if (!ai) title = context.getString(
                if (wide) R.string.overview_widget_units_free else R.string.overview_widget_units, title)
            setTextViewText(R.id.overview_section, title)
            setTextViewText(R.id.overview_first_title, context.getString(when {
                ai -> R.string.overview_widget_remaining
                wide -> R.string.overview_widget_ram
                else -> R.string.phone_widget_memory
            }))
            setTextViewText(R.id.overview_second_title, context.getString(when {
                ai -> R.string.overview_widget_reset
                wide -> R.string.overview_widget_disk_short
                else -> R.string.overview_widget_disk
            }))
            show(R.id.overview_extra_title, wide)
            palette.text(this, R.id.overview_section, if (more > 0) R.color.widget_mint else R.color.widget_text)
            palette.text(this, R.id.overview_extra_title, R.color.widget_muted)
            palette.text(this, R.id.overview_first_title, R.color.widget_muted)
            palette.text(this, R.id.overview_second_title, R.color.widget_muted)
        }

    private fun color(stale: Boolean, low: Boolean = false) = when {
        stale -> R.color.widget_muted
        low -> R.color.widget_low
        else -> R.color.widget_text
    }

    private fun aiRow(item: OverviewAI) = RemoteViews(context.packageName, R.layout.overview_row).apply {
        val first = item.id == glance.first
        // While an account is out, its row says so and when it returns.
        val value = if (item.out) context.getString(R.string.overview_widget_out) else item.value
        val reset = if (item.out) item.back ?: item.reset else item.reset
        setOnClickPendingIntent(R.id.overview_row, account(item.id))
        setImageViewResource(R.id.overview_symbol, logoResource(item.id))
        setTextViewText(R.id.overview_name, item.name)
        setTextViewText(R.id.overview_first, value)
        setTextViewText(R.id.overview_second, reset)
        val summary = when {
            item.out -> context.getString(R.string.overview_widget_is_out, item.name)
            item.value == dash -> item.name
            else -> context.getString(R.string.widget_summary, item.name, item.value)
        }
        val time = when {
            reset == dash -> null
            item.out && item.back != null -> context.getString(R.string.overview_widget_back, reset)
            item.stale || item.out || item.id == HIGGSFIELD -> reset
            else -> context.getString(R.string.widget_reset, reset)
        }
        setContentDescription(R.id.overview_row, listOfNotNull(summary, time,
            if (first) context.getString(R.string.overview_widget_first) else null).joinToString(". "))
        if (first) setInt(R.id.overview_row, "setBackgroundResource", R.drawable.overview_first)
        palette.text(this, R.id.overview_name, color(item.stale))
        palette.text(this, R.id.overview_first,
            if ((item.low || item.out) && !item.stale) R.color.widget_critical else color(item.stale))
        palette.text(this, R.id.overview_second, if (item.soon) R.color.widget_mint else R.color.widget_muted)
        // An account that is out shows the wait instead: how much of the window has passed.
        val share = if (item.out) item.elapsed else item.percent
        if (share != null) {
            show(R.id.overview_bar, true)
            bars.getOrPut(item) {
                palette.image(R.id.overview_bar) { colors ->
                    val image = Bitmap.createBitmap(120, 4, Bitmap.Config.ARGB_8888)
                    val canvas = Canvas(image)
                    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = colors.track }
                    canvas.drawRoundRect(0f, 0f, 120f, 4f, 2f, 2f, paint)
                    paint.color = when {
                        item.stale -> colors.dim
                        item.out -> colors.action
                        item.low -> colors.coral
                        else -> colors.healthy
                    }
                    canvas.drawRoundRect(0f, 0f, 1.2f * share.coerceIn(0, 100), 4f, 2f, 2f, paint)
                    image
                }
            }(this)
        }
    }

    private fun deviceRow(item: OverviewDevice, cpu: Boolean) = RemoteViews(context.packageName, R.layout.overview_row).apply {
        val stale = item.state != null
        setOnClickPendingIntent(R.id.overview_row, devices)
        // One white drawing per shape, tinted in place. Every size shares it, and a
        // launcher that follows the system needs no second copy for the night.
        setImageViewBitmap(R.id.overview_symbol, icons.getOrPut(item.icon) {
            DeviceSymbols.bitmap(item.icon, Color.WHITE, 36)
        })
        palette.tint(this, R.id.overview_symbol) { if (stale) it.dim else DeviceSymbols.tint(item.color, it) }
        setTextViewText(R.id.overview_name, item.name)
        palette.text(this, R.id.overview_name, color(stale))
        if (stale) {
            show(R.id.overview_state, true)
            setTextViewText(R.id.overview_state, item.state)
            palette.text(this, R.id.overview_state, R.color.widget_muted)
        }
        val load = item.cpu?.let { context.getString(R.string.overview_widget_percent, it) }
        if (cpu) {
            show(R.id.overview_extra, true)
            setTextViewText(R.id.overview_extra, load ?: dash)
            palette.text(this, R.id.overview_extra, when {
                item.cpu == null -> R.color.widget_muted
                item.cpu >= 90 -> R.color.widget_low
                else -> R.color.widget_text
            })
        }
        val ram = capacity(item.ram)
        val disk = capacity(item.disk)
        setTextViewText(R.id.overview_first, ram)
        setTextViewText(R.id.overview_second, disk)
        setContentDescription(R.id.overview_row, listOfNotNull(item.name, item.state,
            load?.let { context.getString(R.string.overview_widget_busy, it) },
            item.ram?.let { context.getString(R.string.overview_widget_capacity,
                context.getString(R.string.phone_widget_memory), ram) },
            item.disk?.let { context.getString(R.string.overview_widget_capacity,
                context.getString(R.string.overview_widget_disk), disk) }).joinToString(". "))
        palette.text(this, R.id.overview_first, color(stale, item.lowRam))
        palette.text(this, R.id.overview_second, color(stale, item.lowDisk))
    }

    private fun capacity(space: Capacity?): CharSequence {
        if (space == null) return dash
        fun amount(bytes: Long): String {
            val value = bytes.toDouble() / (1L shl 30)
            return if (bytes > 0 && value < .1) "<0.1" else numbers.format(value)
        }
        val free = amount(space.available)
        return SpannableString("$free / ${amount(space.total)}").apply {
            setSpan(StyleSpan(Typeface.BOLD), 0, free.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            setSpan(RelativeSizeSpan(.82f), free.length, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }

    /** The next 24 hours as a line. Twelve places keep their share of any width,
     * which a picture of the line could not do without stretching. */
    private fun RemoteViews.today(visible: Boolean) {
        show(R.id.overview_today, visible)
        if (!visible) return
        setOnClickPendingIntent(R.id.overview_today, open)
        palette.text(this, R.id.overview_today_title, R.color.widget_text)
        // As many as fit, soonest first. The line ends in an ellipsis, never in small print.
        setTextViewText(R.id.overview_today_next,
            glance.today.joinToString("  ·  ") { "${context.clock(it.at, true)} ${it.text}" })
        palette.text(this, R.id.overview_today_next, R.color.widget_muted)
        for (tick in TICKS) palette.text(this, tick, R.color.widget_muted)
        palette.tint(this, R.id.overview_now) { it.mint }
        palette.fill(this, R.id.overview_track) { it.track }
        val places = arrayOfNulls<Moment>(PLACES)
        for (moment in glance.today) {
            val wanted = (DayLine.place(moment.at - now) * PLACES).toInt().coerceIn(0, PLACES - 1)
            // Two things in the same hour sit side by side, in the order they happen.
            val free = (wanted until PLACES).firstOrNull { places[it] == null }
                ?: (wanted downTo 0).firstOrNull { places[it] == null } ?: break
            places[free] = moment
        }
        removeAllViews(R.id.overview_pins)
        for (moment in places) addView(R.id.overview_pins, pin(moment))
    }

    private fun pin(moment: Moment?) = RemoteViews(context.packageName, R.layout.overview_pin).apply {
        if (moment == null) return@apply
        for (part in listOf(R.id.overview_pin_ring, R.id.overview_pin_face, R.id.overview_pin_logo)) show(part, true)
        setImageViewResource(R.id.overview_pin_logo, logoResource(moment.id))
        palette.tint(this, R.id.overview_pin_ring) { if (moment.warn) it.low else it.mint }
        palette.tint(this, R.id.overview_pin_face) { it.night }
        setOnClickPendingIntent(R.id.overview_pin, account(moment.id))
        setContentDescription(R.id.overview_pin, "${context.clock(moment.at, true)}, ${moment.text}")
    }

    private fun RemoteViews.week(visible: Boolean) {
        show(R.id.overview_week, visible)
        if (!visible) return
        setOnClickPendingIntent(R.id.overview_week, open)
        palette.text(this, R.id.overview_week_title, R.color.widget_text)
        val index = glance.week.indexOfFirst { it.marks.isNotEmpty() }
        val soonest = glance.week[index]
        val title = when (index) {
            0 -> context.getString(R.string.overview_widget_today)
            1 -> context.getString(R.string.overview_widget_tomorrow)
            else -> soonest.date.dayOfWeek.getDisplayName(TextStyle.FULL, Locale.getDefault())
        }
        setTextViewText(R.id.overview_week_next, "$title  ·  " + soonest.marks.joinToString(", ") { it.text })
        palette.text(this, R.id.overview_week_next, R.color.widget_muted)
        removeAllViews(R.id.overview_days)
        glance.week.forEachIndexed { n, day -> addView(R.id.overview_days, day(n, day)) }
    }

    private fun day(index: Int, day: Day) = RemoteViews(context.packageName, R.layout.overview_day).apply {
        val ids = day.marks.map { it.id }.distinct()
        val name = if (index == 0) context.getString(R.string.overview_widget_today)
            else day.date.dayOfWeek.getDisplayName(TextStyle.SHORT, Locale.getDefault())
        val number = day.date.dayOfMonth.toString()
        setTextViewText(R.id.overview_day_name, name)
        palette.text(this, R.id.overview_day_name, R.color.widget_muted)
        if (ids.isEmpty()) {
            setTextViewText(R.id.overview_day_number, number)
            palette.text(this, R.id.overview_day_number, R.color.widget_muted)
            palette.tint(this, R.id.overview_day_none) { it.track }
            return@apply
        }
        setTextViewText(R.id.overview_day_number, SpannableString(number).apply {
            setSpan(StyleSpan(Typeface.BOLD), 0, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        })
        // A plan that ends is the one date here that costs something.
        palette.text(this, R.id.overview_day_number,
            if (day.marks.any { it.ends }) R.color.widget_low else R.color.widget_text)
        show(R.id.overview_day_none, false)
        show(R.id.overview_day_first, true)
        setImageViewResource(R.id.overview_day_first, logoResource(ids[0]))
        if (ids.size == 2) {
            show(R.id.overview_day_second, true)
            setImageViewResource(R.id.overview_day_second, logoResource(ids[1]))
        } else if (ids.size > 2) {
            show(R.id.overview_day_more, true)
            setTextViewText(R.id.overview_day_more, context.getString(R.string.overview_widget_extra, ids.size - 1))
            palette.text(this, R.id.overview_day_more, R.color.widget_muted)
        }
        setOnClickPendingIntent(R.id.overview_day, account(ids[0]))
        setContentDescription(R.id.overview_day, "$name $number, " + day.marks.joinToString(", ") { it.text })
    }

    private companion object {
        // The sentence, its second line, the gap under them and the bottom edge.
        const val HEAD = 38 + 16 + 4 + 6
        const val SECTION = 18
        const val ROW = 23
        const val TODAY = 52
        const val WEEK = 58
        const val PLACES = 12
        val TICKS = listOf(R.id.overview_tick_0, R.id.overview_tick_1, R.id.overview_tick_2,
            R.id.overview_tick_3, R.id.overview_tick_4, R.id.overview_tick_5)
    }
}
