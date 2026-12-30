package io.github.faisalmahdy.roomleft

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.os.Build
import android.text.SpannableString
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextUtils
import android.text.format.DateFormat
import android.text.style.ForegroundColorSpan
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.util.Locale
import kotlin.math.roundToInt

/** [account] is a tap on a row, which opens or closes it. [show] always opens it. */
internal class GlanceActions(
    val refresh: () -> Unit, val account: (String) -> Unit, val devices: () -> Unit,
    val show: (String) -> Unit = account,
    /** What an open row shows beneath itself. The screen never decides which limits those are. */
    val detail: (String) -> View? = { null }
)

/** What the person opened on the home screen. It outlives the minute-by-minute redraw. */
internal class GlanceView {
    var day: LocalDate? = null
    var allToday = false
}

private const val SHOWN_TODAY = 3

/** The home screen: one sentence, every account and device as a row, then what
 * returns today and this week. Rows use the same snapshot as the home screen widget. */
internal fun Context.glanceScreen(
    data: Overview, glance: Glance, now: Long, busy: Boolean, actions: GlanceActions,
    open: String? = null, empty: String = "Refresh to check subscriptions.", notice: View? = null,
    view: GlanceView = GlanceView()
): LinearLayout {
    val colors = palette
    val config = resources.configuration
    val compact = config.screenWidthDp < 360 || config.fontScale > 1.05f
    val edge = if (compact) 12 else 16
    // Number columns keep their place when the font grows, up to a point.
    val scale = config.fontScale.coerceIn(1f, 1.25f)
    fun wide(size: Int) = (dp(size) * scale).roundToInt()
    val hairline = (dp(1) / 2).coerceAtLeast(1)
    val page = column().apply { setPadding(dp(edge), dp(2), dp(edge), dp(20)) }
    fun strong(value: String, size: Int, color: Int = colors.ink) =
        text(value, size, color).apply { typeface = Typeface.create(typeface, Typeface.BOLD) }
    fun rule() = page.put(View(this).apply { setBackgroundColor(colors.border) }, FULL, hairline)
    fun TextView.oneLine() = apply {
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }

    val bar = page.put(row()).apply { minimumHeight = dp(52) }
    bar.put(logo("tide"), dp(30), dp(30))
    val brand = bar.put(column(), 0, WRAP, 1f, start = 9)
    brand.put(strong("Room Left", 20))
    val stamp = if (busy) "Refreshing…" else data.stamp
    if (stamp.isNotBlank()) {
        val status = text(stamp, 12, colors.dim)
        if (compact || stamp.length > 14) brand.put(status, top = 2) else bar.put(status, WRAP)
    }
    bar.put(glyph("refresh", colors.mint), dp(48), dp(48), start = 2).apply {
        contentDescription = "Refresh"
        pad(13)
        isEnabled = !busy
        if (busy) alpha = .45f else tap(actions.refresh)
    }
    notice?.let { page.put(it, top = 2) }

    val verdict = glance.verdict
    val strip = page.put(row(), top = if (notice == null) 4 else 10).apply {
        background = shape(colors.panel, 18, colors.border)
        pad(15, 13)
        minimumHeight = dp(72)
    }
    val words = strip.put(column(), 0, WRAP, 1f)
    words.put(strong("", if (compact) 19 else 21).apply {
        val from = if (verdict.key.isEmpty()) -1 else verdict.title.indexOf(verdict.key)
        text = SpannableString(verdict.title).apply {
            val tone = when (verdict.tone) {
                Tone.GOOD -> colors.mint
                Tone.WARN -> colors.low
                Tone.BAD -> colors.coral
            }
            if (from >= 0) setSpan(ForegroundColorSpan(tone), from, from + verdict.key.length,
                Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        setLineSpacing(dp(2).toFloat(), 1f)
        if (Build.VERSION.SDK_INT >= 28) isAccessibilityHeading = true
    })
    if (verdict.detail.isNotBlank()) words.put(text(verdict.detail, 13, colors.dim).apply {
        setLineSpacing(dp(3).toFloat(), 1f)
    }, top = 5)
    glance.ready?.let { ready ->
        strip.put(View(this).apply { setBackgroundColor(colors.border) }, dp(1), FULL, start = 12)
        val count = strip.put(column(), WRAP, start = 12).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            contentDescription = "$ready of ${glance.total} ready now"
        }
        count.put(strong("$ready of ${glance.total}", 17), WRAP)
        count.put(text("ready now", 11, colors.dim), WRAP, top = 3)
    }
    when {
        verdict.device -> strip.tap(actions.devices)
        verdict.id != null -> strip.tap { actions.show(verdict.id) }
    }

    fun heading(title: String, note: String?, columns: List<Pair<String, Int>>) {
        val head = page.put(row(), top = 14).apply {
            gravity = Gravity.BOTTOM
            setPadding(0, 0, 0, dp(7))
        }
        // Large text leaves no room beside the title, so the unit goes under it.
        val stacked = config.fontScale > 1.05f
        val name = head.put(if (stacked) column() else row().apply { gravity = Gravity.BOTTOM }, 0, WRAP, 1f)
        name.put(strong(title, 16), WRAP).apply {
            if (Build.VERSION.SDK_INT >= 28) isAccessibilityHeading = true
        }
        if (note != null) name.put(text(note, 11, colors.dim).oneLine(), WRAP, start = if (stacked) 0 else 8)
        for ((label, width) in columns) head.put(text(label, 11, colors.dim, true).end(), width)
        rule()
    }

    val valueWidth = wide(if (compact) 50 else 56)
    val resetWidth = wide(if (compact) 76 else 84)
    val tagged = dp(config.screenWidthDp - 2 * edge - 36 - 70) - valueWidth - resetWidth
    heading("AI", null, listOf("Left" to valueWidth, "Resets in" to resetWidth))
    if (data.ai.isEmpty()) page.put(text(empty, 14, colors.dim).apply {
        minimumHeight = dp(52)
        setLineSpacing(dp(3).toFloat(), 1f)
    })
    for (item in data.ai) {
        val credits = item.id == HIGGSFIELD
        val first = item.id == glance.first
        val value = when {
            item.out -> "Out"
            credits -> item.value.removeSuffix(" cr")
            else -> item.value
        }
        val reset = if (item.out) item.back ?: item.reset else item.reset
        val entry = page.put(row()).apply {
            minimumHeight = dp(54)
            pad(0, 8)
            tag = item.id
            val status = when {
                reset == "—" -> ""
                item.out -> if (item.back == null) ", $reset" else ", back in $reset"
                item.stale || credits -> ", $reset"
                else -> ", resets in $reset"
            }
            val amount = when {
                item.out -> ", out"
                item.value == "—" -> ""
                else -> ", ${item.value} left"
            }
            contentDescription = "${item.name}$amount$status" + if (first) ", use first" else ""
            tap { actions.account(item.id) }
        }
        val tone = when {
            item.stale -> colors.dim
            item.out || item.low -> colors.coral
            else -> colors.ink
        }
        entry.put(logo(item.id).apply { if (item.stale || item.out) alpha = .6f }, dp(26), dp(26))
        val middle = entry.put(column(), 0, WRAP, 1f, start = 10)
        val title = middle.put(row())
        title.put(text(item.name, 15, colors.ink, true).oneLine().apply {
            if (first) maxWidth = tagged.coerceAtLeast(dp(48))
        }, WRAP)
        if (first) title.put(text("Use first", 11, colors.mint, true).apply {
            background = shape(colors.soft, 9)
            pad(7, 3)
        }, WRAP, start = 7)
        when {
            credits -> middle.put(text("Credits", 11, colors.dim), top = 4)
            // While an account is out, the bar is the wait: how much of the window has passed.
            item.out -> item.elapsed?.let { middle.put(PaceBar(this, it, colors.action), FULL, dp(5), top = 7) }
            item.percent != null -> middle.put(PaceBar(this, item.percent, when {
                item.stale -> colors.dim
                item.low -> colors.coral
                else -> colors.healthy
            }), FULL, dp(5), top = 7)
        }
        entry.put(strong(value, if (value.length > 5) 14 else 17, tone).end(), valueWidth)
        entry.put(text(reset, if (reset.length > 9) 12 else 13, if (item.soon) colors.mint else colors.dim,
            item.soon).end().apply {
            // "Renews Jan 6" breaks after the verb, never in the middle of the date.
            if (paint.measureText(reset) > resetWidth - dp(4)) text = reset.replaceFirst(" ", "\n")
        }, resetWidth)
        if (open == item.id) actions.detail(item.id)?.let {
            page.put(it, top = 2)
            page.put(View(this), FULL, dp(10))
        }
        rule()
    }

    val cpuWidth = wide(if (compact) 38 else 42)
    val spaceWidth = wide(if (compact) 68 else 78)
    heading("Devices", "GiB free", listOf("CPU" to cpuWidth, "RAM" to spaceWidth, "Disk" to spaceWidth))
    if (data.devices.isEmpty()) {
        page.put(text("Choose devices to show", 14, colors.mint, true).apply {
            minimumHeight = dp(52)
            tap(actions.devices)
        })
    }
    for (device in data.devices) {
        val saved = device.state != null
        val entry = page.put(row()).apply {
            minimumHeight = dp(54)
            pad(0, 8)
            tap(actions.devices)
        }
        val tint = DeviceSymbols.tint(device.color, colors)
        entry.put(ImageView(this).apply {
            setImageBitmap(DeviceSymbols.bitmap(device.icon, tint, dp(24)))
            if (saved) alpha = .6f
        }, dp(24), dp(24))
        val name = entry.put(column(), 0, WRAP, 1f, start = 10)
        name.put(text(device.name, 15, if (device.state == "Offline") colors.dim else colors.ink, true).apply {
            maxLines = if (compact) 2 else 1
            ellipsize = TextUtils.TruncateAt.END
        })
        if (device.ram == null && device.disk == null) {
            // Nothing to line up, so the reason takes the place of the three figures.
            entry.put(text(device.state ?: "No reading", 13, colors.dim).end(), WRAP)
        } else {
            device.state?.let { name.put(text(it, 11, colors.dim), top = 3) }
            val busyCpu = device.cpu != null && device.cpu >= 90
            entry.put(text(device.cpu?.let { "$it%" } ?: "—", 14, when {
                device.cpu == null -> colors.dim
                busyCpu -> colors.low
                else -> colors.ink
            }, device.cpu != null).end().apply {
                contentDescription = device.cpu?.let { "CPU $it% busy" } ?: "CPU unavailable"
            }, cpuWidth)
            entry.put(freeSpace(device.ram, "RAM", device.lowRam, saved), spaceWidth)
            entry.put(freeSpace(device.disk, "Disk", device.lowDisk, saved), spaceWidth)
        }
        rule()
    }
    if (data.devices.size == 1) page.put(text("Add your other devices  ›", 13, colors.mint, true).apply {
        minimumHeight = dp(48)
        tap(actions.devices)
    })

    val day = page.put(column(), top = 16).apply {
        background = shape(colors.panel, 18, colors.border)
        pad(15, 13)
    }
    val dayHead = day.put(row())
    dayHead.put(strong("Today", 16), 0, WRAP, 1f).apply {
        if (Build.VERSION.SDK_INT >= 28) isAccessibilityHeading = true
    }
    dayHead.put(text(DateFormat.format("EEE, MMM d", now).toString(), 12, colors.dim), WRAP)
    if (glance.today.isEmpty()) {
        day.put(text("Nothing resets in the next 24 hours.", 13, colors.dim), top = 8)
    } else {
        day.put(DayLine(this, now, glance.today), FULL, dp(58), top = 12)
        val timeWidth = wide(if (DateFormat.is24HourFormat(this)) 44 else 68)
        val later = mutableListOf<View>()
        glance.today.forEachIndexed { index, moment ->
            val event = day.put(row(), top = if (index == 0) 6 else 0).apply {
                minimumHeight = dp(44)
                pad(0, 4)
                contentDescription = "${clock(moment.at)}, ${moment.text}, in ${remaining(moment.at, now)}"
                tap { actions.show(moment.id) }
            }
            event.put(strong(clock(moment.at), 13), timeWidth)
            event.put(logo(moment.id), dp(18), dp(18))
            event.put(text(moment.text, 13, if (moment.warn) colors.low else colors.ink).apply {
                // Wraps before it is cut: the end of the sentence says what happens.
                maxLines = 3
                ellipsize = TextUtils.TruncateAt.END
            }, 0, WRAP, 1f, start = 8)
            event.put(text(remaining(moment.at, now), 12, colors.dim).end(), WRAP)
            if (index >= SHOWN_TODAY && !view.allToday) {
                event.visibility = View.GONE
                later += event
            }
        }
        if (later.isNotEmpty()) day.put(text("${later.size} more today  ›", 13, colors.mint, true).apply {
            minimumHeight = dp(44)
            tap {
                view.allToday = true
                later.forEach { it.visibility = View.VISIBLE }
                visibility = View.GONE
            }
        })
    }

    val weekHead = page.put(row(), top = 18).apply { gravity = Gravity.BOTTOM }
    weekHead.put(strong("Next 7 days", 16), 0, WRAP, 1f).apply {
        if (Build.VERSION.SDK_INT >= 28) isAccessibilityHeading = true
    }
    weekHead.put(text("refills and renewals", 11, colors.dim), WRAP)
    val ribbon = page.put(row(), top = 8).apply { gravity = Gravity.TOP }
    val firstBusy = glance.week.indexOfFirst { it.marks.isNotEmpty() }
    val caption = text(if (firstBusy >= 0) "" else "No refills or renewals this week.", 13,
        if (firstBusy >= 0) colors.ink else colors.dim).apply { setLineSpacing(dp(3).toFloat(), 1f) }
    val cells = mutableListOf<LinearLayout>()
    fun choose(index: Int) {
        val picked = glance.week[index]
        cells.forEachIndexed { n, cell -> cell.background = if (n == index) shape(colors.soft, 12) else null }
        val title = when (index) {
            0 -> "Today"
            1 -> "Tomorrow"
            else -> picked.date.format(DateTimeFormatter.ofPattern("EEE, MMM d", Locale.getDefault()))
        }
        caption.text = SpannableStringBuilder().apply {
            append(title, StyleSpan(Typeface.BOLD), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            for (mark in picked.marks) {
                append("  ·  ")
                if (mark.ends) append(mark.text, ForegroundColorSpan(colors.low), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                else append(mark.text)
            }
        }
    }
    glance.week.forEachIndexed { index, date ->
        val busyDay = date.marks.isNotEmpty()
        val ends = date.marks.any { it.ends }
        val cell = ribbon.put(column(), 0, WRAP, 1f).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            minimumHeight = dp(72)
            setPadding(0, dp(6), 0, dp(6))
        }
        cells += cell
        val marks = cell.put(row().apply { gravity = Gravity.CENTER }, WRAP, dp(22))
        val ids = date.marks.map { it.id }.distinct()
        ids.take(if (ids.size > 2) 1 else 2).forEachIndexed { n, id ->
            marks.put(logo(id), dp(18), dp(18), start = if (n == 0) 0 else -5)
        }
        if (ids.size > 2) marks.put(text("+${ids.size - 1}", 10, colors.dim, true), WRAP, start = 2)
        cell.put(View(this).apply {
            background = shape(when {
                ends -> colors.low
                busyDay -> colors.mint
                else -> colors.track
            }, 3)
        }, dp(6), dp(6), top = 4)
        val weekday = if (index == 0) "Today" else date.date.dayOfWeek.getDisplayName(TextStyle.SHORT, Locale.getDefault())
        cell.put(text(weekday, 10, colors.dim), WRAP, top = 5)
        cell.put(text(date.date.dayOfMonth.toString(), 13, if (busyDay) colors.ink else colors.dim, busyDay), WRAP, top = 2)
        if (busyDay) {
            cell.contentDescription = "$weekday ${date.date.dayOfMonth}, " + date.marks.joinToString(", ") { it.text }
            cell.setOnClickListener {
                view.day = date.date
                choose(index)
            }
            cell.isFocusable = true
        }
    }
    val kept = glance.week.indexOfFirst { it.date == view.day && it.marks.isNotEmpty() }
    if (firstBusy >= 0) choose(if (kept >= 0) kept else firstBusy)
    page.put(caption, top = 6)
    return page
}

private fun TextView.end() = apply {
    gravity = Gravity.END or Gravity.CENTER_VERTICAL
    setPaddingRelative(context.dp(4), 0, 0, 0)
    fontFeatureSettings = "'tnum'"
}

/** Free of total, with the free share as a bar: a full bar is an empty machine. */
private fun Context.freeSpace(space: Capacity?, title: String, warning: Boolean, saved: Boolean): View {
    if (space == null) return text("—", 14, dim).end().apply { contentDescription = "$title unavailable" }
    fun number(bytes: Long): String = when {
        bytes % (1L shl 30) == 0L -> (bytes shr 30).toString()
        bytes >= 100L shl 30 -> ((bytes + (1L shl 29)) shr 30).toString()
        else -> gib(bytes).removeSuffix(" GiB")
    }
    val color = when {
        saved -> dim
        warning -> low
        else -> ink
    }
    val free = number(space.available)
    val total = number(space.total)
    val cell = column().apply { setPaddingRelative(dp(8), 0, 0, 0) }
    cell.put(text("", if (free.length + total.length > 7) 12 else 14, color).apply {
        gravity = Gravity.END or Gravity.CENTER_VERTICAL
        fontFeatureSettings = "'tnum'"
        maxLines = 1
        text = SpannableStringBuilder().apply {
            append(free, StyleSpan(Typeface.BOLD), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            append(" / $total", RelativeSizeSpan(.82f), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        contentDescription = "$title $free of $total GiB free"
    })
    val bar = when {
        saved -> dim
        warning -> low
        else -> palette.healthy
    }
    cell.put(PaceBar(this, space.availablePercent, bar), FULL, dp(4), top = 6)
    return cell
}

/** The next 24 hours on one line. The first hours get the most room, because
 * that is where "is it back yet" is decided. */
@SuppressLint("ViewConstructor") // Created exclusively in Kotlin.
internal class DayLine(context: Context, private val now: Long, private val moments: List<Moment>) : View(context) {
    private val colors = context.palette
    private val brush = Paint(Paint.ANTI_ALIAS_FLAG)
    private val label = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = colors.dim
        textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 10f, resources.displayMetrics)
    }
    private val marks = moments.map { context.getDrawable(logoResource(it.id)) }

    init {
        contentDescription = when (moments.size) {
            1 -> "1 event in the next 24 hours"
            else -> "${moments.size} events in the next 24 hours"
        }
    }

    override fun onDraw(canvas: Canvas) {
        fun px(size: Float) = size * resources.displayMetrics.density
        val pin = px(22f)
        val start = pin / 2
        val span = width - pin
        val line = pin + px(9f)
        brush.style = Paint.Style.FILL
        brush.color = colors.track
        canvas.drawRoundRect(start, line - px(1.5f), start + span, line + px(1.5f), px(1.5f), px(1.5f), brush)
        for ((hours, share) in STOPS) {
            val x = start + span * share
            brush.color = colors.dim
            brush.strokeWidth = px(1f)
            if (hours > 0) canvas.drawLine(x, line - px(3.5f), x, line + px(3.5f), brush)
            label.textAlign = when (share) {
                0f -> Paint.Align.LEFT
                1f -> Paint.Align.RIGHT
                else -> Paint.Align.CENTER
            }
            val at = when (share) {
                0f -> 0f
                1f -> width.toFloat()
                else -> x
            }
            canvas.drawText(if (hours == 0) "now" else "${hours}h", at, line + px(9f) + label.textSize, label)
        }
        brush.color = colors.mint
        canvas.drawCircle(start, line, px(4.5f), brush)
        var last = Float.NEGATIVE_INFINITY
        moments.forEachIndexed { index, moment ->
            // Two things at the same minute still get a pin each, side by side.
            val x = (start + span * place(moment.at - now)).coerceAtLeast(last + pin + px(1f)).coerceAtMost(start + span)
            last = x
            val ring = if (moment.warn) colors.low else colors.mint
            brush.style = Paint.Style.STROKE
            brush.strokeWidth = px(1.5f)
            brush.color = ring
            canvas.drawLine(x, pin - px(1f), x, line, brush)
            brush.style = Paint.Style.FILL
            brush.color = colors.night
            canvas.drawCircle(x, pin / 2, pin / 2, brush)
            brush.style = Paint.Style.STROKE
            brush.color = ring
            canvas.drawCircle(x, pin / 2, pin / 2 - px(.75f), brush)
            val half = px(6.5f).roundToInt()
            marks[index]?.apply {
                setBounds(x.roundToInt() - half, (pin / 2).roundToInt() - half,
                    x.roundToInt() + half, (pin / 2).roundToInt() + half)
                draw(canvas)
            }
        }
    }

    companion object {
        private const val HOUR = 60 * MINUTE
        private val STOPS = listOf(0 to 0f, 1 to .18f, 3 to .36f, 6 to .54f, 12 to .76f, 24 to 1f)

        /** Where a time from now sits along the line, from 0 to 1. */
        fun place(ahead: Long): Float {
            val hours = (ahead.toFloat() / HOUR).coerceIn(0f, 24f)
            val next = STOPS.indexOfFirst { it.first >= hours }.coerceAtLeast(1)
            val (fromHours, from) = STOPS[next - 1]
            val (toHours, to) = STOPS[next]
            return from + (to - from) * (hours - fromHours) / (toHours - fromHours)
        }
    }
}
