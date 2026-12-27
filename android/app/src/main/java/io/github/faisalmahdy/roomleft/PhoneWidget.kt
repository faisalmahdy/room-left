package io.github.faisalmahdy.roomleft

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.text.format.DateFormat
import android.view.View
import android.widget.RemoteViews
import java.util.Locale

/** Launcher callbacks only replay the last reading. Check now samples this phone locally. */
class PhoneWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        manager.updateAppWidget(ids, layout(context, saved(context)))
    }

    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            CHECK -> record(context, phoneSample(context))
            Intent.ACTION_TIMEZONE_CHANGED, Intent.ACTION_MY_PACKAGE_REPLACED -> redraw(context)
            else -> super.onReceive(context, intent)
        }
    }

    override fun onDisabled(context: Context) {
        prefs(context).edit().clear().apply()
    }

    companion object {
        private const val CHECK = "io.github.faisalmahdy.roomleft.CHECK_PHONE"
        private fun prefs(context: Context) = context.getSharedPreferences("phoneWidget", Context.MODE_PRIVATE)

        // Keep only the latest local counters while a widget is pinned. No host or peer data.
        internal fun saved(context: Context): DeviceSample? = with(prefs(context)) {
            val at = getLong("at", 0)
            if (at <= 0) return null
            fun read(key: String) = runCatching {
                Capacity(getLong(key, 0), getLong(key + "Available", 0), getLong(key + "Free", 0))
            }.getOrNull()
            val disk = read("disk")?.let { Disk("Internal", "Storage", it, false) }
            DeviceSample(at, read("ram"), listOfNotNull(disk))
        }

        internal fun record(context: Context, sample: DeviceSample) {
            // An unavailable widget host must never interrupt an in-flight Devices check.
            try {
                redraw(context, sample)
            } catch (_: RuntimeException) {
                // Launcher callbacks will replay any saved sample on the next update.
            }
        }

        internal fun redraw(context: Context, sample: DeviceSample? = null) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, PhoneWidget::class.java))
            if (ids.isEmpty()) return
            if (sample != null) {
                val edit = prefs(context).edit().clear().putLong("at", sample.at)
                fun put(key: String, value: Capacity?) {
                    if (value != null) edit.putLong(key, value.total)
                        .putLong(key + "Available", value.available).putLong(key + "Free", value.free)
                }
                put("ram", sample.memory)
                put("disk", sample.disks.singleOrNull()?.space)
                edit.apply()
            }
            manager.updateAppWidget(ids, layout(context, sample ?: saved(context)))
        }

        internal fun layout(context: Context, sample: DeviceSample?) =
            RemoteViews(context.packageName, R.layout.phone_widget).apply {
                val palette = WidgetPalette(context, Store.widgetAppearance(context))
                palette.surface(this)
                palette.text(this, R.id.widget_title, R.color.widget_text)
                palette.text(this, R.id.widget_subtitle, R.color.widget_muted)
                palette.text(this, R.id.phone_check, R.color.widget_mint)
                val open = Intent(context, DevicesActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
                setOnClickPendingIntent(R.id.widget_root, PendingIntent.getActivity(context, 0, open,
                    PendingIntent.FLAG_IMMUTABLE))
                val check = Intent(context, PhoneWidget::class.java).setAction(CHECK)
                setOnClickPendingIntent(R.id.phone_check, PendingIntent.getBroadcast(context, 0, check,
                    PendingIntent.FLAG_IMMUTABLE))

                // An absolute date as well as a time stays meaningful across days without an alarm.
                setViewVisibility(R.id.widget_subtitle, if (sample == null) View.GONE else View.VISIBLE)
                if (sample != null) {
                    val pattern = DateFormat.getBestDateTimePattern(Locale.getDefault(), "MdHm")
                    setTextViewText(R.id.widget_subtitle, DateFormat.format(pattern, sample.at))
                }
                fun metric(value: Capacity?, disk: Boolean, label: Int, title: Int, number: Int, bar: Int) {
                    val heading = context.getString(label)
                    val text = if (value == null) heading else
                        context.getString(R.string.phone_widget_metric, heading, value.availablePercent)
                    setTextViewText(title, text)
                    palette.text(this, title, R.color.widget_muted)
                    setTextViewText(number, value?.let { gib(it.available) } ?: context.getString(
                        if (sample == null) R.string.widget_dash else R.string.phone_widget_missing))
                    palette.text(this, number, when {
                        value == null -> R.color.widget_muted
                        value.critical -> R.color.widget_critical
                        value.low(disk) -> R.color.widget_low
                        else -> R.color.widget_text
                    })
                    palette.image(bar) { colors -> meter(value, disk, colors) }(this)
                }
                metric(sample?.memory, false, R.string.phone_widget_memory,
                    R.id.phone_ram_label, R.id.phone_ram_value, R.id.phone_ram_bar)
                metric(sample?.disks?.singleOrNull()?.space, true, R.string.phone_widget_disk,
                    R.id.phone_disk_label, R.id.phone_disk_value, R.id.phone_disk_bar)
            }

        private fun meter(value: Capacity?, disk: Boolean, colors: RoomPalette): Bitmap {
            val bitmap = Bitmap.createBitmap(300, 10, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = colors.track }
            canvas.drawRoundRect(0f, 0f, 300f, 10f, 5f, 5f, paint)
            if (value != null && value.available > 0) {
                paint.color = when {
                    value.critical -> colors.coral
                    value.low(disk) -> colors.low
                    else -> colors.healthy
                }
                canvas.drawRoundRect(0f, 0f, value.availablePercent * 3f, 10f, 5f, 5f, paint)
            }
            return bitmap
        }
    }
}
