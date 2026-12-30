package io.github.faisalmahdy.roomleft

import android.content.Context
import android.text.format.DateFormat
import java.time.LocalDate
import java.time.format.TextStyle
import java.time.temporal.ChronoUnit
import java.util.Date
import java.util.Locale

private const val DAY = 24 * 60 * MINUTE

internal enum class Tone { GOOD, WARN, BAD }

/** The sentence on top of the home screen. [key] is the part of [title] that carries the color. */
internal data class Verdict(
    val title: String, val detail: String = "", val key: String = "", val tone: Tone = Tone.GOOD,
    val id: String? = null, val device: Boolean = false
)

/** Something that happens at a known clock time in the next 24 hours. */
internal data class Moment(val at: Long, val id: String, val text: String, val warn: Boolean = false)
internal data class DayMark(val id: String, val text: String, val ends: Boolean = false)
internal data class Day(val date: LocalDate, val marks: List<DayMark>)

/** What to use now, what comes back today and what the week holds. The rows
 * themselves come from [Overview], so the phone and the widget always agree. */
internal data class Glance(
    val verdict: Verdict, val ready: Int?, val total: Int, val first: String?,
    val today: List<Moment>, val week: List<Day>
)

/** The widget's rows are too narrow for "AM", so everything on it uses their short form. */
internal fun Context.clock(at: Long, compact: Boolean = false): String =
    if (compact) DateFormat.format("HH:mm", at).toString() else DateFormat.getTimeFormat(this).format(Date(at))

private class Spare(val over: Double, val left: Int, val at: Long)

/** Room that would go to waste: a long window with far more left than the time
 * to its reset. At an even pace both shrink together. */
private fun Reading.spare(now: Long): Spare? = limits.mapNotNull { q ->
    val start = q.startAt
    val end = q.resetAt
    if (start == null || end == null || q.reached || end <= now || end - start < DAY || (!q.account && !q.pool)) null
    else Spare(q.left - (end - now) * 100.0 / (end - start), q.left, end)
}.maxByOrNull { it.over }

internal fun Context.glance(
    now: Long, readings: List<Reading>, data: Overview, busy: Boolean = false,
    plans: (String) -> PlanEvent? = { Subscriptions.next(this, it, now) },
    // A widget is redrawn late. It names clock times, which stay true while it waits.
    widget: Boolean = false
): Glance {
    val rows = data.ai.associateBy { it.id }
    val weekly = Store.claudeWeekly(this)
    val today = Subscriptions.today(now)
    fun title(id: String) = rows[id]?.title ?: id
    fun hour(at: Long) = clock(at, widget)
    fun dayName(at: Long): String {
        val date = Subscriptions.today(at)
        val days = ChronoUnit.DAYS.between(today, date)
        return when {
            days <= 0L -> "at ${hour(at)}"
            days == 1L -> "tomorrow"
            days < 7L -> date.dayOfWeek.getDisplayName(TextStyle.FULL, Locale.getDefault())
            else -> DateFormat.format("MMM d", at).toString()
        }
    }
    // A sync that failed for every account is no fault of any one of them.
    val outage = Store.error(this)
    // A reset time stays true after its reading ages, so a saved one counts for a day.
    val dated = readings.filter { it.checkedAt > 0 && now - it.checkedAt in -MINUTE until DAY }

    val moments = buildList {
        val window = (now + 1)..(now + DAY)
        for (row in dated) {
            val name = title(row.id)
            val back = row.backAt(now)
            val resets = row.limits.filter { it.resetAt != null && it.resetAt in window }.groupBy { it.resetAt!! }
            for ((at, limits) in resets) {
                val what = limits.joinToString(", ") { it.label } + if (limits.size == 1) " refills" else " refill"
                add(Moment(at, row.id, if (at == back) "$name is back" else "$name $what"))
            }
            if (back != null && back in window && back !in resets) add(Moment(back, row.id, "$name is back"))
            row.expiries.filter { it in window }.groupingBy { it }.eachCount().forEach { (at, count) ->
                add(Moment(at, row.id, "$count $name reset credit" + if (count == 1) " expires" else "s expire", true))
            }
        }
    }.sortedBy { it.at }

    val week = (0L..7L).map { offset ->
        val date = today.plusDays(offset)
        Day(date, buildList {
            for (row in dated) {
                val refills = row.limits.any { q ->
                    val end = q.resetAt ?: return@any false
                    // Without a start, only a reset more than a day after the check proves a long window.
                    val long = q.startAt?.let { end - it >= DAY } ?: (end - row.checkedAt > DAY)
                    end > now && long && (q.account || q.pool) && Subscriptions.today(end) == date
                }
                if (refills) add(DayMark(row.id, "${title(row.id)} refills"))
            }
            for (item in data.ai) {
                val plan = plans(item.id)?.takeIf { it.days >= 0 && it.date == date } ?: continue
                add(DayMark(item.id, "${item.title} ${if (plan.monthly) "renews" else "ends"}", !plan.monthly))
            }
        })
    }

    // Use first: the most room about to be lost, on an account that works right now.
    val first = readings.mapNotNull { r ->
        val row = rows[r.id] ?: return@mapNotNull null
        val failed = r.issue != null && r.issue != outage
        if (failed || r !in dated || r.availability !in setOf("ready", "partial") || row.out || row.low ||
            r.limits.any { !it.active(now) } || plans(r.id)?.let { it.days < 0 } == true) return@mapNotNull null
        r.spare(now)?.takeIf { it.over >= 25 }?.let { Triple(r, row, it) }
    }.maxByOrNull { it.third.over }

    // Trouble, in the order it can still be acted on. An account that is out for
    // days is already known, so it comes last.
    class News(val rank: Double, val text: String, val key: String, val tone: Tone,
               val id: String?, val device: Boolean = false)
    val news = buildList {
        for (item in data.ai) {
            val r = readings.find { it.id == item.id }
            val plan = plans(item.id)
            if (plan != null && plan.days < 0) continue
            if (r != null && r.issue != null && r.issue != outage) {
                add(News(0.0, "${item.title} needs a look", "needs a look", Tone.WARN, item.id))
            } else if (r != null && item.out) {
                val back = r.backAt(now)
                when {
                    back == null -> add(News(7.0, "${item.title} is out", "out", Tone.BAD, item.id))
                    back - now < DAY -> hour(back).let {
                        add(News(1 + (back - now).toDouble() / DAY / 10, "${item.title} is back at $it", it, Tone.BAD, item.id))
                    }
                    else -> add(News(7.0, "${item.title} is out until ${dayName(back)}", "out", Tone.BAD, item.id))
                }
            } else if (r != null && item.low) {
                val quota = r.featured(now, weekly)
                val name = if (quota == null || quota.account) item.title else "${item.title} ${quota.label}"
                add(News(2 + (item.percent ?: 0) / 100.0, "$name is down to ${item.value}", item.value, Tone.BAD, item.id))
            }
            if (plan != null && !plan.monthly && plan.days in 0..7) {
                val day = when (plan.days) {
                    0L -> "today"
                    1L -> "tomorrow"
                    else -> plan.date.dayOfWeek.getDisplayName(TextStyle.FULL, Locale.getDefault())
                }
                add(News(6.0, "${item.title} ends $day", "ends", Tone.WARN, item.id))
            }
        }
        val hint = data.reminder
        if (hint?.at != null && hint.id != first?.first?.id) {
            val unused = "${hint.value} unused"
            val time = if (widget) "at ${hour(hint.at)}" else "in ${remaining(hint.at, now)}"
            add(News(5.0, "${hint.name} resets $time, $unused", unused, Tone.GOOD, hint.id))
        }
        for (device in data.devices) {
            if (!device.lowRam && !device.lowDisk) continue
            fun share(space: Capacity?) = space?.let { it.available.toDouble() / it.total } ?: 1.0
            val memory = device.lowRam && (!device.lowDisk || share(device.ram) < share(device.disk))
            val what = if (memory) "memory" else "disk"
            add(News(3 + share(if (memory) device.ram else device.disk), "${device.name} is low on $what",
                "low on $what", Tone.WARN, device.id, true))
        }
    }.sortedBy { it.rank }

    val known = data.ai.any { it.value != "—" } || data.devices.any { it.ram != null || it.disk != null }
    val live = readings.count { it.fresh(now) }
    // Every reading is a saved one. Nothing here may claim to be how things are now.
    val aged = readings.isNotEmpty() && live == 0
    val next = moments.firstOrNull()?.let { "Next: ${it.text}, ${hour(it.at)}." }
    val verdict = when {
        !known -> Verdict(if (busy) "Checking…" else "Refresh to see your room",
            "Subscriptions and devices, in one look.")
        first != null -> {
            val (reading, row, spare) = first
            val was = if (reading.fresh(now)) "" else "was "
            val why = "Refills ${dayName(spare.at)}, $was${if (spare.left >= 70) "mostly" else "partly"} unused"
            val also = news.firstOrNull()?.text?.takeIf { why.length + it.length <= 58 }
            Verdict("Use ${row.title} first", listOfNotNull(why, also).joinToString(". ") + ".",
                row.title, Tone.GOOD, reading.id)
        }
        news.isEmpty() && aged -> Verdict("Saved readings", listOfNotNull("Refresh for a current look.", next)
            .joinToString(" "))
        news.isEmpty() -> Verdict("Plenty of room", next ?: "Nothing needs you.")
        else -> {
            val top = news.first()
            val rest = news.drop(1).map { it.text }
            val said = rest.take(2).takeIf { it.joinToString(". ").length <= 58 } ?: rest.take(1)
            val others = data.ai.size + data.devices.size - news.mapTo(HashSet()) { it.id }.size
            val tail = when {
                said.size != rest.size || others <= 0 -> null
                aged -> "AI readings are saved."
                else -> "The rest has room."
            }
            Verdict(top.text, (said.map { "$it." } + listOfNotNull(tail)).joinToString(" "),
                top.key, top.tone, top.id, top.device)
        }
    }
    return Glance(verdict, if (live == 0) null else readings.count { it.ready(now) }, readings.size,
        first?.first?.id, moments, week)
}
