package io.github.faisalmahdy.roomleft

import android.content.Context
import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Paint
import android.provider.Settings
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import java.util.Locale

private val Context.stackLabels get() = resources.configuration.run { screenWidthDp / fontScale < 300 }

internal fun Context.devicesLink(open: () -> Unit) = row().apply {
    background = shape(palette.soft, 16)
    minimumHeight = dp(56)
    pad(14, 8)
    put(DevicesLogo(context), dp(26), dp(26))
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
private class DevicesLogo(context: Context) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = context.mint
        style = Paint.Style.STROKE
        strokeWidth = 1.8f
        strokeCap = Paint.Cap.ROUND
    }

    override fun onDraw(canvas: Canvas) {
        canvas.scale(width / 28f, height / 28f)
        canvas.drawRoundRect(2f, 4f, 26f, 20f, 2.5f, 2.5f, paint)
        canvas.drawLine(14f, 20f, 14f, 24f, paint)
        canvas.drawLine(9f, 24f, 19f, 24f, paint)
        canvas.translate(8f, 5f)
        paint.style = Paint.Style.FILL
        paint.color = context.night
        canvas.drawRoundRect(10f, 2f, 18f, 21f, 2.5f, 2.5f, paint)
        paint.style = Paint.Style.STROKE
        paint.color = context.mint
        canvas.drawRoundRect(10f, 2f, 18f, 21f, 2.5f, 2.5f, paint)
        canvas.drawLine(13f, 18f, 15f, 18f, paint)
    }
}

private const val GIB = 1L shl 30
internal fun gib(bytes: Long): String {
    val value = bytes.toDouble() / GIB
    val number = if (bytes > 0 && value < .1) "<0.1" else String.format(Locale.getDefault(), "%.1f", value)
    return "$number GiB"
}

private enum class Metric { RAM, DISK, SWAP }

internal fun DeviceSample.lowCapacity() =
    memory?.low(disk = false) == true || disks.any { it.space.low(disk = true) }

private fun Context.capacityColor(space: Capacity, live: Boolean, kind: Metric) = when {
    !live -> dim
    kind == Metric.SWAP || !space.low(disk = kind == Metric.DISK) -> ink
    space.critical -> coral
    else -> low
}

private fun Context.metric(title: String, space: Capacity, live: Boolean, kind: Metric): View {
    val box = column()
    val warning = live && kind != Metric.SWAP && space.low(disk = kind == Metric.DISK)
    val color = capacityColor(space, live, kind)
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

/** Same three-quarter dial as the desktop widget. Keep the percentage as accessible text. */
@android.annotation.SuppressLint("ViewConstructor")
private class SpaceDial(context: Context, percent: Int, private val fill: Int) : FrameLayout(context) {
    private val track = context.palette.track
    private val sweep = percent * 2.7f
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeWidth = 6f
    }

    init {
        setWillNotDraw(false)
        addView(context.text("$percent%", 17, context.ink, true).apply {
            gravity = Gravity.CENTER
        }, LayoutParams(FULL, FULL))
    }

    override fun onDraw(canvas: Canvas) {
        canvas.save()
        val scale = height / 76f
        canvas.translate((width - 84 * scale) / 2, 0f)
        canvas.scale(scale, scale)
        paint.color = track
        canvas.drawArc(4f, 4f, 80f, 80f, 135f, 270f, false, paint)
        paint.color = fill
        if (sweep > 0) canvas.drawArc(4f, 4f, 80f, 80f, 135f, sweep, false, paint)
        canvas.restore()
    }
}

private fun Context.overview(sample: DeviceSample, live: Boolean, local: Boolean): View {
    val stacked = stackLabels
    val grid = if (stacked) column() else row()
    fun cell(label: String, space: Capacity?, kind: Metric) {
        val gap = if (grid.childCount == 0) 0 else 12
        val box = if (stacked) grid.put(column(), top = gap)
            else grid.put(column(), 0, WRAP, 1f, start = gap)
        fun center(v: android.widget.TextView, margin: Int = 0) {
            box.put(v.apply { gravity = Gravity.CENTER }, top = margin)
        }
        center(text(label, 13, dim, true))
        if (space == null) {
            center(text("Unavailable", 14, dim), 4)
            return
        }
        val color = capacityColor(space, live, kind)
        val fill = if (live && !space.low(kind == Metric.DISK)) palette.healthy else color
        val size = gib(space.available)
        if (local && !stacked) {
            box.put(SpaceDial(this, space.availablePercent, fill), h = dp(76), top = 7)
            center(text(size, 16, color, true), 2)
        } else {
            center(text(size + " · " + space.availablePercent + "%", 13, color, true), 3)
            box.put(PaceBar(this, space.availablePercent, fill), h = dp(5), top = 6)
        }
    }
    cell("RAM free", sample.memory, Metric.RAM)
    // Choose the tightest volume by ratio before rounding to whole percentages.
    val disk = sample.disks.minByOrNull { it.space.available.toDouble() / it.space.total }
    val label = when {
        local -> "Storage free"
        disk == null -> "Disk free"
        disk.name == "/" -> "Root free"
        else -> disk.name + " free"
    }
    cell(label, disk?.space, Metric.DISK)
    return grid
}

private fun String.platformLabel() = when (lowercase()) {
    "android" -> "Android"
    "ios" -> "iOS"
    "macos", "darwin" -> "macOS"
    "linux" -> "Linux"
    "windows" -> "Windows"
    else -> this
}

internal fun Context.remoteCard(device: Device, serverTime: Long, hub: Boolean,
                                expanded: Boolean = true, edit: (() -> Unit)? = null,
                                toggle: (() -> Unit)? = null): View {
    val status = device.status(serverTime)
    // Manual snapshots can stay on screen. Clock times don't need periodic age updates.
    val offset = System.currentTimeMillis() - serverTime
    val subtitle = listOfNotNull(device.os.platformLabel(), "Server".takeIf { hub },
        device.sample?.let { shortTime(offset + it.at) }).joinToString("  ·  ")
    val box = capacityCard(DeviceIdentity(device.id, device.name, device.os), subtitle, status,
        device.sample, expanded, edit, toggle)
    if (!expanded) return box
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
        box.put(text("Last seen " + shortTime(offset + device.lastSeen), 13, dim), top = 8)
    return box
}

internal fun Context.phoneCard(sample: DeviceSample, fresh: Boolean = true,
                               expanded: Boolean = true, edit: (() -> Unit)? = null,
                               toggle: (() -> Unit)? = null): View {
    val available = sample.memory != null || sample.disks.isNotEmpty()
    val state = if (!available) null else if (fresh) DeviceStatus.LIVE else DeviceStatus.STALE
    return capacityCard(thisPhone, "Checked " + shortTime(sample.at), state, sample,
        expanded, edit, toggle).apply {
        if (!expanded) return@apply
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

internal val thisPhone = DeviceIdentity(null, "This phone", "android")

internal fun Context.deviceShortcut(device: DeviceIdentity, hint: String, edit: () -> Unit) =
    row().apply {
        val style = DeviceStyles.get(context, device.id)
        background = shape(panel, 17, border)
        pad(14, 10)
        put(deviceBadge(device, style), dp(48), dp(48))
        val labels = put(column(), 0, WRAP, 1f, start = 10)
        labels.put(text(device.title(style), 16, ink, true))
        labels.put(text(if (style.alias.isEmpty()) hint else device.name, 13, dim), top = 3)
        put(text("Edit", 14, mint, true), WRAP, start = 8)
        contentDescription = "Customize " + device.title(style)
        tap(edit)
    }

private fun Context.capacityCard(device: DeviceIdentity, detail: String, status: DeviceStatus?,
                                 sample: DeviceSample?, expanded: Boolean, edit: (() -> Unit)?,
                                 toggle: (() -> Unit)?): LinearLayout {
    val style = DeviceStyles.get(this, device.id)
    val local = device.id == null
    val box = column().apply { background = shape(panel, 19, border); pad(14, 12) }
    val summary = box.put(column())
    val header = summary.put(row()).apply { minimumHeight = dp(48) }
    header.put(deviceBadge(device, style, edit), dp(48), dp(48))
    val identity = header.put(column(), 0, WRAP, 1f, start = 10)
    identity.put(text(device.title(style), 17, ink, true))
    if (style.alias.isNotEmpty() && style.alias != device.name)
        identity.put(text(device.name, 13, dim), top = 2)
    identity.put(text(detail, 12, dim).apply {
        if (android.os.Build.VERSION.SDK_INT >= 29)
            breakStrategy = android.graphics.text.LineBreaker.BREAK_STRATEGY_BALANCED
    }, top = 3)
    val live = status == DeviceStatus.LIVE
    val warning = live && sample?.lowCapacity() == true
    val color = if (!live) dim else if (warning) low else mint
    val badge = text(if (warning) "Low" else status?.label ?: "Unavailable", 12, color, true).apply {
        pad(9, 5)
        background = shape((color and 0xffffff) or 0x18000000, 12)
    }
    if (stackLabels) identity.put(badge, WRAP, top = 6)
    else header.put(badge, WRAP, start = 6)
    if (toggle != null) {
        header.put(text(if (expanded) "−" else "+", 21, mint, true).apply {
            contentDescription = if (expanded) "Hide details" else "Show details"
        }, WRAP, start = 10)
        summary.tap(toggle)
    }
    if (expanded && edit != null) box.put(button("Edit name and icon", action = edit), top = 12)
    if (sample == null) return box
    if (!expanded) {
        summary.put(overview(sample, live, local), top = 10)
        return box
    }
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
