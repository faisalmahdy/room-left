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

private const val MAX_EXTRA_ACCOUNTS = 4
private val extraAccount = Regex("(?:${providers.keys.joinToString("|")})-[a-z0-9][a-z0-9_-]{0,31}")
internal fun providerOf(id: String) = if (extraAccount.matches(id)) id.substringBefore('-') else id

// Keep the original preference keys and provider order. Extra slots have a stable
// identity even when two labels match, a label changes or a check fails.
private fun accountKeys(keys: Set<String>) = buildList {
    // Reserve every base provider even if a malformed feed exceeds the shared cap.
    val extras = keys.filter(extraAccount::matches).sorted().take(MAX_EXTRA_ACCOUNTS)
    for (id in providers.keys) {
        if (id in keys) add(id)
        addAll(extras.filter { providerOf(it) == id })
    }
}

// A server nickname is the only account metadata retained. No arbitrary strings,
// email addresses, paths, controls, bidirectional overrides or nested objects.
private fun JSONObject.nickname(): String? = (opt("label") as? String)?.trim()?.takeIf { s ->
    s.codePointCount(0, s.length) in 1..24 &&
        s.codePoints().allMatch { Character.isLetterOrDigit(it) || (it < 128 && it.toChar() in " -_.()") } &&
        s.codePoints().anyMatch { Character.isLetterOrDigit(it) }
}

data class Spend(val label: String, val value: String, val lines: List<String>, val notable: Boolean)
data class Sample(val at: Long, val left: Int)
data class Quota(
    val label: String, val left: Int, val resetAt: Long?, val accountWeek: Boolean = false,
    val id: String = label, val startAt: Long? = null, val pace: String? = null,
    val tick: Double? = null, val budget: String? = null, val reached: Boolean = left == 0,
    val history: List<Sample> = emptyList(), val account: Boolean = accountWeek, val pool: Boolean = false
) {
    fun percentText() = if (left == 0 && !reached) "<1%" else "$left%"
    fun active(now: Long) = resetAt == null || resetAt > now
}

data class Reading(
    val id: String, val name: String, val checkedAt: Long, val limits: List<Quota>,
    val balance: String?, val credits: Int?, val expiry: Long?,
    val plan: String? = null, val availability: String = "unknown",
    val expiries: List<Long> = emptyList(), val issue: String? = null,
    val accountNumber: Int? = null, val nickname: String? = null,
    val blockedUntil: Long? = null, val spend: List<Spend> = emptyList()
) {
    fun fresh(now: Long) = issue == null && now - checkedAt in -MINUTE..FRESH
    fun usesWeekly(claudeWeekly: Boolean) = claudeWeekly && providerOf(id) == "claude"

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
    external fun forecast(samples: String, startMs: Long, endMs: Long, nowMs: Long, offsetSecs: Int): String
    external fun read(id: String, report: String, nowMs: Long, offsetSecs: Int): String
}

private fun JSONObject.stringOrNull(key: String) =
    if (isNull(key)) null else optString(key).takeIf { it.isNotBlank() }?.take(90)
private fun JSONObject.positive(key: String) = optLong(key).takeIf { it > 0 }

object Store {
    internal fun prefs(context: Context) =
        context.getSharedPreferences("roomleft", Context.MODE_PRIVATE)

    fun host(context: Context) = prefs(context).getString("host", "").orEmpty()
    fun error(context: Context) = prefs(context).getString("error", null)
    fun serverVersion(context: Context) = prefs(context).getString("serverVersion", null)
    internal fun serverAutomatic(context: Context): Boolean? = prefs(context).let {
        if (it.contains("serverAuto")) it.getBoolean("serverAuto", false) else null
    }
    fun synced(context: Context) = prefs(context).getLong("synced", 0)
    internal fun higgsfield(context: Context): Higgsfield? {
        val saved = prefs(context).getString(HIGGSFIELD, null) ?: return null
        return runCatching {
            val row = JSONObject(saved)
            Higgsfield(row.optDouble("credits").takeIf { it.isFinite() && it >= 0 },
                row.stringOrNull("plan"), row.optLong("checkedAt"), row.stringOrNull("error") ?: error(context))
        }.getOrNull()
    }
    private fun appearance(context: Context) = context.getSharedPreferences("appearance", Context.MODE_PRIVATE)

    internal fun widgetAppearance(context: Context): WidgetAppearance {
        val prefs = appearance(context)
        val saved = prefs.getString("widgetMode", null)
        val mode = WidgetMode.entries.firstOrNull { it.name == saved } ?: WidgetMode.SYSTEM
        val design = prefs.getString("widgetDesign", null)
        return WidgetAppearance(mode, prefs.getBoolean("widgetGlass", true), PaletteChoice.read(prefs),
            WidgetDesign.entries.firstOrNull { it.name == design } ?: WidgetDesign.BOARD)
    }

    internal fun setWidgetAppearance(context: Context, style: WidgetAppearance) {
        // A launcher may also call this while adding a widget with the default settings.
        appearance(context).edit().putString("widgetMode", style.mode.name)
            .putBoolean("widgetGlass", style.glass).putString("widgetDesign", style.design.name)
            .also { style.palette.write(it) }.apply()
        RoomWidget.refresh(context)
        PhoneWidget.redraw(context)
    }

    fun claudeWeekly(context: Context) = appearance(context).getBoolean("claudeWeekly", true)
    fun setClaudeWeekly(context: Context, enabled: Boolean) {
        if (claudeWeekly(context) == enabled) return
        appearance(context).edit().putBoolean("claudeWeekly", enabled).apply()
        RoomWidget.refresh(context)
    }
    // Old "automatic" only fetched a cached feed. Starting provider checks needs a new opt-in.
    fun automatic(context: Context) = prefs(context).getBoolean("autoSubscriptions", false)
    internal fun devicesAutomatic(context: Context) = prefs(context).getBoolean("devicesAutomatic", false)
    internal fun capacityHost(context: Context) = host(context).takeIf { normalize(it) == it }

    // Consent lives with the connection, so connect() clears it on disconnect or a host change.
    internal fun sharing(context: Context, target: String?) =
        target != null && target == capacityHost(context) && prefs(context).getBoolean("shareCapacity", false)

    internal fun setSharing(context: Context, target: String, enabled: Boolean) {
        if (target != capacityHost(context)) return
        prefs(context).edit().putBoolean("shareCapacity", enabled).apply()
        SyncJob.schedule(context)
    }

    internal fun setDevicesAutomatic(context: Context, on: Boolean) {
        prefs(context).edit().putBoolean("devicesAutomatic", on).apply()
        SyncJob.schedule(context)
    }

    fun setAutomatic(context: Context, on: Boolean) {
        prefs(context).edit().remove("automatic").putBoolean("autoSubscriptions", on).apply()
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
            Places.clear(context)
            prefs(context).edit().clear().putString("host", host).apply()
            PhoneWidget.redraw(context)
            RoomWidget.refresh(context)
        }
        SyncJob.schedule(context)
    }

    fun load(context: Context): List<Reading> {
        val saved = prefs(context)
        if (saved.getBoolean("devicesOnly", false)) return emptyList()
        val error = error(context)
        val keys = accountKeys(saved.all.keys)
        val accounts = keys.groupBy(::providerOf)
        return keys.mapNotNull { id ->
            val json = saved.getString(id, null) ?: return@mapNotNull null
            runCatching {
                val row = JSONObject(json)
                val provider = providerOf(id)
                val label = row.nickname()
                val siblings = accounts.getValue(provider)
                val number = if (siblings.size > 1) siblings.indexOf(id) + 1 else null
                val name = buildString {
                    append(providers.getValue(provider))
                    if (number != null) append(" $number")
                    if (label != null) append(" · $label")
                }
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
                        add(Quota(label, left, q.positive("resetAt"), week,
                            q.stringOrNull("id") ?: label, q.positive("startAt"), q.stringOrNull("pace"),
                            q.optDouble("tick").takeIf { it in 0.0..100.0 }, q.stringOrNull("budget"),
                            q.optBoolean("reached", left == 0), q.samples(), q.optString("scope") == "account",
                            q.optString("scope") == "pool"))
                    }
                }
                val dates = row.optJSONArray("expiries") ?: JSONArray()
                val expiries = List(dates.length()) { dates.getLong(it) }.sorted()
                val details = row.optJSONArray("spend") ?: JSONArray()
                val spend = List(details.length()) { i ->
                    val item = details.getJSONObject(i)
                    val lines = item.optJSONArray("lines") ?: JSONArray()
                    Spend(item.getString("label"), item.getString("value"),
                        List(lines.length()) { lines.getString(it) }, item.optBoolean("notable"))
                }
                Reading(id, name, row.optLong("checkedAt"), quotas, row.stringOrNull("balance"),
                    row.optInt("credits", -1).takeIf { it >= 0 }, row.positive("expiry"),
                    row.stringOrNull("plan"), row.optString("availability", "unknown"),
                    expiries, row.stringOrNull("error") ?: error, number, label,
                    row.positive("blockedUntil"), spend)
            }.getOrNull()
        }
    }

    // Only normalized, displayable values leave the reader. Never persist provider payloads.
    internal fun decode(body: String, now: Long, version: (String?) -> Unit = {},
                        read: (String, String, Long, Int) -> String): Map<String, JSONObject> {
        val packet = JSONObject(body)
        require(packet.getInt("version") == 1)
        val data = packet.getJSONObject("providers")
        val rows = linkedMapOf<String, JSONObject>()
        for (id in accountKeys(data.keys().asSequence().toSet())) {
            val entry = data.optJSONObject(id) ?: continue
            val provider = providerOf(id)
            val issue = entry.stringOrNull("error")
            val row = if (issue != null) {
                val known = setOf("pending", "missing", "signed_out", "spent", "timeout", "failed")
                JSONObject().put("error", if (issue in known) issue else "failed")
            } else runCatching {
                val at = entry.getLong("checkedAt")
                val offset = entry.getInt("offsetSecs")
                require(at in 1..(now + MINUTE) && offset in -64800..64800)
                val decoded = JSONObject(read(provider, entry.getJSONObject("report").toString(), at, offset))
                require(decoded.has("error") ||
                    (decoded.getString("id") == provider && decoded.getLong("checkedAt") == at))
                decoded
            }.getOrElse { JSONObject().put("error", "unreadable") }
            entry.nickname()?.let { row.put("label", it) }
            rows[id] = row.put("id", id)
        }
        // A credit balance has no usage windows or account readiness.
        if (data.has(HIGGSFIELD)) rows[HIGGSFIELD] = decodeHiggsfield(data.optJSONObject(HIGGSFIELD), now)
        val server = packet.optString("serverVersion").takeIf { it.matches(Regex("""[0-9]{1,4}(\.[0-9]{1,4}){2}""")) }
        // A server explicitly configured with no AI providers sends an empty, versioned feed.
        require(rows.isNotEmpty() || data.length() == 0 && server != null)
        version(server)
        return rows
    }

    internal fun finish(context: Context, target: String, rows: Map<String, JSONObject>?,
                        issue: String?, version: String? = null, serverAuto: Boolean? = null,
                        subscriptions: JSONObject? = null) {
        if (target != host(context) || target.isBlank()) return
        val saved = prefs(context)
        val edit = saved.edit().putString("error", issue)
        if (rows != null) {
            Subscriptions.reconcile(saved, edit, rows.keys, subscriptions)
            if (serverAuto == null) edit.remove("serverAuto") else edit.putBoolean("serverAuto", serverAuto)
            edit.putLong("synced", System.currentTimeMillis()).putString("serverVersion", version)
                .putBoolean("devicesOnly", rows.isEmpty())
            val balance = rows[HIGGSFIELD]
            if (balance == null) edit.remove(HIGGSFIELD)
            else {
                val issueCode = balance.stringOrNull("error")
                val previous = if (issueCode in setOf("failed", "timeout", "pending", "unreadable"))
                    saved.getString(HIGGSFIELD, null)?.let { runCatching { JSONObject(it) }.getOrNull() }
                else null
                edit.putString(HIGGSFIELD, (previous?.put("error", issueCode) ?: balance).toString())
            }
        }
        // Pausing all provider checks hides saved quotas without pruning history or notes.
        if (!rows.isNullOrEmpty()) {
            val keys = accountKeys(rows.keys)
            for (id in saved.all.keys) {
                if (providerOf(id) in providers && id !in keys) edit.remove(id)
            }
            for (id in keys) {
                val next = rows.getValue(id)
                val error = next.stringOrNull("error")
                // Keep a transient failure's last reading only within the same slot and label.
                val old = saved.getString(id, null)?.let { runCatching { JSONObject(it) }.getOrNull() }
                    ?.takeIf { it.nickname() == next.nickname() }
                val result = when (error) {
                    null -> next.also { it.recordHistory(old) }
                    "signed_out", "missing" -> next
                    else -> old?.put("error", error) ?: next
                }
                edit.putString(id, result.toString())
            }
        }
        edit.apply()
        if (!rows.isNullOrEmpty()) Places.settle(context, load(context))
        RoomWidget.refresh(context)
    }
}
