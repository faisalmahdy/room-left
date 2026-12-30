package io.github.faisalmahdy.roomleft

import android.app.Application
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
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
class DashboardTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val host = "lab.tail123.ts.net:8443"
    private val now = System.currentTimeMillis()
    private val start = now - 180 * MINUTE

    private fun sample(at: Long, left: Int, name: String = "Home", from: Long = start) =
        JSONObject("""{"id":"codex","label":"$name","checkedAt":$at,"availability":"ready",
            "limits":[{"id":"session","label":"Session","startAt":$from,"resetAt":${from + 300 * MINUTE},
            "left":$left,"pace":"On pace","tick":54.2}],"spend":[{"label":"Cap","value":"Available",
            "lines":["Under the cap"],"notable":false}]}""")

    @Test fun numericHistoryIsBoundedAndIsolatedByWindowSlotLabelAndHost() {
        Store.connect(app, host)
        fun save(row: JSONObject) {
            Store.finish(app, host, mapOf("codex" to row, "codex-work" to sample(now, 77, "Lab")), null)
        }
        fun points() = Store.load(app).first().limits.single().history
        save(sample(now - MINUTE, 44))
        save(sample(now, 42))
        save(sample(now, 42))
        assertEquals(listOf(44, 42), points().map { it.left })
        assertEquals(listOf(77), Store.load(app).last().limits.single().history.map { it.left })
        assertEquals("Under the cap", Store.load(app).first().spend.single().lines.single())
        save(JSONObject("""{"error":"timeout","label":"Home"}"""))
        assertEquals(2, points().size)
        save(sample(now + MINUTE, 41, "New"))
        assertEquals(listOf(41), points().map { it.left })
        save(sample(now + 140 * MINUTE, 90, "New", start + 300 * MINUTE))
        assertEquals(listOf(90), points().map { it.left })
        save(JSONObject("""{"error":"signed_out","label":"New"}"""))
        assertTrue(Store.load(app).first().limits.isEmpty())
        Store.connect(app, "lab2.tail123.ts.net:8443")
        assertTrue(Store.load(app).isEmpty())
        var previous: JSONObject? = null
        repeat(1500) { i ->
            previous = sample(start + i * 12000, 100 - i / 15).also { it.recordHistory(previous) }
        }
        val history = previous!!.getJSONArray("limits").getJSONObject(0).samples()
        assertTrue(history.size in 140..145)
        assertEquals(start, history.first().at)
        assertEquals(start + 1499 * 12000, history.last().at)
    }

    @Test fun scheduleExcludesStaleAndExpiredEntriesAndGroupsSimultaneousEvents() {
        val back = now + 120 * MINUTE
        val r = Reading("codex", "Codex · Private", now,
            listOf(Quota("Session", 0, back), Quota("Pool", 30, back)),
            null, 4, null, availability = "blocked", blockedUntil = back,
            expiries = listOf(now - 1, now + 1, now + 1, now + 1441 * MINUTE))
        val stale = r.copy(id = "codex-2", checkedAt = now - FRESH - 1)
        assertEquals(listOf("2 reset credits expire", "Session, Pool reset"),
            agenda(listOf(stale, r), now).map { it.action })
        assertNull(stale.backAt(now))
        assertNull(r.backAt(back))
        assertNull(r.copy(blockedUntil = null).backAt(now))
        assertEquals("<1%", Quota("Partial", 0, null, reached = false).percentText())
        assertEquals("Codex back in 2h 0m", statusLine(listOf(r), now, true))
        assertEquals("Codex Saved", statusLine(listOf(stale), now, true))
        assertTrue(notices(listOf(stale, r), now, true).first().row === r)
    }

    @Test fun versionBelongsToTheLastSuccessfulSync() {
        Store.connect(app, host)
        fun accept(value: String) {
            var server: String? = null
            val packet = """{"version":1,"serverVersion":"$value","providers":{"codex":{"error":"pending"}}}"""
            val rows = Store.decode(packet, now, { server = it }) { _, _, _, _ -> error("not called") }
            Store.finish(app, host, rows, null, server)
        }
        accept("0.3.0")
        Store.finish(app, host, null, "offline")
        assertEquals("0.3.0", Store.serverVersion(app))
        accept("not a version")
        assertNull(Store.serverVersion(app))
    }

    private fun View.flatten(): List<View> = listOf(this) + if (this is ViewGroup)
        (0 until childCount).flatMap { getChildAt(it).flatten() } else emptyList()

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun dashboardAndHistoryInDarkMode() {
        Store.setWidgetAppearance(app, WidgetAppearance(WidgetMode.DARK, true))
        val controller = Robolectric.buildActivity(MainActivity::class.java).setup()
        val root = controller.get().window.decorView
        fun tapText(label: String) = root.flatten().filterIsInstance<TextView>().first { label in it.text }.performClick()
        fun capture(name: String) {
            root.measure(View.MeasureSpec.makeMeasureSpec(1080, View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(2340, View.MeasureSpec.EXACTLY))
            root.layout(0, 0, 1080, 2340)
            val bitmap = Bitmap.createBitmap(1080, 2340, Bitmap.Config.ARGB_8888)
            root.draw(Canvas(bitmap))
            val file = File("build/reports/phone/$name.png")
            file.parentFile?.mkdirs()
            file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
            bitmap.recycle()
        }
        fun place(tab: Tab) = root.flatten().first { it.contentDescription == tab.title }.performClick()
        tapText("Explore sample")
        capture("overview-dark")
        // The whole home screen in one picture, past what a phone shows at once.
        root.snapshot("home-dark", height = 4150)
        // A row opens in place. Its limits and history need no second page.
        assertFalse(root.flatten().any { it is TextView && "History" in it.text })
        root.flatten().first { it.tag == "claude" }.performClick()
        tapText("History")
        assertTrue(root.flatten().any { it is HistoryPlot })
        capture("details-dark")
        tapText("Close details")
        assertFalse(root.flatten().any { it is HistoryPlot })
        root.flatten().first { it.tag == "claude" }.performClick()
        assertFalse(root.flatten().any { it is TextView && "History" in it.text })
        place(Tab.LIMITS)
        capture("limits-dark")
        tapText("History")
        assertTrue(root.flatten().any { it is HistoryPlot })
        tapText("Close details")
        tapText("Next 24h")
        place(Tab.DATES)
        capture("dates-dark")
        place(Tab.SETTINGS)
        capture("settings-dark")
        place(Tab.GLANCE)
        assertTrue(root.flatten().any { it is DayLine })
        // Back leaves a page for Glance before it leaves the app.
        place(Tab.DATES)
        assertFalse(root.flatten().any { it is DayLine })
        @Suppress("DEPRECATION") controller.get().onBackPressed()
        assertTrue(root.flatten().any { it is DayLine })
        assertTrue(root.flatten().single { it.isSelected }.contentDescription == Tab.GLANCE.title)
        assertFalse(controller.get().isFinishing)
        controller.pause().stop().destroy()
        assertTrue(Store.load(app).isEmpty())
    }
}
