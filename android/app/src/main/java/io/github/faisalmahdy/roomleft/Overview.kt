package io.github.faisalmahdy.roomleft

import android.content.Context
import android.text.format.DateFormat
import java.time.ZoneId

/** One set of facts and attention rules for the phone and the combined widget. */
internal data class OverviewAI(
    val id: String, val name: String, val value: String, val reset: String,
    val percent: Int? = null, val stale: Boolean = false, val low: Boolean = false
)
internal data class OverviewDevice(
    val id: String?, val name: String, val icon: String, val color: String,
    val ram: Capacity?, val disk: Capacity?, val state: String? = null,
    val lowRam: Boolean = false, val lowDisk: Boolean = false
)
internal data class OverviewAlert(val id: String?, val value: String, val label: String)
internal data class Overview(
    val ai: List<OverviewAI>, val devices: List<OverviewDevice>,
    val lowAI: OverviewAlert? = null, val lowDevice: OverviewAlert? = null,
    val reminder: OverviewAlert? = null, val stamp: String = "",
    val nextChange: Long? = null
)

private const val NEAR_RESET = 60 * MINUTE

private fun Reading.overviewName(rows: List<Reading>, weekly: Boolean): String {
    val provider = providerOf(id)
    val base = if (provider == "grok") "Grok" else providers[provider] ?: name
    val title = when {
        nickname != null && rows.none { it.id != id && providerOf(it.id) == provider && it.nickname == nickname } ->
            "$base $nickname"
        accountNumber != null -> name
        else -> base
    }
    return if (usesWeekly(weekly)) "$title · Weekly" else title
}

/** An inexact widget alarm can be delayed. A clock time remains truthful even then. */
private fun resetTime(at: Long, now: Long, widget: Boolean): String = when {
    !widget -> remaining(at, now)
    Subscriptions.today(at) == Subscriptions.today(now) -> DateFormat.format("HH:mm", at).toString()
    at - now <= 24 * 60 * MINUTE -> DateFormat.format("EEE HH:mm", at).toString()
    else -> DateFormat.format("MMM d", at).toString()
}

internal fun Context.overview(
    now: Long, readings: List<Reading> = Store.load(this), balance: Higgsfield? = Store.higgsfield(this),
    phone: DeviceSample? = PhoneWidget.saved(this), peers: List<WidgetPeer> = WidgetDevices.selected(this, now),
    widget: Boolean = false
): Overview {
    val weekly = Store.claudeWeekly(this)
    var next: Long? = null
    fun change(at: Long) {
        if (at > now && at < (next ?: Long.MAX_VALUE)) next = at
    }
    var lowAI: OverviewAlert? = null
    var lowest = 10
    data class Reset(val at: Long, val id: String, val title: String, val quota: Quota, val featured: Boolean)
    val resets = mutableListOf<Reset>()
    val ai = readings.mapTo(mutableListOf()) { reading ->
        val name = reading.overviewName(readings, weekly)
        val plan = Subscriptions.next(this, reading.id, now)
        val quota = reading.featured(now, weekly)
        val state = when {
            plan != null && plan.days < 0 -> "Ended"
            !reading.fresh(now) -> if (reading.checkedAt > 0) "Saved" else "No report"
            reading.availability !in setOf("ready", "partial", "blocked") -> "Unknown"
            reading.limits.any { !it.active(now) } -> "Reset due"
            quota == null -> "No report"
            else -> null
        }
        if (reading.fresh(now)) change(reading.checkedAt + FRESH + 1)
        val low = state == null && quota != null && quota.left < 10
        if (low && quota.left < lowest) {
            lowest = quota.left
            val title = if (quota.account) name else "$name ${quota.label}"
            lowAI = OverviewAlert(reading.id, quota.percentText(), "$title left")
        }
        // A session can roll over before the limiting weekly allowance. Only
        // suggest a usable window, never a model sublimit or a duplicate low.
        for (window in reading.limits) {
            val at = window.resetAt ?: continue
            change(at)
            if (state != null || reading.availability != "ready" || window.reached ||
                window.left !in 0..100 || (!window.account && !window.pool) ||
                (reading.usesWeekly(weekly) && !window.accountWeek)) continue
            change(at - NEAR_RESET)
            if (at - now !in 1..NEAR_RESET) continue
            val title = if (quota == window && window.account) name else "$name ${window.label}"
            resets += Reset(at, reading.id, title, window, quota == window)
        }
        OverviewAI(reading.id, name, quota?.percentText() ?: "—",
            state ?: quota?.resetAt?.let { resetTime(it, now, widget) } ?: "—",
            quota?.left, state != null, low)
    }
    val reminder = resets.filterNot { it.id == lowAI?.id && it.featured }.minByOrNull { it.at }?.let {
        val time = if (widget) "Resets ${DateFormat.format("HH:mm", it.at)}" else "Resets in ${remaining(it.at, now)}"
        val value = it.quota.percentText()
        OverviewAlert(it.id, value, "${it.title} · $value left · $time")
    }
    if (balance != null) {
        val date = Subscriptions.next(this, HIGGSFIELD, now)
        val fresh = balance.fresh(now)
        if (fresh) change(balance.checkedAt + FRESH + 1)
        ai += OverviewAI(HIGGSFIELD, "Higgsfield", balance.credits?.let { "${creditAmount(it)} cr" } ?: "—",
            if (fresh) date?.caption ?: "—" else "Saved", stale = !fresh)
    }
    if (ai.isNotEmpty()) change(Subscriptions.today(now).plusDays(1).atStartOfDay(ZoneId.systemDefault())
        .toInstant().toEpochMilli())

    var lowDevice: OverviewAlert? = null
    var tightest = 1.0
    fun device(id: String?, original: String, os: String, at: Long?, online: Boolean?,
               ram: Capacity?, disk: Disk?): OverviewDevice {
        val style = DeviceStyles.get(this, id)
        val name = style.alias.ifBlank { original }
        val state = when {
            online == false -> "Offline"
            at == null -> if (id == null) "Tap refresh" else "No report"
            online == null || now - at !in 0..LIVE_FOR -> "Saved"
            else -> null
        }
        if (state == null && at != null) change(at + LIVE_FOR + 1)
        if (id != null && at != null) change(at + 24 * 60 * MINUTE)
        fun check(value: Capacity?, resource: String): Boolean {
            if (state != null || value == null || value.available * 5 >= value.total) return false
            val fraction = value.available.toDouble() / value.total
            if (fraction < tightest) {
                tightest = fraction
                val text = when {
                    value.available > 0 && value.available * 100 < value.total -> "<1%"
                    value.availablePercent == 20 -> "<20%"
                    else -> "${value.availablePercent}%"
                }
                lowDevice = OverviewAlert(id, text, "$name $resource free")
            }
            return true
        }
        return OverviewDevice(id, name, style.icon.ifBlank { DeviceSymbols.automatic(os) }, style.color,
            ram, disk?.space, state, check(ram, "RAM"), check(disk?.space, "disk"))
    }
    val devices = buildList {
        add(device(null, "This phone", "android", phone?.at, true, phone?.memory, phone?.disks?.singleOrNull()))
        for (peer in peers) add(device(peer.id, peer.name, peer.os, peer.at, peer.online, peer.memory, peer.disk))
    }
    val stamp = Store.synced(this).takeIf { it > 0 }?.let { "AI · ${shortTime(it)}" }.orEmpty()
    return Overview(ai, devices, lowAI, lowDevice, reminder, stamp, next)
}
