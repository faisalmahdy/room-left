package io.github.faisalmahdy.roomleft

import android.app.Application
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import android.os.SystemClock
import android.view.View
import android.widget.TextView
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadow.api.Shadow
import org.robolectric.util.ReflectionHelpers

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class WidgetRefreshTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val scheduler get() = app.getSystemService(JobScheduler::class.java)!!
    private val manager get() = AppWidgetManager.getInstance(app)
    private val launcher get() = shadowOf(manager)
    private val host = syntheticHost()
    private fun overview() = launcher.createWidgets(OverviewWidget::class.java, R.layout.overview_widget, 1).single()
    private fun tap(id: Int) {
        assertTrue(launcher.getViewFor(id).findViewById<View>(R.id.overview_refresh).performClick())
        val broadcast = shadowOf(app).broadcastIntents.last { it.action == WidgetRefresh.OVERVIEW }
        OverviewWidget().onReceive(app, broadcast)
        assertNull(shadowOf(app).nextStartedActivity)
    }
    private fun params(job: JobInfo): JobParameters = Shadow.newInstanceOf(JobParameters::class.java).also {
        ReflectionHelpers.setField(it, "transientExtras", job.transientExtras)
        ReflectionHelpers.setField(it, "jobId", job.id)
    }

    @Test fun offlineOverviewStillMeasuresThePhoneAndNeverLaunchesSetup() {
        val id = overview()
        assertNull(PhoneWidget.saved(app))
        tap(id)
        assertNotNull(PhoneWidget.saved(app))
        assertTrue(scheduler.allPendingJobs.isEmpty())
    }

    @Test fun manualTapQueuesOnePromptJobAndCoalescesBothWidgets() {
        Store.connect(app, host)
        val id = overview()
        launcher.createWidgets(RoomWidget::class.java, R.layout.widget, 1)
        OverviewWidget().onUpdate(app, manager, intArrayOf(id))
        OverviewWidget().onReceive(app, Intent(Intent.ACTION_TIME_CHANGED))
        assertTrue(scheduler.allPendingJobs.isEmpty())
        tap(id)
        val job = scheduler.allPendingJobs.single()
        assertTrue(job.isExpedited)
        assertFalse(job.isPeriodic || job.isPersisted)
        assertEquals(WidgetRefresh::class.java.name, job.service.className)
        assertEquals("android.permission.BIND_JOB_SERVICE", app.packageManager.getServiceInfo(job.service, 0).permission)
        assertTrue(WidgetRefresh.valid(app, job.transientExtras))
        assertNotNull(PhoneWidget.saved(app))
        SystemClock.sleep(50)
        tap(id)
        RoomWidget().onReceive(app, Intent(app, RoomWidget::class.java).setAction(WidgetRefresh.QUOTAS))
        assertEquals(job.transientExtras.getLong("at"), scheduler.allPendingJobs.single().transientExtras.getLong("at"))
        assertFalse(Store.automatic(app) || Store.devicesAutomatic(app) || Store.sharing(app, host))
        assertEquals(0L, Store.synced(app))
    }

    @Test fun quotaOnlyLeavesCapacityAndExistingScheduleAloneAndRejectsStaleWork() {
        Store.connect(app, host)
        Store.setAutomatic(app, true)
        val periodic = scheduler.allPendingJobs.single()
        overview()
        WidgetRefresh.request(app, WidgetRefresh.QUOTAS)
        assertEquals(listOf(periodic), scheduler.allPendingJobs)
        launcher.createWidgets(RoomWidget::class.java, R.layout.widget, 1)
        WidgetRefresh.request(app, WidgetRefresh.QUOTAS)
        assertTrue(scheduler.allPendingJobs.contains(periodic))
        assertNull(PhoneWidget.saved(app))
        val job = scheduler.allPendingJobs.single { !it.isPeriodic }
        val extras = job.transientExtras
        assertTrue(WidgetRefresh.valid(app, extras))
        assertFalse(WidgetRefresh.valid(app, Bundle(extras).apply {
            putLong("at", SystemClock.elapsedRealtime() - MINUTE - 1)
        }))
        Store.connect(app, syntheticHost("new"))
        val service = Robolectric.buildService(WidgetRefresh::class.java).create().get()
        assertFalse(service.start(params(job)) { _, _ -> fail("Unexpected check after a host change") })
    }

    @Test fun runningCheckShowsFeedbackAndStoppingDoesNotRepeatOrAcceptALateCompletion() {
        Store.connect(app, host)
        val id = overview()
        tap(id)
        val job = scheduler.allPendingJobs.single()
        val service = Robolectric.buildService(WidgetRefresh::class.java).create().get()
        // The action is an icon now. It says what it does to a screen reader, and the stamp says it to the eye.
        fun button() = launcher.getViewFor(id).findViewById<View>(R.id.overview_refresh).contentDescription.toString()
        lateinit var done: () -> Unit
        assertTrue(service.start(params(job)) { _, finish -> done = finish })
        assertEquals("Checking…", button())
        assertFalse(service.onStopJob(params(job)))
        assertEquals("Refresh", button())
        done()
        assertFalse(WidgetRefresh.quotasBusy)
        assertNull(shadowOf(app).nextStartedActivity)
    }

    @Test fun completionRestoresTheActionAndFailurePreservesTheLastSuccessfulCheck() {
        Store.connect(app, host)
        val id = overview()
        val ai = launcher.createWidgets(RoomWidget::class.java, R.layout.widget, 1).single()
        val service = Robolectric.buildService(WidgetRefresh::class.java).create().get()
        fun label(view: Int) = launcher.getViewFor(id).findViewById<View>(view).let {
            (if (view == R.id.overview_refresh) it.contentDescription else (it as TextView).text).toString()
        }
        fun check(success: Boolean) {
            tap(id)
            val job = scheduler.allPendingJobs.single()
            lateinit var done: () -> Unit
            assertTrue(service.start(params(job)) { _, finish -> done = finish })
            assertEquals("Checking…", label(R.id.overview_refresh))
            assertEquals("Checking…", label(R.id.overview_stamp))
            assertEquals("Checking…", launcher.getViewFor(ai).findViewById<TextView>(R.id.widget_empty).text)
            if (success) Store.finish(app, host, emptyMap(), null, "0.3.3")
            else Store.finish(app, host, null, "offline")
            done()
            assertEquals("Refresh", label(R.id.overview_refresh))
            assertFalse(WidgetRefresh.quotasBusy)
            assertNull(shadowOf(app).nextStartedActivity)
            scheduler.cancel(job.id)
        }
        Store.setWidgetAppearance(app, WidgetAppearance(WidgetMode.DARK))
        check(true)
        val synced = Store.synced(app)
        assertTrue(synced > 0)
        assertTrue(label(R.id.overview_stamp).startsWith("AI · "))
        check(false)
        assertEquals(synced, Store.synced(app))
        assertEquals("AI · Retry", label(R.id.overview_stamp))
        assertEquals("Refresh failed", launcher.getViewFor(ai).findViewById<TextView>(R.id.widget_empty).text)
        check(true)
        assertNull(Store.error(app))
        assertTrue(label(R.id.overview_stamp).startsWith("AI · "))
    }
}
