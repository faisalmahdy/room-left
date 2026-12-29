package io.github.faisalmahdy.roomleft

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.widget.RemoteViews
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/** Host callbacks replay saved counters only. Only the explicit Check now action can fetch. */
class PhoneWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = redraw(context)

    override fun onAppWidgetOptionsChanged(
        context: Context, manager: AppWidgetManager, id: Int, options: Bundle
    ) = redraw(context)

    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            CHECK -> if (pinned(context)) check(context.applicationContext, this)
            NEXT -> {
                val id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, -1)
                val rows = intent.getIntExtra(ROWS, 0)
                if (rows !in 1..3 || id !in ids(context)) return
                val count = WidgetDevices.selected(context).size
                val start = start(context, id, rows, count) + rows
                prefs(context).edit().putInt("page-$id", if (start < count) start else 0).apply()
                redraw(context)
            }
            Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED, Intent.ACTION_MY_PACKAGE_REPLACED ->
                redraw(context)
            else -> super.onReceive(context, intent)
        }
    }

    override fun onDeleted(context: Context, ids: IntArray) {
        val edit = prefs(context).edit()
        for (id in ids) edit.remove("page-$id")
        edit.apply()
    }

    override fun onDisabled(context: Context) {
        if (!OverviewWidget.pinned(context)) clear(context)
    }

    companion object {
        internal const val CHECK = "io.github.faisalmahdy.roomleft.CHECK_PHONE"
        internal const val NEXT = "io.github.faisalmahdy.roomleft.NEXT_DEVICES"
        internal const val ROWS = "visibleRows"
        private val checking = AtomicBoolean(false)
        internal val devicesBusy get() = checking.get()
        private fun prefs(context: Context) = context.getSharedPreferences("phoneWidget", Context.MODE_PRIVATE)
        private fun ids(context: Context) = AppWidgetManager.getInstance(context)
            .getAppWidgetIds(ComponentName(context, PhoneWidget::class.java))

        internal fun pinned(context: Context) = ids(context).isNotEmpty()
        private fun needed(context: Context) = pinned(context) || OverviewWidget.pinned(context)

        // The two widgets share one short GET. Never upload phone data from a widget.
        internal fun check(context: Context, receiver: BroadcastReceiver) {
            if (checking.get()) return
            val host = Store.capacityHost(context)
            if (host == null || WidgetDevices.selected(context).isEmpty()) {
                record(context, phoneSample(context))
                return
            }
            if (!checking.compareAndSet(false, true)) return
            record(context, phoneSample(context))
            val pending = receiver.goAsync()
            thread(name = "RoomLeftDeviceCheck") {
                try {
                    fetchSelected(context, host)
                } finally {
                    checking.set(false)
                    try { redraw(context) } finally { pending?.finish() }
                }
            }
        }

        internal fun clear(context: Context) {
            prefs(context).edit().clear().apply()
            WidgetDevices.clearReadings(context)
        }

        // Leave time for rendering and finishing the broadcast even if the server stalls.
        internal fun fetchSelected(context: Context, host: String, client: CapacityClient = CapacityClient(2_000)) {
            fun current() = Store.capacityHost(context) == host && needed(context) &&
                WidgetDevices.selected(context).isNotEmpty()
            if (!current()) return
            // GET only, regardless of the separate dashboard upload preference.
            val result = try { client.get(host, ::current) } catch (_: Exception) { null }
            if (current()) WidgetDevices.record(context, host, result, SystemClock.elapsedRealtime())
        }

        internal fun start(context: Context, id: Int, rows: Int, count: Int): Int {
            val offset = prefs(context).getInt("page-$id", 0)
            return if (offset in 0 until count) offset / rows * rows else 0
        }

        internal fun saved(context: Context): DeviceSample? = with(prefs(context)) {
            val at = getLong("at", 0)
            if (at <= 0) return null
            fun read(key: String) = runCatching {
                Capacity(getLong(key, 0), getLong(key + "Available", 0), getLong(key + "Free", 0))
            }.getOrNull()
            val disk = read("disk")?.let { Disk("Internal", "Storage", it, false) }
            DeviceSample(at, read("ram"), listOfNotNull(disk))
        }

        internal fun record(context: Context, sample: DeviceSample) = redraw(context, sample)

        @Synchronized
        internal fun redraw(context: Context, sample: DeviceSample? = null) {
            try {
                val manager = AppWidgetManager.getInstance(context)
                val ids = ids(context)
                if (ids.isEmpty() && !OverviewWidget.pinned(context)) return
                val previous = saved(context)
                val prefs = prefs(context)
                if (sample != null) {
                    val edit = prefs.edit().putLong("at", sample.at)
                    // A comparable prior reading is enough. Never retain a history.
                    fun put(key: String, value: Capacity?, old: Capacity?) {
                        val delta = key + "Delta"
                        if (value == null) {
                            edit.remove(key).remove(key + "Available").remove(key + "Free").remove(delta)
                            return
                        }
                        edit.putLong(key, value.total).putLong(key + "Available", value.available)
                            .putLong(key + "Free", value.free)
                        if (old?.total == value.total && previous != null &&
                            sample.at - previous.at in 1 until 24 * 60 * MINUTE) {
                            edit.putLong(delta, value.available - old.available)
                        } else edit.remove(delta)
                    }
                    put("ram", sample.memory, previous?.memory)
                    put("disk", sample.disks.singleOrNull()?.space, previous?.disks?.singleOrNull()?.space)
                    edit.apply()
                }
                OverviewWidget.refresh(context)
                if (ids.isEmpty()) return
                fun delta(key: String) = if (prefs.contains(key)) prefs.getLong(key, 0) else null
                val widget = DeviceWidgetLayout(context, sample ?: previous, WidgetDevices.selected(context),
                    delta("ramDelta"), delta("diskDelta"), checking.get())
                for (id in ids) {
                    val layouts = widget.layouts(id)
                    val views = if (Build.VERSION.SDK_INT >= 31) RemoteViews(layouts) else {
                        val options = manager.getAppWidgetOptions(id)
                        RoomWidget.forSize(layouts,
                            options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 180),
                            options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 110))
                    }
                    manager.updateAppWidget(id, views)
                }
            } catch (_: RuntimeException) {
                // Launcher failure must not interrupt a foreground Devices check.
            }
        }
    }
}
