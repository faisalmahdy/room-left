package io.github.faisalmahdy.roomleft

import android.content.Context
import android.graphics.Typeface
import android.os.Build
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/** The summary uses the same snapshot and attention decisions as the home screen widget. */
internal fun Context.overviewScreen(
    data: Overview, busy: Boolean, refresh: () -> Unit, account: (String) -> Unit,
    devices: () -> Unit, settings: () -> Unit
): View {
    val colors = palette
    val compact = resources.configuration.run { screenWidthDp < 360 || fontScale > 1.05f }
    val page = column().apply { pad(if (compact) 12 else 16, 6) }
    fun strong(value: String, size: Int, color: Int = colors.ink) =
        text(value, size, color).apply { typeface = Typeface.create(typeface, Typeface.BOLD) }
    fun icon(resource: Int, color: Int) = ImageView(this).apply {
        setImageResource(resource)
        setColorFilter(color)
    }
    fun rule() = page.put(View(this).apply { setBackgroundColor(colors.border) }, FULL, (dp(1) / 2).coerceAtLeast(1))
    fun line() = page.put(row()).apply {
        minimumHeight = dp(52)
        pad(0, 8)
    }

    val header = page.put(row())
    header.put(logo("tide"), dp(32), dp(32))
    val brand = header.put(column(), 0, WRAP, 1f, start = 8)
    brand.put(strong("Room Left", 21))
    val stamp = if (busy) "Refreshing…" else data.stamp
    if (stamp.isNotBlank()) {
        val status = text(stamp, 13, colors.dim)
        if (compact || stamp.length > 14) brand.put(status, top = 2)
        else header.put(status, WRAP)
    }
    header.put(icon(android.R.drawable.ic_popup_sync, colors.mint), dp(48), dp(48)).apply {
        contentDescription = "Refresh"
        pad(10)
        isEnabled = !busy
        if (busy) alpha = .45f else tap(refresh)
    }
    header.put(icon(android.R.drawable.ic_menu_manage, colors.dim), dp(48), dp(48)).apply {
        contentDescription = "Settings"
        pad(11)
        tap(settings)
    }

    val alerts = listOfNotNull(data.lowAI, data.lowDevice)
    if (alerts.isNotEmpty()) {
        val pair = alerts.size == 2
        val focus = page.put(row(), top = 8).apply { gravity = Gravity.TOP }
        alerts.forEachIndexed { index, item ->
            val ai = item === data.lowAI
            if (index == 1) focus.put(View(this).apply { setBackgroundColor(colors.border) }, dp(1), FULL)
            val cell = focus.put(if (pair) column() else row(), 0, WRAP, 1f)
            if (pair) cell.setPaddingRelative(if (ai) 0 else dp(12), 0, if (ai) dp(8) else 0, 0)
            val number = strong(item.value, 62, if (ai) colors.coral else colors.low).apply {
                maxLines = 1
                setAutoSizeTextTypeUniformWithConfiguration(28, 62, 2, TypedValue.COMPLEX_UNIT_SP)
            }
            val label = text(item.label, if (compact) 15 else 16, colors.ink, true)
            if (pair) {
                cell.put(number)
                cell.put(label, top = 1)
            } else {
                cell.put(number, 0, WRAP, .45f)
                cell.put(label, 0, WRAP, .55f, start = 10)
            }
            if (ai) item.id?.let { cell.tap { account(it) } } else cell.tap(devices)
        }
    }
    data.reminder?.let { reminder ->
        val strip = page.put(row(), top = 12).apply {
            minimumHeight = dp(48)
            background = shape(colors.soft, 12)
            pad(12, 9)
        }
        strip.put(icon(android.R.drawable.ic_menu_recent_history, colors.mint), dp(24), dp(24))
        strip.put(strong(reminder.label, 15, colors.mint), 0, WRAP, 1f, start = 10)
        reminder.id?.let { strip.tap { account(it) } }
    }

    fun heading(title: String, left: String, right: String, nameWidth: Float, valueWidth: Float) {
        val head = page.put(row(), top = 12).apply { minimumHeight = dp(46) }
        head.put(strong(title, 24), 0, WRAP, nameWidth).apply {
            if (Build.VERSION.SDK_INT >= 28) isAccessibilityHeading = true
        }
        head.put(text(left, 13, colors.dim, true).end(), 0, WRAP, valueWidth)
        head.put(text(right, 13, colors.dim, true).end(), 0, WRAP, 1f - nameWidth - valueWidth)
        rule()
    }

    heading("AI", "Left", "Resets in", .54f, .18f)
    if (data.ai.isEmpty()) line().put(text("Refresh to check subscriptions.", 15, colors.dim))
    for (item in data.ai) {
        val credits = item.id == HIGGSFIELD
        val entry = line().apply {
            val status = when {
                item.reset == "—" -> ""
                item.stale || credits -> ", ${item.reset}"
                else -> ", resets in ${item.reset}"
            }
            val amount = if (item.value == "—") "" else ", ${item.value} left"
            contentDescription = "${item.name}$amount$status"
            tap { account(item.id) }
        }
        val color = when {
            item.stale -> colors.dim
            item.low -> colors.coral
            else -> colors.ink
        }
        val provider = entry.put(row(), 0, WRAP, if (credits) .44f else .54f)
        provider.put(logo(item.id), dp(30), dp(30))
        val name = provider.put(column(), 0, WRAP, 1f, start = 10)
        name.put(text(item.name, 16, colors.ink, true))
        item.percent?.let {
            name.put(PaceBar(this, it, if (item.low || item.stale) color else colors.healthy), FULL, dp(6), top = 5)
        }
        entry.put(strong(item.value, if (credits || compact) 17 else 19, color).end(),
            0, WRAP, if (credits) .24f else .18f)
        entry.put(text(item.reset, if (credits) 14 else 15, colors.dim).end(),
            0, WRAP, if (credits) .32f else .28f)
        rule()
    }

    heading("Devices", "RAM free (GiB)", "Disk free (GiB)", .40f, .28f)
    if (data.devices.isEmpty()) {
        line().apply { tap(devices) }.put(text("Choose devices to show", 15, colors.mint, true))
    }
    for (device in data.devices) {
        val entry = line().apply { tap(devices) }
        val title = entry.put(row(), 0, WRAP, .40f)
        val tint = DeviceSymbols.tint(device.color, colors)
        title.put(ImageView(this).apply {
            setImageBitmap(DeviceSymbols.bitmap(device.icon, tint, dp(28)))
        }, dp(28), dp(28))
        val name = title.put(column(), 0, WRAP, 1f, start = 8)
        name.put(text(device.name, 16, colors.ink, true))
        device.state?.let { name.put(text(it, 12, colors.dim), top = 2) }
        entry.put(freeSpace(device.ram, "RAM", device.lowRam, device.state != null), 0, WRAP, .28f)
        entry.put(freeSpace(device.disk, "Disk", device.lowDisk, device.state != null), 0, WRAP, .32f)
        rule()
    }
    return page
}

private fun TextView.end() = apply {
    gravity = Gravity.END or Gravity.CENTER_VERTICAL
    setPaddingRelative(context.dp(4), 0, 0, 0)
    fontFeatureSettings = "'tnum'"
}

private fun Context.freeSpace(space: Capacity?, title: String, warning: Boolean, saved: Boolean): TextView {
    if (space == null) return text("—", 16, dim).end().apply { contentDescription = "$title unavailable" }
    fun number(bytes: Long): String = if (bytes % (1L shl 30) == 0L) (bytes shr 30).toString()
        else gib(bytes).removeSuffix(" GiB")
    val color = when {
        saved -> dim
        warning -> low
        else -> ink
    }
    val free = number(space.available)
    val total = number(space.total)
    return text("", 18, color).end().apply {
        text = SpannableStringBuilder().apply {
            if (warning && !saved) append("• ")
            append(free, StyleSpan(Typeface.BOLD), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            append(" / $total", RelativeSizeSpan(.82f), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        contentDescription = "$title $free of $total GiB free"
    }
}
