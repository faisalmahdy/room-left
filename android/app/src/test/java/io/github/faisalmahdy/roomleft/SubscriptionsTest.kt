package io.github.faisalmahdy.roomleft

import android.app.AlertDialog
import android.app.Application
import android.app.DatePickerDialog
import android.app.job.JobScheduler
import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog
import java.io.File
import java.time.LocalDate

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
class SubscriptionsTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val host = "demo.tail123.ts.net:8443"
    private val now = System.currentTimeMillis()
    private val today = Subscriptions.today(now)
    private val rows = mapOf(
        "codex" to JSONObject("""{"checkedAt":$now,"label":"Home","availability":"ready",
            "limits":[{"label":"Weekly","left":72,"resetAt":${now + 3600000}}]}"""),
        "codex-work" to JSONObject("""{"label":"Work","error":"signed_out"}"""),
        HIGGSFIELD to JSONObject("""{"checkedAt":$now,"credits":325.5,"plan":"Pro"}""")
    )

    @Test fun calendarKeepsAnchorAndEndDatesSeparateFromResetClocks() {
        fun day(date: String) = LocalDate.parse(date)
        val plan = PlanDate("monthly", day("2027-01-31"))
        assertEquals(plan.date, plan.next(day("2026-09-28")).date)
        assertEquals("Today", plan.next(plan.date).relative)
        assertEquals(day("2027-02-28"), plan.next(day("2027-02-01")).date)
        assertEquals(day("2027-03-31"), plan.next(day("2027-03-01")).date)
        assertEquals(day("2028-02-29"), plan.next(day("2028-02-28")).date)
        assertEquals(day("2030-01-10"), PlanDate("monthly", day("2026-12-10")).next(day("2029-12-31")).date)
        val end = PlanDate("ends", plan.date)
        assertEquals("Tomorrow", end.next(day("2027-01-30")).relative)
        assertEquals("Ends Jan 31, 2027", end.next(end.date).title)
        assertEquals("Ended Jan 31, 2027", end.next(day("2027-05-03")).title)
    }

    @Test fun serverIsFallbackOnlyAndOfflineEditsSurviveSync() {
        Store.connect(app, host)
        val supplied = PlanDate("monthly", today.plusDays(6))
        val changed = PlanDate("ends", today.plusDays(3))
        fun feed(plan: PlanDate) = JSONObject().put(HIGGSFIELD, JSONObject(plan.encode()))
        Store.finish(app, host, rows, null, subscriptions = feed(supplied))
        assertEquals(supplied.next(today), Subscriptions.next(app, HIGGSFIELD, now))
        assertNull(Subscriptions.next(app, "codex", now))
        Store.finish(app, host, null, "offline")
        assertTrue(Subscriptions.save(app, HIGGSFIELD, changed))
        assertTrue(Subscriptions.save(app, "codex-work", supplied))
        Store.finish(app, host, rows, null, subscriptions = feed(supplied))
        assertEquals(changed, Subscriptions.local(app, HIGGSFIELD))
        assertEquals(changed.next(today), Subscriptions.next(app, HIGGSFIELD, now))
        assertEquals(supplied.next(today), Subscriptions.next(app, "codex-work", now))
        assertNull(Subscriptions.next(app, "codex", now))
        assertFalse(Subscriptions.save(app, "codex-another", changed))
        assertTrue(Subscriptions.save(app, HIGGSFIELD, null))
        assertEquals(supplied.next(today), Subscriptions.next(app, HIGGSFIELD, now))
        Store.finish(app, host, rows - "codex-work", null)
        assertNull(Subscriptions.local(app, "codex-work"))
        assertNull(Subscriptions.server(app, HIGGSFIELD))
        assertTrue(Subscriptions.save(app, "codex", changed))
        Store.connect(app, "other.tail123.ts.net:8443")
        Store.finish(app, host, rows, null, subscriptions = feed(supplied))
        assertNull(Subscriptions.next(app, "codex", now))
        assertNull(Subscriptions.next(app, HIGGSFIELD, now))
        assertTrue(app.getSystemService(JobScheduler::class.java)!!.allPendingJobs.isEmpty())
    }

    @Test fun rejectsInvalidDatesAndUnknownAccountsIndependently() {
        Store.connect(app, host)
        val ok = PlanDate("ends", today)
        for (invalid in listOf("""{"kind":"monthly","date":"2027-02-29"}""",
            """{"kind":"monthly","date":"1999-01-01"}""", """{"kind":"yearly","date":"2027-03-04"}""",
            """{"kind":"monthly","date":"2027-03-04","private":"ignored"}""", "{}", "null")) {
            val source = JSONObject("""{"codex":$invalid,"higgsfield":${ok.encode()},"codex-ghost":${ok.encode()}}""")
            Store.finish(app, host, rows, null, subscriptions = source)
            assertNull(Subscriptions.next(app, "codex", now))
            assertNull(Subscriptions.next(app, "codex-ghost", now))
            assertEquals(ok.next(today), Subscriptions.next(app, HIGGSFIELD, now))
        }
    }

    private fun View.labels(): List<TextView> = when (this) {
        is TextView -> listOf(this)
        is ViewGroup -> (0 until childCount).flatMap { getChildAt(it).labels() }
        else -> emptyList()
    }
    private fun View.find(label: String) = labels().first { label in it.text.toString() }
    private fun View.views(): List<View> = listOf(this) + if (this is ViewGroup)
        (0 until childCount).flatMap { getChildAt(it).views() } else emptyList()
    private fun dialog() = ShadowDialog.getLatestDialog() as AlertDialog

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun pickDateOnDatesPageThenClearOnCardWithoutPhoneSync() {
        Store.connect(app, host)
        Store.finish(app, host, rows, null)
        val stamp = Store.synced(app)
        val screen = Robolectric.buildActivity(MainActivity::class.java).setup()
        val root = screen.get().window.decorView
        fun place(tab: Tab) = assertTrue(root.views().first { it.contentDescription == tab.title }.performClick())
        fun texts() = root.labels().map { it.text.toString() }
        // Credits read as an amount on every page, never as a share.
        val line = root.findViewWithTag<View>(HIGGSFIELD)
        assertTrue(line.labels().any { it.text == "Credits" })
        assertFalse(line.labels().any { "%" in it.text })
        assertTrue("No refills or renewals this week." in texts())
        place(Tab.LIMITS)
        val higgs = root.findViewWithTag<View>(HIGGSFIELD)
        assertTrue(higgs.labels().any { it.text == "credits left" })
        assertFalse(higgs.labels().any { "%" in it.text })
        place(Tab.DATES)
        assertTrue(texts().containsAll(listOf("Dates", "No date set", "Higgsfield")))
        assertTrue(listOf("Home", "Work").all { name -> texts().any { name in it } })
        assertFalse("Upcoming" in texts())
        assertTrue(root.findViewWithTag<View>(HIGGSFIELD).performClick())
        fun form() = dialog().window!!.decorView
        assertTrue(form().find("Renews monthly").performClick())
        val picker = dialog() as DatePickerDialog
        val day = today.plusDays(5)
        picker.updateDate(day.year, day.monthValue - 1, day.dayOfMonth)
        assertTrue(picker.getButton(AlertDialog.BUTTON_POSITIVE).performClick())
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()
        val plan = PlanDate("monthly", day)
        assertEquals(plan, Subscriptions.local(app, HIGGSFIELD))
        // The page itself is the list, so the new date shows without another tap.
        assertTrue("Upcoming" in texts())
        assertTrue(root.findViewWithTag<View>(HIGGSFIELD).labels().any { plan.next(today).label in it.text })
        root.measure(View.MeasureSpec.makeMeasureSpec(1080, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(2340, View.MeasureSpec.EXACTLY))
        root.layout(0, 0, 1080, 2340)
        val output = File("build/reports/phone/subscriptions.png")
        output.parentFile?.mkdirs()
        val bitmap = Bitmap.createBitmap(1080, 2340, Bitmap.Config.ARGB_8888)
        root.draw(Canvas(bitmap))
        output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        bitmap.recycle()
        // The same date marks its day on the home screen.
        place(Tab.GLANCE)
        assertTrue(texts().any { "Higgsfield renews" in it })
        assertFalse("No refills or renewals this week." in texts())
        place(Tab.LIMITS)
        assertTrue(root.findViewWithTag<View>(HIGGSFIELD).find("Renews").performClick())
        assertTrue(form().find("Clear date").performClick())
        assertNull(Subscriptions.next(app, HIGGSFIELD, now))
        assertEquals(stamp, Store.synced(app))
        assertFalse(Store.automatic(app))
        screen.pause().stop().destroy()
    }
}
