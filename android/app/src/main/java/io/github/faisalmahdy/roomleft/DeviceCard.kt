package io.github.faisalmahdy.roomleft

import android.content.Context
import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Paint
import android.provider.Settings
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.Toast
import java.util.Locale

private val Context.stackLabels get() = resources.configuration.run { screenWidthDp / fontScale < 300 }

internal fun Context.devicesLink(open: () -> Unit) = row().apply {
    background = shape(palette.soft, 16)
    minimumHeight = dp(56)
    pad(14, 8)
    put(DeviceIcon(context, phone = true, monitor = true), dp(26), dp(26))
    val title = text("Devices", 16, ink, true)
    val detail = text("RAM & storage", 13, dim)
    if (stackLabels) {
        val labels = put(column(), 0, WRAP, 1f, start = 10)
        labels.put(title)
        labels.put(detail, top = 3)
    } else {
        put(title, 0, WRAP, 1f, start = 10)
        put(detail, WRAP, start = 6)
    }
    put(text("›", 24, mint), WRAP, start = 12)
    contentDescription = "Devices, RAM and storage"
    tap(open)
}

@android.annotation.SuppressLint("ViewConstructor")
private class DeviceIcon(context: Context, val phone: Boolean, val monitor: Boolean) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = context.mint
        style = Paint.Style.STROKE
        strokeWidth = 1.8f
        strokeCap = Paint.Cap.ROUND
    }

    override fun onDraw(canvas: Canvas) {
        canvas.scale(width / 28f, height / 28f)
        if (monitor) {
            canvas.drawRoundRect(2f, 4f, 26f, 20f, 2.5f, 2.5f, paint)
            canvas.drawLine(14f, 20f, 14f, 24f, paint)
            canvas.drawLine(9f, 24f, 19f, 24f, paint)
        }
        if (phone) {
            if (monitor) canvas.translate(8f, 5f)
            val end = if (monitor) 21f else 26f
            val left = if (monitor) 10f else 7f
            paint.style = Paint.Style.FILL
            paint.color = if (monitor) context.night else context.panel
            canvas.drawRoundRect(left, 2f, 28 - left, end, 2.5f, 2.5f, paint)
            paint.style = Paint.Style.STROKE
            paint.color = context.mint
            canvas.drawRoundRect(left, 2f, 28 - left, end, 2.5f, 2.5f, paint)
            canvas.drawLine(13f, end - 3f, 15f, end - 3f, paint)
        }
    }
}

private const val GIB = 1L shl 30
internal fun gib(bytes: Long): String {
    val value = bytes.toDouble() / GIB
    val number = if (bytes > 0 && value < .1) "<0.1" else String.format(Locale.getDefault(), "%.1f", value)
    return "$number GiB"
}

private enum class Metric { RAM, DISK, SWAP }

private fun Context.metric(title: String, space: Capacity, live: Boolean, kind: Metric): View {
    val box = column()
    val warning = live && kind != Metric.SWAP && space.low(disk = kind == Metric.DISK)
    val color = when {
        !live -> dim
        warning && space.critical -> coral
        warning -> low
        else -> ink
    }
    val label = text(title, 15, if (live) ink else dim, true)
    val value = text(gib(space.available) + " available", 14, color, true)
    if (stackLabels) {
        box.put(label)
        box.put(value, top = 4)
    } else {
        val line = box.put(row())
        line.put(label, 0, WRAP, 1f)
        value.maxWidth = dp((resources.configuration.screenWidthDp * .5f).toInt())
        value.gravity = Gravity.END
        line.put(value, WRAP, start = 8)
    }
    val fill = if (live && !warning) palette.healthy else color
    box.put(PaceBar(this, space.availablePercent, fill), h = dp(6), top = 7)
    val details = gib(space.used) + " used  ·  " + gib(space.total) + " total"
    box.put(text(details, 13, dim), top = 6)
    if (space.free > space.available)
        box.put(text(gib(space.free - space.available) + " reserved", 12, dim), top = 2)
    if (warning)
        box.put(text(if (kind == Metric.DISK) "Low space" else "Low memory", 13, color, true), top = 4)
    return box
}

private fun String.platformLabel() = when (lowercase()) {
    "android" -> "Android"
    "ios" -> "iOS"
    "macos", "darwin" -> "macOS"
    "linux" -> "Linux"
    "windows" -> "Windows"
    else -> this
}

private fun age(now: Long, at: Long): String {
    val elapsed = (now - at).coerceAtLeast(0)
    return when {
        elapsed < 1_000 -> "Just now"
        elapsed < MINUTE -> (elapsed / 1_000).toString() + "s ago"
        elapsed < 60 * MINUTE -> (elapsed / MINUTE).toString() + "m ago"
        elapsed < 1440 * MINUTE -> (elapsed / (60 * MINUTE)).toString() + "h ago"
        else -> (elapsed / (1440 * MINUTE)).toString() + "d ago"
    }
}

internal fun Context.remoteCard(device: Device, serverTime: Long, hub: Boolean): View {
    val status = device.status(serverTime)
    val subtitle = listOfNotNull(device.os.platformLabel(), "Server".takeIf { hub },
        device.sample?.let { age(serverTime, it.at) }).joinToString("  ·  ")
    val box = capacityCard(device.name, subtitle, status, device.sample,
        phone = device.os.lowercase() in listOf("android", "ios"))
    if (device.sample == null) {
        val message = when {
            !device.online -> "No capacity reading available."
            hub -> "The server could not read its local counters. Check the server’s drives."
            device.os == "linux" -> "Run the Room Left capacity reporter on this device."
            device.os == "iOS" -> "Open Room Left and turn on Share RAM. Check storage on the iPhone or iPad."
            else -> "Open Room Left on this device and turn on sharing with the same server."
        }
        box.put(text(message, 14, dim), top = 12)
    }
    if (!device.online && device.lastSeen != null)
        box.put(text("Last seen " + age(serverTime, device.lastSeen), 13, dim), top = 8)
    return box
}

internal fun Context.phoneCard(sample: DeviceSample): View {
    val available = sample.memory != null || sample.disks.isNotEmpty()
    val interval = resources.getQuantityString(R.plurals.capacity_phone,
        CAPACITY_INTERVAL_SECONDS, CAPACITY_INTERVAL_SECONDS)
    return capacityCard("This phone", interval,
        if (available) DeviceStatus.LIVE else null, sample, phone = true).apply {
        val tools = if (stackLabels) column() else row()
        put(tools, top = 12)
        val width = if (stackLabels) FULL else 0
        val weight = if (stackLabels) 0f else 1f
        tools.put(button("Apps") { openTool(Settings.ACTION_MANAGE_APPLICATIONS_SETTINGS) },
            width, WRAP, weight)
        tools.put(button("Storage settings") { openTool(Settings.ACTION_INTERNAL_STORAGE_SETTINGS) },
            width, WRAP, weight, start = if (stackLabels) 0 else 8, top = if (stackLabels) 8 else 0)
    }
}

private fun Context.openTool(action: String) {
    // Only local buttons supply these fixed Settings actions. Some OEMs omit them.
    try {
        startActivity(Intent(action).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        Toast.makeText(this, "Open Settings on this phone to manage apps and storage.", Toast.LENGTH_LONG).show()
    } catch (_: SecurityException) {
        Toast.makeText(this, "This phone restricts access to that setting.", Toast.LENGTH_LONG).show()
    }
}

private fun Context.capacityCard(name: String, detail: String, status: DeviceStatus?,
                                 sample: DeviceSample?, phone: Boolean): LinearLayout {
    val box = column().apply { background = shape(panel, 19, border); pad(15) }
    val header = box.put(row())
    header.put(DeviceIcon(this, phone, !phone), dp(28), dp(28))
    val identity = header.put(column(), 0, WRAP, 1f, start = 10)
    identity.put(text(name, 17, ink, true))
    identity.put(text(detail, 12, dim), top = 3)
    val color = if (status == DeviceStatus.LIVE) mint else dim
    val badge = text(status?.label ?: "Unavailable", 12, color, true).apply {
        pad(9, 5)
        background = shape((color and 0xffffff) or 0x18000000, 12)
    }
    if (stackLabels) identity.put(badge, WRAP, top = 6)
    else header.put(badge, WRAP, start = 6)
    if (sample == null) return box
    val live = status == DeviceStatus.LIVE
    box.put(sample.memory?.let { metric("RAM", it, live, Metric.RAM) }
        ?: text("RAM unavailable", 14, dim), top = 16)
    for (disk in sample.disks) {
        val label = when {
            disk.name == "Internal" && disk.format == "Storage" -> "Internal storage"
            disk.name == "/" -> "Root (/)  ·  " + disk.format
            disk.removable && !disk.name.startsWith("Removable ") -> disk.name + "  ·  " + disk.format + "  ·  Removable"
            else -> disk.name + "  ·  " + disk.format
        }
        box.put(metric(label, disk.space, live, Metric.DISK), top = 16)
    }
    if (sample.disks.isEmpty()) box.put(text("Storage unavailable", 14, dim), top = 16)
    if (sample.swap != null) box.put(metric("Swap", sample.swap, live, Metric.SWAP), top = 16)
    return box
}
