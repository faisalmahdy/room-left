package io.github.faisalmahdy.roomleft

import android.content.Context
import android.os.SystemClock
import org.json.JSONArray
import org.json.JSONObject

/** A null online flag means the last check could not confirm this device. */
internal data class WidgetPeer(
    val id: String, val name: String, val online: Boolean? = null, val at: Long? = null,
    val memory: Capacity? = null, val disk: Disk? = null, val os: String = "",
    val cpu: Double? = null
)

/** Persist only chosen peers, in widget order. Store.connect clears this private
 * preference with the connection. The host check also rejects late callbacks. */
internal object WidgetDevices {
    const val LIMIT = 128
    private const val KEY = "widgetPeers"
    private const val DAY = 24 * 60 * MINUTE
    private data class Snapshot(val checkedAt: Long = 0, val peers: List<WidgetPeer> = emptyList())

    @Synchronized
    fun selected(context: Context, now: Long = System.currentTimeMillis()): List<WidgetPeer> =
        load(context, now).peers

    @Synchronized
    fun select(context: Context, host: String, feed: Devices?, receivedAt: Long, ids: List<String>) {
        if (host != Store.capacityHost(context)) return
        val saved = load(context)
        val old = saved.peers.associateBy { it.id }
        val known = feed?.devices.orEmpty().associateBy { it.id }
        // An offline picker can remove or reorder choices but cannot invent new ones.
        val chosen = ids.distinct().mapNotNull { id ->
            old[id] ?: known[id]?.let { WidgetPeer(it.id, it.name, os = it.os) }
        }.take(LIMIT)
        val selection = saved.copy(peers = chosen)
        val next = if (feed == null) selection else selection.merge(feed, receivedAt)
        save(context, host, next)
    }

    @Synchronized
    fun record(context: Context, host: String, feed: Devices?, receivedAt: Long) {
        if (host != Store.capacityHost(context)) return
        val saved = load(context)
        if (saved.peers.isEmpty()) return
        val next = saved.merge(feed, receivedAt)
        if (next != saved) save(context, host, next)
    }

    @Synchronized
    fun clear(context: Context) {
        Store.prefs(context).edit().remove(KEY).apply()
    }

    @Synchronized
    fun clearReadings(context: Context) {
        val host = Store.capacityHost(context) ?: return clear(context)
        val choices = load(context).peers.map { WidgetPeer(it.id, it.name, os = it.os) }
        if (choices.isNotEmpty()) save(context, host, Snapshot(peers = choices))
    }

    private fun Snapshot.merge(feed: Devices?, receivedAt: Long): Snapshot {
        // Correct server clock skew and account for time spent in the picker.
        val elapsed = SystemClock.elapsedRealtime()
        if (receivedAt !in 0..elapsed) return this
        val now = System.currentTimeMillis()
        val checked = now - (elapsed - receivedAt)
        if (checked < checkedAt || now - checked >= DAY) return this
        val reports = feed?.devices.orEmpty().associateBy { it.id }
        return Snapshot(checked, peers.map { previous ->
            // A failed fetch may show a dated reading. A successful list without
            // this peer must discard the old report, even if a name is reused.
            if (feed == null) return@map previous.copy(online = null)
            val device = reports[previous.id] ?: return@map WidgetPeer(previous.id, previous.name, os = previous.os)
            val sample = device.sample
            val empty = WidgetPeer(device.id, device.name, device.online, os = device.os)
            if (sample == null || sample.at !in 1..feed.generatedAt) return@map empty
            val at = checked - (feed.generatedAt - sample.at)
            if (at <= 0 || now - at >= DAY) return@map empty
            val disk = sample.disks.minByOrNull { it.space.available.toDouble() / it.space.total }
            empty.copy(at = at, memory = sample.memory, disk = disk, cpu = sample.cpu)
        })
    }

    private fun Capacity.json() = JSONObject().put("total", total)
        .put("available", available).put("free", free)

    private fun JSONObject.capacity() =
        Capacity(getLong("total"), getLong("available"), getLong("free"))

    private fun save(context: Context, host: String, snapshot: Snapshot) {
        if (host != Store.capacityHost(context)) return
        if (snapshot.peers.isEmpty()) return clear(context)
        val rows = JSONArray()
        for (peer in snapshot.peers) {
            val row = JSONObject().put("id", peer.id).put("name", peer.name).put("os", peer.os)
                .put("online", peer.online).put("at", peer.at).put("ram", peer.memory?.json())
                .put("cpu", peer.cpu)
            peer.disk?.let { disk ->
                row.put("disk", disk.space.json().put("name", disk.name)
                    .put("format", disk.format).put("removable", disk.removable))
            }
            rows.put(row)
        }
        val data = JSONObject().put("host", host).put("checkedAt", snapshot.checkedAt).put("peers", rows)
        Store.prefs(context).edit().putString(KEY, data.toString()).apply()
    }

    private fun load(context: Context, now: Long = System.currentTimeMillis()): Snapshot {
        val host = Store.capacityHost(context) ?: return Snapshot()
        val raw = Store.prefs(context).getString(KEY, null) ?: return Snapshot()
        var expired = false
        val snapshot = runCatching {
            val data = JSONObject(raw)
            if (data.getString("host") != host) return Snapshot()
            val rows = data.getJSONArray("peers")
            require(rows.length() <= LIMIT)
            val checked = data.getLong("checkedAt")
            val valid = checked in 1..now && now - checked < DAY
            val peers = List(rows.length()) { i ->
                val row = rows.getJSONObject(i)
                // Android 0.3.4 saved no OS. The next manual check fills it in.
                val choice = WidgetPeer(row.getString("id"), row.getString("name"), os = row.optString("os"))
                val at = row.optLong("at")
                if (!valid || at !in 1..checked || now - at >= DAY) {
                    if (row.has("at") || !valid && row.has("online")) expired = true
                    if (!valid) choice else choice.copy(online = row.opt("online") as? Boolean)
                } else {
                    val disk = row.optJSONObject("disk")?.let {
                        Disk(it.getString("name"), it.getString("format"), it.capacity(), it.getBoolean("removable"))
                    }
                    choice.copy(online = row.opt("online") as? Boolean, at = at,
                        memory = row.optJSONObject("ram")?.capacity(), disk = disk,
                        cpu = row.optDouble("cpu").takeIf { it in 0.0..100.0 })
                }
            }
            Snapshot(if (valid) checked else 0, peers)
        }.getOrElse { return Snapshot() }
        // Prune on access without adding a background job or alarm.
        if (expired) save(context, host, snapshot)
        return snapshot
    }
}
