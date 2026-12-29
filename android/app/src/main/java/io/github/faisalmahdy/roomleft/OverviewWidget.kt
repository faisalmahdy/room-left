package io.github.faisalmahdy.roomleft

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.widget.RemoteViews

class OverviewWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = refresh(context)

    override fun onAppWidgetOptionsChanged(
        context: Context, manager: AppWidgetManager, id: Int, options: Bundle
    ) = refresh(context)

    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            REDRAW, Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED,
            Intent.ACTION_MY_PACKAGE_REPLACED -> refresh(context)
            else -> super.onReceive(context, intent)
        }
    }

    override fun onDisabled(context: Context) {
        context.getSystemService(AlarmManager::class.java)?.cancel(redraw(context))
        if (!PhoneWidget.pinned(context)) PhoneWidget.clear(context)
    }

    companion object {
        internal const val CHECK = "io.github.faisalmahdy.roomleft.CHECK_OVERVIEW"
        private const val REDRAW = "io.github.faisalmahdy.roomleft.REDRAW_OVERVIEW"

        internal fun checkIntent(context: Context) = Intent(CHECK)
            .setClassName(context, context.packageName + ".OverviewCheck")

        internal fun requestsCheck(context: Context, intent: Intent) =
            intent.action == CHECK && intent.component == checkIntent(context).component &&
                intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0

        private fun redraw(context: Context) = PendingIntent.getBroadcast(context, 0,
            Intent(context, OverviewWidget::class.java).setAction(REDRAW), PendingIntent.FLAG_IMMUTABLE)

        private fun ids(context: Context) = AppWidgetManager.getInstance(context)
            .getAppWidgetIds(ComponentName(context, OverviewWidget::class.java))

        internal fun pinned(context: Context) = ids(context).isNotEmpty()

        /** Only replay the cache. An inexact, non-waking alarm clears old highlights. */
        @Synchronized
        internal fun refresh(context: Context) {
            val ids = ids(context)
            if (ids.isEmpty()) return
            val data = context.overview(System.currentTimeMillis(), widget = true)
            val layouts = OverviewWidgetLayout(context, data).layouts()
            val manager = AppWidgetManager.getInstance(context)
            try {
                if (Build.VERSION.SDK_INT >= 31) manager.updateAppWidget(ids, RemoteViews(layouts))
                else for (id in ids) {
                    val options = manager.getAppWidgetOptions(id)
                    manager.updateAppWidget(id, RoomWidget.forSize(layouts,
                        options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 240),
                        options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 180)))
                }
            } catch (_: RuntimeException) {
                // An unavailable launcher must not interrupt saving a successful check.
            }
            val alarms = context.getSystemService(AlarmManager::class.java) ?: return
            val intent = redraw(context)
            if (data.nextChange == null) alarms.cancel(intent) else alarms.set(AlarmManager.RTC, data.nextChange, intent)
        }
    }
}
