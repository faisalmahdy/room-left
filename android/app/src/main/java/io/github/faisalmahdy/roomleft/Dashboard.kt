package io.github.faisalmahdy.roomleft

import android.content.Context
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import java.util.Date

internal fun Context.shortTime(at: Long): String {
    val date = Date(at)
    val time = DateFormat.getTimeFormat(this).format(date)
    return if (DateUtils.isToday(at)) time else "${DateFormat.format("MMM d", date)} · $time"
}

internal data class Event(val at: Long, val row: Reading, val action: String, val expiry: Boolean)
internal fun agenda(rows: List<Reading>, now: Long) = buildList {
    val day = (now + 1)..(now + 1440 * MINUTE)
    for (row in rows.filter { it.fresh(now) }) {
        row.limits.filter { it.resetAt != null && it.resetAt in day }.groupBy { it.resetAt!! }.forEach { (at, limits) ->
            add(Event(at, row, limits.joinToString(", ") { it.label } + if (limits.size == 1) " resets" else " reset", false))
        }
        row.expiries.filter { it in day }.groupingBy { it }.eachCount().forEach { (at, n) ->
            add(Event(at, row, if (n == 1) "1 reset credit expires" else "$n reset credits expire", true))
        }
    }
}.sortedBy { it.at }

internal fun Reading.backAt(now: Long): Long? {
    if (!fresh(now) || availability != "blocked" || limits.any { !it.active(now) }) return null
    // A single model reset is insufficient evidence of an account-wide return.
    return blockedUntil?.takeIf { it > now }
}

internal fun Reading.shortName() = name.substringBefore(" · ")

internal fun Reading.condition(now: Long, weekly: Boolean) = when {
    issue != null && checkedAt == 0L -> "Check setup"
    !fresh(now) -> "Saved"
    limits.isEmpty() || limits.any { !it.active(now) } -> "Reset due"
    availability == "blocked" -> "At limit"
    availability == "partial" -> "Partial"
    !ready(now) -> "Unknown"
    (featured(now, weekly)?.left ?: 100) <= 10 -> "Nearly out"
    (featured(now, weekly)?.left ?: 100) <= 30 -> "Low"
    else -> "Ready"
}

internal data class Notice(val row: Reading, val caption: String, val priority: Int, val order: Long = 0)
internal fun notices(rows: List<Reading>, now: Long, weekly: Boolean): List<Notice> =
    rows.mapNotNull { r ->
        val back = r.backAt(now)
        val expiry = r.expiries.firstOrNull { it > now && it <= now + 1440 * MINUTE }
        val condition = r.condition(now, weekly)
        val quota = r.featured(now, weekly)
        val short = r.shortName()
        when {
            back != null -> Notice(r, "$short back in ${remaining(back, now)}", 0, back)
            condition == "At limit" -> Notice(r, "$short at limit", 0, Long.MAX_VALUE)
            !r.fresh(now) -> Notice(r, "$short · $condition", 3)
            condition == "Reset due" -> Notice(r, "$short · reset due", 3)
            expiry != null -> Notice(r, "$short reset expires in ${remaining(expiry, now)}", 1, expiry)
            condition == "Partial" -> Notice(r, "$short · some limits reached", 2)
            quota != null && quota.left <= 30 -> Notice(r, "$short · ${quota.percentText()} left", 2, quota.left.toLong())
            else -> null
        }
    }.sortedWith(compareBy({ it.priority }, { it.order }))

internal fun statusLine(rows: List<Reading>, now: Long, weekly: Boolean) =
    rows.joinToString("  ·  ") { r ->
        val q = r.featured(now, weekly)
        val status = when (val state = r.condition(now, weekly)) {
            "At limit" -> r.backAt(now)?.let { "back in ${remaining(it, now)}" } ?: state
            "Nearly out", "Low", "Ready" -> q?.let { "${it.label} ${it.percentText()}" } ?: state
            else -> state
        }
        "${r.shortName()} $status"
    }

internal fun Context.quotaRow(q: Quota, now: Long, live: Boolean, clock: Boolean, open: () -> Unit): View {
    val area = column().apply { minimumHeight = dp(48); gravity = Gravity.CENTER_VERTICAL; tap(open) }
    val label = area.put(row())
    label.put(text(q.label, 14), 0, WRAP, 1f)
    if (!q.active(now)) {
        label.put(text("Awaiting update", 13, dim), WRAP, start = 4)
        return area
    }
    val left = "${q.percentText()} left"
    label.put(text(left, 14, if (live) shade(q.left) else dim, true), WRAP, start = 6)
    val reset = q.resetAt?.let { if (clock) shortTime(it) else remaining(it, now) }
    val compact = resources.configuration.let { it.screenWidthDp / it.fontScale < 330 }
    if (reset != null && !compact && reset.length <= 9) label.put(text(reset, 13, dim), WRAP, start = 11)
    val waiting = live && q.reached && q.startAt != null && q.resetAt != null && q.startAt < now
    val percent = if (waiting) (((now - q.startAt!!) * 100.0) / (q.resetAt!! - q.startAt)).toInt() else q.left
    val color = when {
        !live -> dim
        waiting -> palette.action
        else -> palette.meter(q.left)
    }
    area.put(PaceBar(this, percent, color, q.tick.takeIf { live && !waiting }), FULL, dp(6), top = 6)
    if (reset != null && (compact || reset.length > 9 || waiting)) {
        val caption = if (waiting) "$percent% of window elapsed" else ""
        val date = if (compact || reset.length > 9) "Resets ${if (clock) "at" else "in"} $reset" else ""
        area.put(text(listOf(caption, date).filter { it.isNotEmpty() }.joinToString("  ·  "), 12, dim), top = 4)
    }
    return area
}

internal fun Context.showDetails(box: LinearLayout, reading: Reading, selected: Quota?, now: Long) {
    box.put(View(this).apply { setBackgroundColor(context.border) }, FULL, dp(1), top = 12)
    if (selected != null) {
        val q = selected
        box.put(text("${q.label}  ·  History", 15, ink, true), top = 14)
        val live = reading.fresh(now) && q.active(now)
        val forecast = if (live) q.projection(reading.checkedAt) else null
        if (q.history.isNotEmpty() && q.startAt != null && q.resetAt != null) {
            box.put(HistoryPlot(this, q, forecast), FULL, dp(112), top = 10)
            val times = box.put(row(), top = 3)
            times.put(text(shortTime(q.startAt), 11, dim), 0, WRAP, 1f)
            times.put(text(shortTime(q.resetAt), 11, dim).apply { gravity = Gravity.END }, 0, WRAP, 1f)
            box.put(text("Dashed line · even pace" + if (forecast == null) "" else "     Shading · forecast", 12, dim), top = 8)
        }
        val guidance = when {
            !live -> "Waiting for a fresh reading."
            q.reached -> "This limit is reached. Check again after the reset."
            q.startAt == null || q.resetAt == null -> "The provider hasn’t reported a full reset window."
            forecast != null -> forecast.text
            else -> "Learning your pace. The forecast appears after enough readings in this window."
        }
        box.put(text(guidance, 14, if (forecast == null) dim else mint, true), top = 10)
        if (live) listOfNotNull(q.pace, q.budget).forEach { box.put(text(it, 13, dim), top = 5) }
    }
    for (item in reading.spend) {
        if (!item.notable) box.put(text("${item.label}  ·  ${item.value}", 14, ink, true), top = 12)
        item.lines.forEach { box.put(text(it, 13, dim), top = 5) }
    }
    if (reading.limits.size > 1) box.put(text("Tap a quota above to view its history.", 12, dim), top = 12)
}
