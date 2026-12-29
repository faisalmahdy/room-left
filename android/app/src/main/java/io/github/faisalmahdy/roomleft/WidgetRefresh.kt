package io.github.faisalmahdy.roomleft

import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.SystemClock

/**
 * A manual quota check can take a minute, longer than a widget broadcast can run.
 * Keep it independent of SyncJob and its periodic settings. Both widgets and the
 * dashboard join the same in-flight quota request through Sync.
 */
class WidgetRefresh : JobService() {
    private var active: JobParameters? = null

    override fun onStartJob(params: JobParameters) = start(params, Sync::request)

    internal fun start(params: JobParameters, check: (Context, () -> Unit) -> Unit): Boolean {
        if (!valid(this, params.transientExtras)) return false
        active = params
        quotasBusy = true
        RoomWidget.refresh(this)
        check(this) {
            if (active === params) {
                finish()
                jobFinished(params, false)
            }
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        // Android can deliver a separate parcel for the stop callback.
        if (active?.jobId == params.jobId) finish()
        return false
    }

    private fun finish() {
        active = null
        quotasBusy = false
        RoomWidget.refresh(this)
    }

    companion object {
        internal const val OVERVIEW = "io.github.faisalmahdy.roomleft.CHECK_OVERVIEW"
        internal const val QUOTAS = "io.github.faisalmahdy.roomleft.CHECK_QUOTAS"
        internal const val ID = 4411
        @Volatile internal var quotasBusy = false
            private set

        private fun provider(action: String) = when (action) {
            OVERVIEW -> OverviewWidget::class.java
            QUOTAS -> RoomWidget::class.java
            else -> error("Unknown widget")
        }

        internal fun pending(context: Context, action: String): PendingIntent =
            PendingIntent.getBroadcast(context, 0,
                Intent(context, provider(action)).setAction(action), PendingIntent.FLAG_IMMUTABLE)

        // Never apply a delayed tap to a different server, or replay it hours later.
        internal fun valid(context: Context, extras: Bundle): Boolean {
            val action = extras.getString("source") ?: return false
            val host = Store.capacityHost(context) ?: return false
            return (action == QUOTAS || action == OVERVIEW) && extras.getString("host") == host &&
                SystemClock.elapsedRealtime() - extras.getLong("at", -MINUTE - 1) in 0..MINUTE &&
                AppWidgetManager.getInstance(context)
                    .getAppWidgetIds(ComponentName(context, provider(action))).isNotEmpty()
        }

        internal fun request(context: Context, action: String) {
            val host = Store.capacityHost(context) ?: return
            val scheduler = context.getSystemService(JobScheduler::class.java) ?: return
            val extras = Bundle().apply {
                putString("source", action)
                putString("host", host)
                putLong("at", SystemClock.elapsedRealtime())
            }
            if (!valid(context, extras)) return
            // Replacing a job with the same ID stops it. Rapid taps must leave it running.
            if (scheduler.getPendingJob(ID)?.transientExtras?.let { valid(context, it) } == true) return
            fun enqueue(expedited: Boolean) = try {
                val job = JobInfo.Builder(ID, ComponentName(context, WidgetRefresh::class.java))
                    .setTransientExtras(extras)
                if (expedited && Build.VERSION.SDK_INT >= 31) job.setExpedited(true)
                else job.setOverrideDeadline(0)
                scheduler.schedule(job.build()) == JobScheduler.RESULT_SUCCESS
            } catch (_: RuntimeException) {
                false
            }
            // Android may decline expedited work when its budget has been used.
            if (Build.VERSION.SDK_INT >= 31 && enqueue(true)) return
            if (!enqueue(false)) Store.finish(context, host, null, "unavailable")
        }
    }
}
