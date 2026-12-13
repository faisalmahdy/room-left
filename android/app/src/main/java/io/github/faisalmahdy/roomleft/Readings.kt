package io.github.faisalmahdy.roomleft

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI

const val MINUTE = 60_000L
internal const val FRESH = 15 * MINUTE
val providers = linkedMapOf(
    "claude" to "Claude", "codex" to "Codex",
    "grok" to "Grok Build", "antigravity" to "Antigravity"
)

data class Quota(val label: String, val left: Int, val resetAt: Long?, val accountWeek: Boolean = false) {
    fun active(now: Long) = resetAt == null || resetAt > now
}

data class Reading(
    val id: String, val name: String, val checkedAt: Long, val limits: List<Quota>,
    val balance: String?, val credits: Int?, val expiry: Long?,
    val plan: String? = null, val availability: String = "unknown",
    val expiries: List<Long> = emptyList(), val issue: String? = null
) {
    fun fresh(now: Long) = issue == null && now - checkedAt in -MINUTE..FRESH
    fun usesWeekly(claudeWeekly: Boolean) = id == "claude" && claudeWeekly

    // A missing or expired account week must never silently switch to a model's allowance.
    fun featured(now: Long, claudeWeekly: Boolean): Quota? {
        val active = limits.filter { it.left in 0..100 && it.active(now) }
        return if (usesWeekly(claudeWeekly)) active.firstOrNull { it.accountWeek }
        else active.minByOrNull { it.left }
    }

    fun ready(now: Long) = fresh(now) && availability in setOf("partial", "ready") &&
        limits.isNotEmpty() && limits.all { it.active(now) }
    fun resets(now: Long) = credits?.let { (it - expiries.count { at -> at <= now }).coerceAtLeast(0) }
}

object Native {
    init { System.loadLibrary("roomleft_android") }
    external fun read(id: String, report: String, nowMs: Long, offsetSecs: Int): String
}

private fun JSONObject.stringOrNull(key: String) =
    if (isNull(key)) null else optString(key).takeIf { it.isNotBlank() }?.take(90)
private fun JSONObject.positive(key: String) = optLong(key).takeIf { it > 0 }

object Store {
    private fun prefs(context: Context) =
        context.getSharedPreferences("roomleft", Context.MODE_PRIVATE)

    fun host(context: Context) = prefs(context).getString("host", "").orEmpty()
    fun error(context: Context) = prefs(context).getString("error", null)
    fun synced(context: Context) = prefs(context).getLong("synced", 0)
    private fun appearance(context: Context) = context.getSharedPreferences("appearance", Context.MODE_PRIVATE)

    internal fun widgetAppearance(context: Context): WidgetAppearance {
        val prefs = appearance(context)
        val saved = prefs.getString("widgetMode", null)
        val mode = WidgetMode.entries.firstOrNull { it.name == saved } ?: WidgetMode.SYSTEM
        return WidgetAppearance(mode, prefs.getBoolean("widgetGlass", true))
    }

    internal fun setWidgetAppearance(context: Context, style: WidgetAppearance) {
        // A launcher may also call this while adding a widget with the default settings.
        appearance(context).edit().putString("widgetMode", style.mode.name)
            .putBoolean("widgetGlass", style.glass).apply()
        RoomWidget.refresh(context)
    }

    fun claudeWeekly(context: Context) = appearance(context).getBoolean("claudeWeekly", true)
    fun setClaudeWeekly(context: Context, enabled: Boolean) {
        if (claudeWeekly(context) == enabled) return
        appearance(context).edit().putBoolean("claudeWeekly", enabled).apply()
        RoomWidget.refresh(context)
    }
    fun automatic(context: Context) = prefs(context).getBoolean("automatic", true)
    fun setAutomatic(context: Context, on: Boolean) {
        prefs(context).edit().putBoolean("automatic", on).apply()
        SyncJob.schedule(context)
    }

    // Accept only the origin of a Tailscale Serve HTTPS endpoint. No paths, credentials or redirects.
    fun normalize(value: String): String? = runCatching {
        val input = value.trim().lowercase().removePrefix("https://").removeSuffix("/")
        val url = URI("https://$input")
        val name = url.host ?: return null
        if (!name.endsWith(".ts.net") || name.split('.').size < 4 || name.length > 253 ||
            url.rawAuthority != input || url.rawUserInfo != null || input.endsWith(':') ||
            url.port !in 1..65535 && url.port != -1) return null
        name + ":" + if (url.port == -1) 8443 else url.port
    }.getOrNull()

    fun connect(context: Context, host: String) {
        require(host.isEmpty() || normalize(host) == host)
        if (host != host(context)) {
            prefs(context).edit().clear().putString("host", host).apply()
            RoomWidget.refresh(context)
        }
        SyncJob.schedule(context)
    }

    fun load(context: Context): List<Reading> {
        val saved = prefs(context)
        val error = error(context)
        return providers.mapNotNull { (id, name) ->
            val json = saved.getString(id, null) ?: return@mapNotNull null
            runCatching {
                val row = JSONObject(json)
                val limits = row.optJSONArray("limits") ?: JSONArray()
                val quotas = buildList {
                    for (i in 0 until limits.length()) {
                        val q = limits.getJSONObject(i)
                        val left = q.optInt("left", -1)
                        if (left !in 0..100) continue
                        val label = q.getString("label").take(60)
                        // Before 0.1.2 the native reader saved scope and label, but no window kind.
                        val week = q.optString("scope") == "account" && if (q.has("kind"))
                            q.optString("kind") == "weekly"
                        else label == "Weekly" || label == "Weekly · All models"
                        add(Quota(label, left, q.positive("resetAt"), week))
                    }
                }
                val dates = row.optJSONArray("expiries") ?: JSONArray()
                val expiries = List(dates.length()) { dates.getLong(it) }.sorted()
                Reading(id, name, row.optLong("checkedAt"), quotas, row.stringOrNull("balance"),
                    row.optInt("credits", -1).takeIf { it >= 0 }, row.positive("expiry"),
                    row.stringOrNull("plan"), row.optString("availability", "unknown"),
                    expiries, row.stringOrNull("error") ?: error)
            }.getOrNull()
        }
    }

    // Only normalized, displayable values leave the reader. Never persist provider payloads.
    internal fun decode(body: String, now: Long, read: (String, String, Long, Int) -> String): Map<String, JSONObject> {
        val packet = JSONObject(body)
        require(packet.getInt("version") == 1)
        val data = packet.getJSONObject("providers")
        val rows = linkedMapOf<String, JSONObject>()
        for (id in providers.keys) {
            val entry = data.optJSONObject(id) ?: continue
            val issue = entry.stringOrNull("error")
            if (issue != null) {
                val known = setOf("pending", "missing", "signed_out", "spent", "timeout", "failed")
                rows[id] = JSONObject().put("error", if (issue in known) issue else "failed")
                continue
            }
            rows[id] = runCatching {
                val at = entry.getLong("checkedAt")
                val offset = entry.getInt("offsetSecs")
                require(at in 1..(now + MINUTE) && offset in -64800..64800)
                val decoded = JSONObject(read(id, entry.getJSONObject("report").toString(), at, offset))
                require(decoded.has("error") || (decoded.getString("id") == id && decoded.getLong("checkedAt") == at))
                decoded
            }.getOrElse { JSONObject().put("error", "unreadable") }
        }
        require(rows.isNotEmpty())
        return rows
    }

    internal fun finish(context: Context, target: String, rows: Map<String, JSONObject>?, issue: String?) {
        if (target != host(context) || target.isBlank()) return
        val saved = prefs(context)
        val edit = saved.edit().putString("error", issue)
        if (rows != null) {
            edit.putLong("synced", System.currentTimeMillis())
            for (id in providers.keys) {
                val next = rows[id]
                if (next == null) {
                    edit.remove(id)
                    continue
                }
                val error = next.stringOrNull("error")
                // A signed-out or removed account must not keep the previous account's data.
                val old = saved.getString(id, null)
                val result = if (error != null && error !in setOf("signed_out", "missing") && old != null)
                    runCatching { JSONObject(old).put("error", error) }.getOrDefault(next) else next
                edit.putString(id, result.toString())
            }
        }
        edit.apply()
        RoomWidget.refresh(context)
    }
}
