package io.github.faisalmahdy.roomleft

import android.app.ActivityManager
import android.content.Context
import android.os.Environment
import android.os.StatFs
import android.util.JsonReader
import android.util.JsonToken
import org.json.JSONArray
import org.json.JSONObject
import java.io.StringReader

private const val MAX_BYTES = (1L shl 53) - 1
internal const val LIVE_FOR = 45_000L

/** Filesystems can reserve some free space that is unavailable to the user. */
internal data class Capacity(val total: Long, val available: Long, val free: Long = available) {
    init { require(total in 1..MAX_BYTES && free in 0..total && available in 0..free) }
    val used get() = total - free
    // Match the desktop Devices view. Disk space gets an earlier warning than RAM.
    val critical get() = available * 100 <= total * 5
    fun low(disk: Boolean) = available * 100 <= total * (if (disk) 15 else 10)
    val availablePercent get() = when (available) {
        0L -> 0
        total -> 100
        else -> ((available * 100 + total / 2) / total).toInt().coerceIn(1, 99)
    }
}

internal data class Disk(val name: String, val format: String, val space: Capacity, val removable: Boolean)
/** [cpu] is one busy percentage for the whole computer. A phone cannot read its own. */
internal data class DeviceSample(
    val at: Long, val memory: Capacity?, val disks: List<Disk>, val swap: Capacity? = null,
    val cpu: Double? = null
)

internal fun phoneSample(context: Context): DeviceSample {
    val ram = runCatching {
        val info = ActivityManager.MemoryInfo()
        context.getSystemService(ActivityManager::class.java).getMemoryInfo(info)
        Capacity(info.totalMem, info.availMem)
    }.getOrNull()
    val storage = runCatching {
        val fs = StatFs(Environment.getDataDirectory().absolutePath)
        Disk("Internal", "Storage", Capacity(fs.totalBytes, fs.availableBytes, fs.freeBytes), false)
    }.getOrNull()
    return DeviceSample(System.currentTimeMillis(), ram, listOfNotNull(storage))
}

// Construct the wire body from counters only. Never serialize a device, path or timestamp.
internal fun phoneReport(sample: DeviceSample): ByteArray? {
    val ram = sample.memory ?: return null
    val storage = sample.disks.singleOrNull()?.space ?: return null
    fun counters(value: Capacity) = JSONObject().put("total", value.total).put("available", value.available)
    val disk = counters(storage).put("name", "Internal").put("format", "Storage").put("removable", false)
    if (storage.free != storage.available) disk.put("free", storage.free)
    return JSONObject().put("version", 1).put("memory", counters(ram)).put("disks", JSONArray().put(disk))
        .toString().toByteArray().also { require(it.size < 16 * 1024) }
}

internal enum class DeviceStatus(val label: String) {
    LIVE("Live"), STALE("Stale"), OFFLINE("Offline"), AWAITING("Awaiting")
}

internal data class Device(
    val id: String, val name: String, val os: String, val online: Boolean, val lastSeen: Long?,
    val sample: DeviceSample?
) {
    fun status(serverTime: Long) = when {
        !online -> DeviceStatus.OFFLINE
        sample == null -> DeviceStatus.AWAITING
        serverTime - sample.at !in 0..LIVE_FOR -> DeviceStatus.STALE
        else -> DeviceStatus.LIVE
    }
}

internal data class Devices(val generatedAt: Long, val selfId: String, val devices: List<Device>,
                            val viewerName: String? = null)

// Match the server's limits, including its generic mount names. Use a streaming reader
// so hostile nesting, implicit string/number conversions and oversized lists can't
// create an unbounded object graph or slip arbitrary text onto the screen.
private val nodeId = Regex("[A-Za-z0-9_-]{1,64}")
private val machine = Regex("[a-z0-9-]{1,63}")
private val platform = Regex("[A-Za-z0-9_-]{1,20}")
private val diskName = Regex("[A-Z]:|/|/home|/data|/srv|/var|Internal|Storage|Disk|(?:Disk|Volume|Storage|Removable) [1-9][0-9]?")
private val diskFormat = Regex("[a-zA-Z0-9_.+-]{1,16}")

private fun JsonReader.label(allowed: Regex): String {
    require(peek() == JsonToken.STRING)
    return nextString().also { require(allowed.matches(it)) }
}

private fun JsonReader.number(): Long {
    require(peek() == JsonToken.NUMBER)
    return nextString().toLong()
}

private fun JsonReader.timestamp() = number().also { require(it in 1..MAX_BYTES) }

private fun JsonReader.percent(): Double {
    require(peek() == JsonToken.NUMBER)
    return nextDouble().also { require(it in 0.0..100.0) }
}

private inline fun <T> JsonReader.optional(value: () -> T): T? =
    if (peek() == JsonToken.NULL) { nextNull(); null } else value()

private inline fun JsonReader.fields(read: (String) -> Unit) {
    beginObject()
    val keys = mutableSetOf<String>()
    while (hasNext()) {
        val key = nextName()
        require(keys.size < 16 && keys.add(key))
        read(key)
    }
    endObject()
}

private inline fun <T> JsonReader.items(max: Int, read: () -> T): List<T> {
    val entries = mutableListOf<T>()
    beginArray()
    while (hasNext()) {
        require(entries.size < max)
        entries.add(read())
    }
    endArray()
    return entries
}

private fun JsonReader.memory(): Capacity {
    var total = 0L
    var available = -1L
    fields {
        when (it) {
            "total" -> total = number()
            "available" -> available = number()
            else -> skipValue()
        }
    }
    return Capacity(total, available)
}

private fun JsonReader.disk(): Disk {
    var name: String? = null
    var format: String? = null
    var total = 0L
    var available = -1L
    var free: Long? = null
    var removable: Boolean? = null
    fields {
        when (it) {
            "name" -> name = label(diskName)
            "format" -> format = label(diskFormat)
            "total" -> total = number()
            "available" -> available = number()
            "free" -> free = number()
            "removable" -> removable = nextBoolean()
            else -> skipValue()
        }
    }
    return Disk(requireNotNull(name), requireNotNull(format),
        Capacity(total, available, free ?: available), requireNotNull(removable))
}

private fun JsonReader.sample(): DeviceSample {
    var at = 0L
    var memory: Capacity? = null
    var swap: Capacity? = null
    var cpu: Double? = null
    var disks: List<Disk>? = null
    fields {
        when (it) {
            "at" -> at = timestamp()
            "memory" -> memory = optional { memory() }
            "swap" -> swap = optional { memory() }
            "cpu" -> cpu = optional { percent() }
            "disks" -> disks = items(32) { disk() }
            else -> skipValue()
        }
    }
    val volumes = requireNotNull(disks)
    require(at > 0 && (memory != null || volumes.isNotEmpty()))
    require(volumes.distinctBy { it.name }.size == volumes.size)
    return DeviceSample(at, memory, volumes, swap, cpu)
}

private fun JsonReader.device(): Device {
    var id: String? = null
    var name: String? = null
    var os: String? = null
    var online: Boolean? = null
    var lastSeen: Long? = null
    var sample: DeviceSample? = null
    fields {
        when (it) {
            "id" -> id = label(nodeId)
            "name" -> name = label(machine)
            "os" -> os = label(platform)
            "online" -> online = nextBoolean()
            "lastSeen" -> lastSeen = optional { timestamp() }
            "sample" -> sample = optional { sample() }
            else -> skipValue()
        }
    }
    return Device(requireNotNull(id), requireNotNull(name), requireNotNull(os),
        requireNotNull(online), lastSeen, sample)
}

internal fun decodeDevices(body: String): Devices = JsonReader(StringReader(body)).use { json ->
    var version = 0L
    var at = 0L
    var host: String? = null
    var viewer: String? = null
    var devices: List<Device>? = null
    json.fields {
        when (it) {
            "version" -> version = json.number()
            "generatedAt" -> at = json.timestamp()
            "selfId" -> host = json.label(nodeId)
            "viewerId" -> viewer = json.label(nodeId)
            "devices" -> devices = json.items(128) { json.device() }
            else -> json.skipValue()
        }
    }
    require(json.peek() == JsonToken.END_DOCUMENT && version == 1L && at > 0)
    val rows = requireNotNull(devices)
    val server = requireNotNull(host)
    val caller = requireNotNull(viewer)
    val ids = rows.map { it.id }.toSet()
    require(server != caller && server in ids && caller in ids && ids.size == rows.size)
    Devices(at, server, rows.filterNot { it.id == caller }
        .sortedWith(compareBy({ it.id != server }, { !it.online }, { it.name })),
        viewerName = rows.first { it.id == caller }.name)
}
