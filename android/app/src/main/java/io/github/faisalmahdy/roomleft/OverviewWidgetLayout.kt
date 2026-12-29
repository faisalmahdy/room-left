package io.github.faisalmahdy.roomleft

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.SpannableString
import android.text.Spanned
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import java.text.NumberFormat

/** All launcher sizes share one snapshot. Only the explicit Refresh action requests a check. */
internal class OverviewWidgetLayout(private val context: Context, private val data: Overview) {
    private val palette = WidgetPalette(context, Store.widgetAppearance(context))
    private val open = launch(Intent(context, MainActivity::class.java))
    private val devices = launch(Intent(context, DevicesActivity::class.java))
    private val refresh = WidgetRefresh.pending(context, WidgetRefresh.OVERVIEW)
    private val checking = WidgetRefresh.quotasBusy || PhoneWidget.devicesBusy
    private val issue = Store.error(context)
    private val accounts = mutableMapOf<String, PendingIntent>()
    private val bars = mutableMapOf<OverviewAI, (RemoteViews) -> Unit>()
    private val icons = mutableMapOf<OverviewDevice, (RemoteViews) -> Unit>()
    private val numbers = NumberFormat.getNumberInstance().apply {
        isGroupingUsed = false
        maximumFractionDigits = 1
    }

    private fun launch(intent: Intent) = PendingIntent.getActivity(context, 0,
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or
            Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE)

    private fun account(id: String?) = if (id == null) open else accounts.getOrPut(id) {
        launch(Intent(context, MainActivity::class.java)
            .setAction("${RoomWidget.ACCOUNT}.$id").putExtra(RoomWidget.ACCOUNT, id))
    }

    fun layouts(): Map<SizeF, RemoteViews> = buildMap {
        // The two optional bands occupy no space when quiet. Weighted data rows
        // share all remaining height, including between launcher size breakpoints.
        val fixed = 34 + 6 +
            (if (data.lowAI != null || data.lowDevice != null) 44 else 0) +
            (if (data.reminder != null) 22 else 0) +
            (if (data.ai.isNotEmpty()) 18 else 0) + (if (data.devices.isNotEmpty()) 18 else 0)
        val total = data.ai.size + data.devices.size
        val initial = ((180 - fixed) / 23).coerceAtLeast(2).coerceAtMost(total)
        put(SizeF(240f, 180f), render(initial))
        // A system-themed RemoteViews sends both day and night icons over
        // Binder. Use fewer intermediate sizes for lists dominated by icons.
        val last = minOf(12, total)
        for (count in initial + 1..last) {
            if (count != last && (count > 9 || (data.ai.size < 5 && count % 2 != 0))) continue
            put(SizeF(240f, (fixed + 23 * count).toFloat()), render(count))
        }
    }

    private fun render(count: Int) = RemoteViews(context.packageName, R.layout.overview_widget).apply {
        palette.surface(this)
        setOnClickPendingIntent(R.id.widget_root, open)
        setOnClickPendingIntent(R.id.overview_refresh, refresh)
        setTextViewText(R.id.overview_refresh, context.getString(
            if (checking) R.string.phone_widget_checking else R.string.overview_widget_refresh))
        palette.text(this, R.id.overview_brand, R.color.widget_text)
        palette.text(this, R.id.overview_stamp, R.color.widget_muted)
        palette.text(this, R.id.overview_refresh, R.color.widget_mint)
        setTextViewText(R.id.overview_stamp, when {
            !checking && issue != null -> context.getString(R.string.overview_widget_retry)
            else -> data.stamp
        })

        show(R.id.overview_alerts, data.lowAI != null || data.lowDevice != null)
        show(R.id.overview_divider, data.lowAI != null && data.lowDevice != null)
        alert(data.lowAI, R.id.overview_alert_ai, R.id.overview_alert_ai_value,
            R.id.overview_alert_ai_label, account(data.lowAI?.id))
        alert(data.lowDevice, R.id.overview_alert_device, R.id.overview_alert_device_value,
            R.id.overview_alert_device_label, devices)
        show(R.id.overview_reminder, data.reminder != null)
        data.reminder?.let {
            setTextViewText(R.id.overview_reminder, it.label)
            palette.text(this, R.id.overview_reminder, R.color.widget_mint)
            setOnClickPendingIntent(R.id.overview_reminder, account(it.id))
        }

        removeAllViews(R.id.overview_rows)
        show(R.id.overview_empty, count == 0)
        palette.text(this, R.id.overview_empty, R.color.widget_muted)
        // Reserve a row in each populated section. Loan spare slots to the other section.
        val reserved = minOf(data.devices.size, maxOf(1, (count + 1) / 3))
        val aiCount = minOf(count - reserved, data.ai.size)
        val deviceCount = count - aiCount
        if (aiCount > 0) {
            addView(R.id.overview_rows, columns(true, data.ai.size - aiCount))
            for (item in data.ai.take(aiCount)) addView(R.id.overview_rows, aiRow(item))
        }
        if (deviceCount > 0) {
            addView(R.id.overview_rows, columns(false, data.devices.size - deviceCount))
            for (item in data.devices.take(deviceCount)) addView(R.id.overview_rows, deviceRow(item))
        }
    }

    private fun RemoteViews.show(id: Int, visible: Boolean) =
        setViewVisibility(id, if (visible) View.VISIBLE else View.GONE)

    private fun RemoteViews.alert(alert: OverviewAlert?, group: Int, value: Int, label: Int, tap: PendingIntent) {
        show(group, alert != null)
        if (alert == null) return
        setOnClickPendingIntent(group, tap)
        setTextViewText(value, alert.value)
        setTextViewText(label, alert.label)
        palette.text(this, value, if (alert === data.lowAI) R.color.widget_critical else R.color.widget_low)
        palette.text(this, label, R.color.widget_text)
    }

    private fun columns(ai: Boolean, more: Int) =
        RemoteViews(context.packageName, R.layout.overview_columns).apply {
            setOnClickPendingIntent(R.id.overview_columns, if (ai) open else devices)
            var title = context.getString(if (ai) R.string.overview_widget_ai else R.string.overview_widget_devices)
            if (more > 0) title = context.getString(R.string.overview_widget_more, title, more)
            if (!ai) title = context.getString(R.string.overview_widget_units, title)
            setTextViewText(R.id.overview_section, title)
            setTextViewText(R.id.overview_first_title, context.getString(
                if (ai) R.string.overview_widget_remaining else R.string.phone_widget_memory))
            setTextViewText(R.id.overview_second_title, context.getString(
                if (ai) R.string.overview_widget_reset else R.string.overview_widget_disk))
            palette.text(this, R.id.overview_section, if (more > 0) R.color.widget_mint else R.color.widget_text)
            palette.text(this, R.id.overview_first_title, R.color.widget_muted)
            palette.text(this, R.id.overview_second_title, R.color.widget_muted)
        }

    private fun color(stale: Boolean, low: Boolean = false) = when {
        stale -> R.color.widget_muted
        low -> R.color.widget_low
        else -> R.color.widget_text
    }

    private fun aiRow(item: OverviewAI) = RemoteViews(context.packageName, R.layout.overview_row).apply {
        setOnClickPendingIntent(R.id.overview_row, account(item.id))
        setImageViewResource(R.id.overview_symbol, logoResource(item.id))
        setTextViewText(R.id.overview_name, item.name)
        setTextViewText(R.id.overview_first, item.value)
        setTextViewText(R.id.overview_second, item.reset)
        val missing = context.getString(R.string.widget_dash)
        val summary = if (item.value == missing) item.name
            else context.getString(R.string.widget_summary, item.name, item.value)
        val reset = when {
            item.reset == missing -> null
            item.stale || item.id == HIGGSFIELD -> item.reset
            else -> context.getString(R.string.widget_reset, item.reset)
        }
        setContentDescription(R.id.overview_row, listOfNotNull(summary, reset).joinToString(". "))
        palette.text(this, R.id.overview_name, color(item.stale))
        palette.text(this, R.id.overview_first,
            if (item.low && !item.stale) R.color.widget_critical else color(item.stale))
        palette.text(this, R.id.overview_second, R.color.widget_muted)
        item.percent?.let { percent ->
            show(R.id.overview_bar, true)
            bars.getOrPut(item) {
                palette.image(R.id.overview_bar) { colors ->
                    val image = Bitmap.createBitmap(120, 3, Bitmap.Config.ARGB_8888)
                    val canvas = Canvas(image)
                    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = colors.track }
                    canvas.drawRoundRect(0f, 0f, 120f, 3f, 1.5f, 1.5f, paint)
                    paint.color = when {
                        item.stale -> colors.dim
                        item.low -> colors.coral
                        else -> colors.healthy
                    }
                    canvas.drawRoundRect(0f, 0f, 1.2f * percent.coerceIn(0, 100), 3f, 1.5f, 1.5f, paint)
                    image
                }
            }(this)
        }
    }

    private fun deviceRow(item: OverviewDevice) = RemoteViews(context.packageName, R.layout.overview_row).apply {
        val stale = item.state != null
        setOnClickPendingIntent(R.id.overview_row, devices)
        icons.getOrPut(item) {
            palette.image(R.id.overview_symbol) {
                DeviceSymbols.bitmap(item.icon, if (stale) it.dim else DeviceSymbols.tint(item.color, it), 36)
            }
        }(this)
        setTextViewText(R.id.overview_name, item.name)
        palette.text(this, R.id.overview_name, color(stale))
        if (stale) {
            show(R.id.overview_state, true)
            setTextViewText(R.id.overview_state, item.state)
            palette.text(this, R.id.overview_state, R.color.widget_muted)
        }
        val ram = capacity(item.ram)
        val disk = capacity(item.disk)
        setTextViewText(R.id.overview_first, ram)
        setTextViewText(R.id.overview_second, disk)
        setContentDescription(R.id.overview_row, listOfNotNull(item.name, item.state,
            item.ram?.let { context.getString(R.string.overview_widget_capacity,
                context.getString(R.string.phone_widget_memory), ram) },
            item.disk?.let { context.getString(R.string.overview_widget_capacity,
                context.getString(R.string.overview_widget_disk), disk) }).joinToString(". "))
        palette.text(this, R.id.overview_first, color(stale, item.lowRam))
        palette.text(this, R.id.overview_second, color(stale, item.lowDisk))
    }

    private fun capacity(space: Capacity?): CharSequence {
        if (space == null) return context.getString(R.string.widget_dash)
        fun amount(bytes: Long): String {
            val value = bytes.toDouble() / (1L shl 30)
            return if (bytes > 0 && value < .1) "<0.1" else numbers.format(value)
        }
        val free = amount(space.available)
        return SpannableString("$free / ${amount(space.total)}").apply {
            setSpan(StyleSpan(Typeface.BOLD), 0, free.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            setSpan(RelativeSizeSpan(.82f), free.length, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }
}
