package io.github.faisalmahdy.roomleft

import android.app.Application
import android.app.job.JobScheduler
import android.appwidget.AppWidgetManager
import android.graphics.Bitmap
import android.graphics.Canvas
import java.io.File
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
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
class RoomLeftTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val host = "demo.tail123.ts.net:8443"
    private val now = System.currentTimeMillis()
    private fun reading() = JSONObject("""{"id":"codex","checkedAt":$now,"availability":"ready",
        "limits":[{"label":"Weekly","scope":"account","kind":"weekly","left":76,"resetAt":${now+600000}},
                  {"label":"5-hour","scope":"account","kind":"session","left":14,"resetAt":${now+300000}}],
        "balance":"54 credits","credits":3,"expiries":[${now+3000},${now+4000}]}""")
    private fun save() {
        Store.connect(app, host)
        Store.finish(app, host, mapOf("codex" to reading()), null)
    }

    @Test fun onlyTailscaleHttpsOrigins() {
        assertEquals(host, Store.normalize("https://DEMO.tail123.ts.net/"))
        assertEquals(host, Store.normalize(host))
        for (bad in listOf("demo", "http://$host", "x:pw@$host", "$host/path",
                "demo.tail123.ts.net:99999","x.ts.net", "$host?x", "$host#x", "server.com"))
            assertNull(bad, Store.normalize(bad))
    }

    @Test fun perProviderDecodeIsIsolated() {
        val packet = """{"version":1,"providers":{"codex":{"report":{},"checkedAt":$now,"offsetSecs":25200},
            "grok":{"report":{},"checkedAt":${now+90000},"offsetSecs":3600},
            "claude":{"error":"spent"},"extra":{"name":"not allowed"}}}"""
        val rows = Store.decode(packet, now) { id, _, at, zone ->
            assertEquals("codex", id)
            assertEquals(now, at)
            assertEquals(25200, zone)
            reading().toString()
        }
        assertEquals(3, rows.size)
        assertEquals("spent", rows["claude"]!!.getString("error"))
        assertEquals("unreadable", rows["grok"]!!.getString("error"))
        assertEquals("54 credits", rows["codex"]!!.getString("balance"))
    }

    @Test fun expireLimitsAndUndatedCreditsIndependently() {
        save()
        val entry = Store.load(app).single()
        assertTrue(entry.ready(now))
        assertEquals(14, entry.featured(now, true)?.left)
        assertEquals(76, entry.featured(now + 300000, true)?.left)
        assertFalse(entry.ready(now + 300000))
        assertNull(entry.featured(now + 600000, true))
        assertEquals(3, entry.resets(now))
        assertEquals(2, entry.resets(now + 3000))
        assertEquals(1, entry.resets(now + 4000))
        assertFalse(entry.fresh(now + 16 * MINUTE))
    }

    @Test fun offlineNeverClaimsReadyAndDisconnectClears() {
        save()
        Store.finish(app, host, null, "offline")
        val cached = Store.load(app).single()
        assertFalse(cached.ready(now))
        assertEquals(now, cached.checkedAt)
        assertEquals("54 credits", cached.balance)
        Store.connect(app, "")
        Store.finish(app, host, mapOf("codex" to reading()), null)
        assertTrue(Store.load(app).isEmpty())
        assertNull(Store.error(app))
    }

    @Test fun selectsOnlyAccountWeeksFromCachedAndNewClaudeReports() {
        Store.connect(app, host)
        fun loadWeek(row: String): Reading {
            val data = JSONObject("""{"checkedAt":$now,"limits":[
                {"scope":"model","label":"Weekly · Fable","kind":"weekly","left":2},
                {"scope":"account","label":"5-hour session","kind":"session","left":7},
                $row]}""")
            Store.finish(app, host, mapOf("claude" to data), null)
            return Store.load(app).single()
        }
        assertTrue(Store.claudeWeekly(app))
        for (label in listOf("Weekly", "Weekly · All models")) {
            val cached = loadWeek("""{"scope":"account","label":"$label","left":64}""")
            assertEquals(64, cached.featured(now, true)?.left)
            assertEquals(2, cached.featured(now, false)?.left)
            assertEquals(2, cached.copy(id = "codex").featured(now, true)?.left)
        }
        val zero = loadWeek("""{"scope":"account","kind":"weekly","label":"All models","left":0}""")
        assertEquals(0, zero.featured(now, true)?.left)
        assertNull(loadWeek("""{"scope":"model","label":"Weekly","left":64}""").featured(now, true))
        assertNull(loadWeek("""{"scope":"account","kind":"session","label":"Weekly","left":64}""").featured(now, true))
    }

    @Test fun signOutClearsOldValues() {
        save()
        Store.finish(app, host, mapOf("codex" to JSONObject("""{"error":"signed_out"}""")), null)
        assertNull(Store.load(app).single().balance)
        assertTrue(Store.load(app).single().limits.isEmpty())
    }

    @Test fun schedulesAndCancelsPeriodicChecks() {
        save()
        val scheduler = app.getSystemService(JobScheduler::class.java)!!
        val job = scheduler.allPendingJobs.single()
        assertTrue(job.isPersisted)
        assertEquals(15 * MINUTE, job.intervalMillis)
        Store.setAutomatic(app, false)
        assertTrue(scheduler.allPendingJobs.isEmpty())
    }

    private fun View.labels(): List<TextView> = when (this) {
        is TextView -> listOf(this)
        is ViewGroup -> (0 until childCount).flatMap { getChildAt(it).labels() }
        else -> emptyList()
    }

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun firstFrameShowsTheActualPercentage() {
        for (left in listOf(0, 9, 43, 68, 100)) {
            val meter = Meter(app, left, mint)
            meter.layout(0, 0, 1000, 12)
            val bitmap = Bitmap.createBitmap(1000, 12, Bitmap.Config.ARGB_8888)
            meter.draw(Canvas(bitmap))
            val pixels = (0 until 1000).count { bitmap.getPixel(it, 6) == mint }
            assertEquals(left * 10.0, pixels.toDouble(), 2.0)
            bitmap.recycle()
        }
    }

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun renderSmallPhoneWithSyntheticReadings() {
        val controller = Robolectric.buildActivity(MainActivity::class.java).setup()
        val root = controller.get().window.decorView
        fun snapshot(name: String) {
            root.measure(View.MeasureSpec.makeMeasureSpec(1080, View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(2340, View.MeasureSpec.EXACTLY))
            root.layout(0, 0, 1080, 2340)
            val output = File("build/reports/phone/$name.png")
            output.parentFile?.mkdirs()
            val bitmap = Bitmap.createBitmap(1080, 2340, Bitmap.Config.ARGB_8888)
            root.draw(Canvas(bitmap))
            output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
            bitmap.recycle()
            assertTrue(root.labels().none { it.width == 0 && it.isShown && it.text.isNotBlank() })
        }
        snapshot("connect")
        root.labels().first { it.text.contains("Explore sample") }.performClick()
        snapshot("overview")
        controller.pause().stop().destroy()
    }

    @Test fun sampleModeNeverWritesReadings() {
        val controller = Robolectric.buildActivity(MainActivity::class.java).setup()
        val root = controller.get().window.decorView
        fun find(s: String) = root.labels().first { it.text.contains(s) }
        find("Explore sample").performClick()
        assertTrue(find("3 of 4 ready").isShown)
        find("All quotas").performClick()
        assertFalse(root.labels().any { it.text == "68% left" })
        assertTrue(find("Weekly · All models").isShown)
        assertFalse(root.labels().any { it.text.contains("Fable") })
        find("Widget view").performClick()
        assertTrue(find("Weekly · Fable").isShown)
        find("Resets in").performClick()
        find("Resets at")
        find("Exit preview").performClick()
        find("Connect server")
        assertTrue(Store.load(app).isEmpty())
        controller.pause().stop().destroy()
    }

    @Test fun widgetRendersOnlySavedQuotas() {
        val manager = shadowOf(AppWidgetManager.getInstance(app))
        val id = manager.createWidget(RoomWidget::class.java, R.layout.widget)
        save()
        val view = manager.getViewFor(id)
        val labels = view.labels().map { it.text.toString() }
        assertTrue(labels.toString(), "14%" in labels)
        assertFalse(labels.any { it.contains("54 credits") })
    }

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun launcherRetainsAllProviders() {
        val manager = shadowOf(AppWidgetManager.getInstance(app))
        val id = manager.createWidget(RoomWidget::class.java, R.layout.widget)
        Store.connect(app, host)
        val rows = providers.keys.zip(listOf(43, 0, 9, 61)).associate { (key, left) ->
            key to reading().apply {
                put("id", key)
                getJSONArray("limits").getJSONObject(1).put("left", left)
            }
        }
        Store.finish(app, host, rows, null)
        val view = manager.getViewFor(id)
        view.measure(View.MeasureSpec.makeMeasureSpec(960, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(360, View.MeasureSpec.EXACTLY))
        view.layout(0, 0, 960, 360)
        val labels = view.labels().map { it.text.toString() }
        assertTrue(labels.toString(), labels.containsAll(listOf("76%", "0%", "9%", "61%")))
        assertFalse("43%" in labels)
        Store.setClaudeWeekly(app, false)
        assertEquals("43%", manager.getViewFor(id).findViewById<TextView>(R.id.widget_value).text)
    }
}
