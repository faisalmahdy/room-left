package io.github.faisalmahdy.roomleft

import android.content.Context
import android.content.SharedPreferences
import org.json.JSONObject
import java.time.Instant
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale

private val shortDate = DateTimeFormatter.ofPattern("MMM d", Locale.US)
private val fullDate = DateTimeFormatter.ofPattern("MMM d, uuuu", Locale.US)

internal data class PlanEvent(val date: LocalDate, val days: Long, val monthly: Boolean) {
    private val verb get() = when {
        monthly -> "Renews"
        days < 0 -> "Ended"
        else -> "Ends"
    }
    val relative get() = when (days) {
        0L -> "Today"
        1L -> "Tomorrow"
        -1L -> "Yesterday"
        else -> if (days < 0) "${-days} days ago" else "In $days days"
    }
    val shortLabel get() = (if (monthly) "↻" else verb) + " " + date.format(shortDate)
    val caption get() = "$verb ${date.format(shortDate)}"
    val title get() = "$verb ${date.format(fullDate)}"
    val label get() = "$title  ·  $relative"
}

// Retain the original date. A January 31 plan renews on February's last day
// and returns to the 31st in March even when the phone was offline.
internal data class PlanDate(val kind: String, val date: LocalDate) {
    init {
        require(kind == "monthly" || kind == "ends")
        require(date.year in 2000..2199)
    }

    fun next(today: LocalDate): PlanEvent {
        val monthly = kind == "monthly"
        val at = if (!monthly || date >= today) date else {
            fun occurrence(month: YearMonth) = month.atDay(minOf(date.dayOfMonth, month.lengthOfMonth()))
            val month = YearMonth.from(today)
            occurrence(month).takeUnless { it < today } ?: occurrence(month.plusMonths(1))
        }
        return PlanEvent(at, ChronoUnit.DAYS.between(today, at), monthly)
    }

    fun encode() = JSONObject().put("kind", kind).put("date", date.toString()).toString()

    companion object {
        fun decode(value: JSONObject?): PlanDate? {
            val kind = value?.opt("kind") as? String ?: return null
            val raw = value.opt("date") as? String ?: return null
            if (raw.length != 10 || value.length() != 2) return null
            return runCatching { PlanDate(kind, LocalDate.parse(raw)) }.getOrNull()
        }
    }
}

internal object Subscriptions {
    // Both sets live with this connection and are cleared on disconnect or server change.
    private const val LOCAL = "subscription.local."
    private const val SERVER = "subscription.server."

    fun today(now: Long): LocalDate = Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()).toLocalDate()

    private fun read(context: Context, key: String): PlanDate? {
        val saved = Store.prefs(context).getString(key, null) ?: return null
        return runCatching { PlanDate.decode(JSONObject(saved)) }.getOrNull()
    }

    fun local(context: Context, id: String) = read(context, LOCAL + id)
    fun server(context: Context, id: String) = read(context, SERVER + id)
    fun next(context: Context, id: String, now: Long): PlanEvent? =
        (local(context, id) ?: server(context, id))?.next(today(now))

    fun save(context: Context, id: String, plan: PlanDate?): Boolean {
        val prefs = Store.prefs(context)
        if (Store.host(context).isBlank() || !prefs.contains(id) || prefs.getBoolean("devicesOnly", false) ||
            (id != HIGGSFIELD && providerOf(id) !in providers)) return false
        prefs.edit().putString(LOCAL + id, plan?.encode()).apply()
        RoomWidget.refresh(context)
        return true
    }

    // Called only for an accepted snapshot, in the same preferences transaction.
    // Failed syncs keep both dates. No remote snapshot ever replaces a local edit.
    fun reconcile(prefs: SharedPreferences, edit: SharedPreferences.Editor, ids: Set<String>, source: JSONObject?) {
        for (key in prefs.all.keys) {
            if (key.startsWith(SERVER)) edit.remove(key)
            // A devices-only feed can temporarily hide all accounts. A removed
            // extra slot must not pass its reminder to a later account with that ID.
            if (key.startsWith(LOCAL) && ids.isNotEmpty()) {
                val id = key.removePrefix(LOCAL)
                if (id !in ids && providerOf(id) != id) edit.remove(key)
            }
        }
        if (source == null) return
        for (id in ids) {
            val plan = PlanDate.decode(source.optJSONObject(id)) ?: continue
            edit.putString(SERVER + id, plan.encode())
        }
    }
}
