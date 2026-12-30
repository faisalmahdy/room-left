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

    private fun receiveBalance(entry: String, codex: Boolean = false) {
        val other = if (codex) ""","codex":{"checkedAt":$now,"offsetSecs":0,"report":{}}""" else ""
        val body = """{"version":1,"providers":{"higgsfield":$entry$other}}"""
        val rows = Store.decode(body, now) { id, _, _, _ ->
            assertEquals("codex", id)
            reading().toString()
        }
        Store.finish(app, host, rows, null, "0.3.1")
    }

    @Test fun subscriptionIsIsolatedFromQuotasAndClearedOnRemovalOrHostChange() {
        Store.connect(app, host)
        val entry = """{"checkedAt":$now,"report":{"credits":12.34000015258789,"plan":"Standby",
            "email":"private@example.test","name":"secret"},"label":"private"}"""
        receiveBalance(entry, true)
        assertEquals(listOf("codex"), Store.load(app).map { it.id })
        assertEquals(Higgsfield(12.34, "Standby", now, null), Store.higgsfield(app))
        val prefs = app.getSharedPreferences("roomleft", 0)
        val json = JSONObject(prefs.getString(HIGGSFIELD, null)!!)
        assertEquals(setOf("checkedAt", "credits", "plan"), json.keys().asSequence().toSet())
        assertFalse(Store.higgsfield(app)!!.fresh(now + FRESH + 1))
        Store.finish(app, host, null, "offline")
        assertFalse(Store.higgsfield(app)!!.fresh(now))
        receiveBalance("""{"error":"timeout"}""", true)
        assertEquals(Higgsfield(12.34, "Standby", now, "timeout"), Store.higgsfield(app))
        assertTrue(app.subscriptionCard(Store.higgsfield(app)!!, now).labels().any { "Saved" in it.text })
        for (problem in listOf("signed_out", "choose_workspace", "missing")) {
            receiveBalance(entry)
            receiveBalance("""{"error":"$problem"}""")
            assertNull(Store.higgsfield(app)!!.credits)
        }
        receiveBalance(entry)
        save()
        assertNull(Store.higgsfield(app))
        receiveBalance(entry)
        Store.finish(app, host, emptyMap(), null, "0.3.1")
        assertNull(Store.higgsfield(app))
        receiveBalance(entry)
        Store.connect(app, "other.tail123.ts.net:8443")
        assertNull(Store.higgsfield(app))
    }

    @Test fun creditOnlyDashboardDisplaysZeroAndRejectsInvalidReports() {
        Store.connect(app, host)
        Store.setAutomatic(app, false)
        for (amount in listOf("-1", "true", "null", "\"20\"")) {
            receiveBalance("""{"checkedAt":$now,"report":{"credits":$amount}}""")
            assertEquals("unreadable", Store.higgsfield(app)!!.issue)
        }
        receiveBalance("""{"checkedAt":${now + 2 * MINUTE},"report":{"credits":1}}""")
        assertEquals("unreadable", Store.higgsfield(app)!!.issue)
        receiveBalance("""{"checkedAt":$now,"report":{"credits":0,"plan":"private@example.test"}}""")
        assertEquals(Higgsfield(0.0, null, now, null), Store.higgsfield(app))
        assertTrue(Store.load(app).isEmpty())
        val controller = Robolectric.buildActivity(MainActivity::class.java).setup()
        val root = controller.get().window.decorView
        fun labels() = root.labels().map { it.text.toString() }
        assertTrue(labels().containsAll(listOf("Plenty of room", "Higgsfield", "0", "Credits")))
        assertFalse(labels().any { "No AI accounts" in it || "ready" in it })
        root.place(Tab.LIMITS)
        assertTrue(labels().containsAll(listOf("Connected", "Higgsfield", "0", "credits left")))
        assertFalse(labels().any { "No AI accounts" in it || "ready" in it || "Next 24h" in it })
        controller.pause().stop().destroy()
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

    @Test fun codexSubscriptionsKeepIndependentLabelsQuotasAndHistory() {
        Store.connect(app, host)
        Store.setAutomatic(app, false)
        val packet = """{"version":1,"providers":{
            "codex-work":{"label":"Studio","report":{"left":81},"checkedAt":$now,"offsetSecs":0},
            "codex":{"label":"Personal","report":{"left":22},"checkedAt":$now,"offsetSecs":0}}}"""
        val rows = Store.decode(packet, now) { id, report, _, _ ->
            assertEquals("codex", id)
            val left = JSONObject(report).getInt("left")
            """{"id":"codex","checkedAt":$now,"availability":"ready",
                "limits":[{"label":"Weekly","left":$left}],"balance":"$left credits"}"""
        }
        assertEquals(listOf("codex", "codex-work"), rows.keys.toList())
        assertEquals("codex-work", rows.getValue("codex-work").getString("id"))
        Store.finish(app, host, rows, null)
        val saved = Store.load(app)
        assertEquals(listOf("Codex 1 · Personal", "Codex 2 · Studio"), saved.map { it.name })
        assertEquals(listOf(22, 81), saved.map { it.featured(now, true)?.left })
        assertEquals(listOf("22 credits", "81 credits"), saved.map { it.balance })
        assertEquals(R.drawable.logo_codex, logoResource(saved.last().id))
        val controller = Robolectric.buildActivity(MainActivity::class.java).setup()
        val root = controller.get().window.decorView
        fun labels() = root.labels().map { it.text.toString() }
        assertTrue(labels().containsAll(listOf("Codex Personal", "Codex Studio", "22%", "81%", "2 of 2")))
        root.place(Tab.LIMITS)
        assertTrue(labels().containsAll(listOf("Codex 1 · Personal", "Codex 2 · Studio", "22% left", "81% left")))
        controller.pause().stop().destroy()

        fun update(error: String, label: String = "Studio"): List<Reading> {
            val failure = JSONObject().put("error", error).put("label", label)
            Store.finish(app, host, rows + ("codex-work" to failure), null)
            return Store.load(app)
        }
        assertEquals("81 credits", update("timeout").last().balance)
        assertFalse(Store.load(app).last().fresh(now))
        assertTrue(Store.load(app).first().fresh(now))
        assertNull(update("timeout", "New job").last().balance)
        Store.finish(app, host, rows, null)
        assertNull(update("signed_out").last().balance)
        assertEquals("22 credits", Store.load(app).first().balance)
        Store.finish(app, host, rows - "codex-work", null)
        assertEquals("Codex · Personal", Store.load(app).single().name)
        assertFalse(app.getSharedPreferences("roomleft", 0).contains("codex-work"))
        assertFalse(Store.automatic(app))
    }

    @Test fun rejectUnknownSlotsAndDoNotSaveUnsafeLabelsOrPayloads() {
        val encoded = JSONObject()
        fun row(label: Any) = JSONObject().put("label", label).put("error", "pending")
            .put("report", JSONObject().put("accountId", "DO NOT SAVE"))
        for (key in listOf("host", "automatic", "codex-", "codex-../other", "codex-X", "codex-_work",
                "codex-" + "x".repeat(33), "other-work")) encoded.put(key, row("Bad key"))
        encoded.put("codex", row("person@example.test"))
        encoded.put("codex-a", row("Account\u202e12"))
        encoded.put("codex-b", row(JSONObject().put("email", "DO NOT SAVE")))
        encoded.put("codex-c", row("Z".repeat(25)))
        encoded.put("codex-d", row("Team (2)"))
        encoded.put("codex-e", row("Over limit"))
        val rows = Store.decode(JSONObject().put("version", 1).put("providers", encoded).toString(), now) {
                _, _, _, _ -> error("Error envelopes must not invoke the native reader") }
        assertEquals(listOf("codex", "codex-a", "codex-b", "codex-c", "codex-d"), rows.keys.toList())
        assertFalse(rows.toString().contains("DO NOT SAVE"))
        Store.connect(app, host)
        Store.finish(app, host, rows, null)
        assertEquals(listOf("Codex 1", "Codex 2", "Codex 3", "Codex 4", "Codex 5 · Team (2)"),
            Store.load(app).map { it.name })
        assertEquals(host, Store.host(app))
        Store.connect(app, "")
        assertTrue(Store.load(app).isEmpty())
    }

    @Test fun everyProviderRoutesSubscriptionsToItsOwnParserAndStorage() {
        Store.connect(app, host)
        Store.setAutomatic(app, false)
        val encoded = JSONObject()
        // Reuse the same account slug for each provider; neither the slug nor the
        // nickname alone should ever identify a reading.
        for (provider in providers.keys.reversed()) {
            for (id in listOf("$provider-work", provider)) {
                val isExtra = id != provider
                encoded.put(id, JSONObject().put("checkedAt", now).put("offsetSecs", 0)
                    .put("label", if (isExtra) "Studio" else "Home")
                    .put("report", JSONObject().put("slot", id)))
            }
        }
        val packet = JSONObject().put("version", 1).put("providers", encoded).toString()
        val calls = mutableListOf<String>()
        val rows = Store.decode(packet, now) { provider, report, _, _ ->
            calls.add(provider)
            val id = JSONObject(report).getString("slot")
            val extra = id.endsWith("-work")
            reading().apply {
                put("id", provider)
                put("balance", "Balance for $id")
                put("credits", if (extra) 6 else 3)
                getJSONArray("limits").getJSONObject(0).put("left", if (extra) 45 else 76)
            }.toString()
        }
        assertEquals(providers.keys.flatMap { listOf(it, it) }, calls)
        Store.finish(app, host, rows, null)
        val saved = Store.load(app)
        assertEquals(providers.keys.flatMap { listOf(it, "$it-work") }, saved.map { it.id })
        for ((i, row) in saved.withIndex()) {
            val base = providers.keys.elementAt(i / 2)
            val extra = i % 2 == 1
            assertEquals(providerOf(row.id), base)
            assertEquals(logoResource(base), logoResource(row.id))
            assertEquals(if (extra) 2 else 1, row.accountNumber)
            assertEquals(providers[base] + if (extra) " 2 · Studio" else " 1 · Home", row.name)
            assertEquals("Balance for ${row.id}", row.balance)
            assertEquals(if (extra) 5 else 2, row.resets(now + 3_000))
            assertEquals(14, row.featured(now, false)?.left)
            assertEquals(if (base == "claude") (if (extra) 45 else 76) else 14, row.featured(now, true)?.left)
        }
        // Failures, sign-out and account removal must be scoped to a single entry.
        fun issue(error: String) = JSONObject().put("error", error).put("label", "Studio")
        Store.finish(app, host, rows - "antigravity-work" + mapOf(
            "grok-work" to issue("signed_out"), "claude-work" to issue("timeout")
        ), null)
        val after = Store.load(app).associateBy { it.id }
        assertFalse("antigravity-work" in after)
        assertNull(after.getValue("antigravity").accountNumber)
        assertNull(after.getValue("grok-work").balance)
        assertEquals("Balance for grok", after.getValue("grok").balance)
        assertEquals("Balance for claude-work", after.getValue("claude-work").balance)
        assertFalse(after.getValue("claude-work").fresh(now))
        assertTrue(after.getValue("claude").fresh(now))
        assertEquals("Balance for codex-work", after.getValue("codex-work").balance)
    }

    @Test fun additionalAccountLimitIsSharedAndAllBaseProvidersSurvive() {
        val encoded = JSONObject()
        for (provider in providers.keys) {
            for (suffix in listOf("", "-left", "-right", "-Invalid", "-../../bad"))
                encoded.put(provider + suffix, JSONObject().put("error", "pending"))
        }
        val packet = JSONObject().put("version", 1).put("providers", encoded).toString()
        val keys = Store.decode(packet, now) { _, _, _, _ -> error("No reports") }.keys
        assertEquals(8, keys.size)
        assertTrue(keys.containsAll(providers.keys))
        assertTrue(keys.all { it in providers || it.endsWith("-left") || it.endsWith("-right") })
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

    @Test fun upgradingSnapshotOnlySyncDoesNotOptIntoRunningProviderChecks() {
        save()
        val scheduler = app.getSystemService(JobScheduler::class.java)!!
        Store.setAutomatic(app, true)
        assertEquals(1, scheduler.allPendingJobs.size)
        app.getSharedPreferences("roomleft", Application.MODE_PRIVATE).edit()
            .remove("autoSubscriptions").putBoolean("automatic", true).apply()
        RoomWidget().onReceive(app, android.content.Intent(android.content.Intent.ACTION_MY_PACKAGE_REPLACED))
        assertFalse(Store.automatic(app))
        assertFalse(Store.devicesAutomatic(app))
        assertTrue(scheduler.allPendingJobs.isEmpty())
        assertEquals(host, Store.host(app))
        assertEquals("codex", Store.load(app).single().id)
    }

    @Test fun schedulesAndCancelsPeriodicChecks() {
        save()
        val scheduler = app.getSystemService(JobScheduler::class.java)!!
        assertFalse(Store.automatic(app))
        assertFalse(Store.devicesAutomatic(app))
        assertTrue(scheduler.allPendingJobs.isEmpty())
        Store.setAutomatic(app, true)
        val job = scheduler.allPendingJobs.single()
        assertTrue(job.isPersisted)
        assertEquals(15 * MINUTE, job.intervalMillis)
        Store.setAutomatic(app, false)
        assertTrue(scheduler.allPendingJobs.isEmpty())
        Store.setDevicesAutomatic(app, true)
        assertTrue(scheduler.allPendingJobs.isEmpty())
        Store.setSharing(app, host, true)
        assertEquals(1, scheduler.allPendingJobs.size)
        assertFalse(Store.automatic(app))
        Store.setSharing(app, host, false)
        assertTrue(scheduler.allPendingJobs.isEmpty())
    }

    private fun View.labels(): List<TextView> = when (this) {
        is TextView -> listOf(this)
        is ViewGroup -> (0 until childCount).flatMap { getChildAt(it).labels() }
        else -> emptyList()
    }
    private fun View.views(): List<View> = listOf(this) + if (this is ViewGroup)
        (0 until childCount).flatMap { getChildAt(it).views() } else emptyList()
    /** Taps a place in the bottom bar. */
    private fun View.place(tab: Tab) = assertTrue(views().first { it.contentDescription == tab.title }.performClick())

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun firstFrameShowsTheActualPercentage() {
        for (left in listOf(0, 9, 43, 68, 100)) {
            val meter = PaceBar(app, left, app.palette.healthy)
            meter.layout(0, 0, 1000, 12)
            val bitmap = Bitmap.createBitmap(1000, 12, Bitmap.Config.ARGB_8888)
            meter.draw(Canvas(bitmap))
            val pixels = (0 until 1000).count { bitmap.getPixel(it, 6) == app.palette.healthy }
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
        assertTrue(find("3 of 4").isShown)
        assertTrue(find("ready now").isShown)
        // Made-up machines stand in for the real ones. Nothing samples this phone.
        assertTrue(find("Work laptop").isShown)
        root.views().first { it.contentDescription == "Refresh" }.performClick()
        assertNull(PhoneWidget.saved(app))
        root.place(Tab.LIMITS)
        find("All quotas").performClick()
        assertFalse(root.labels().any { it.text == "68% left" })
        assertTrue(find("Weekly · All models").isShown)
        assertFalse(root.labels().any { it.text.contains("Fable") })
        find("Widget view").performClick()
        assertTrue(find("Weekly · Fable").isShown)
        find("Resets in").performClick()
        find("Resets at")
        root.place(Tab.DATES)
        find("Connect a server to set them")
        root.place(Tab.SETTINGS)
        assertFalse(root.labels().any { it.text.contains("Auto-refresh") })
        find("Exit preview").performClick()
        find("Connect server")
        assertTrue(Store.load(app).isEmpty())
        assertNull(Store.capacityHost(app))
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
