package io.github.faisalmahdy.roomleft

import android.app.Application
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Parcel
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.RemoteViews
import android.widget.TextView
import java.io.File
import java.time.LocalDateTime
import java.time.ZoneId
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class OverviewWidgetTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val now = LocalDateTime.of(2026, 12, 30, 9, 41).atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
    private val today = Subscriptions.today(now)
    private fun space(free: Double, total: Long) = Capacity(total shl 30, (free * (1L shl 30)).toLong())

    private fun example(alerts: Boolean = true) = Overview(
        ai = listOf(
            if (alerts) OverviewAI("codex", "Codex Personal", "0%", "Jan 1", 0, low = true,
                out = true, back = "10:29", elapsed = 84, soon = true)
            else OverviewAI("codex", "Codex Personal", "56%", "11:41", 56),
            OverviewAI("codex-work", "Codex Work", "72%", "Jan 4", 72),
            OverviewAI("claude", "Claude · Weekly", "43%", "Jan 3", 43, title = "Claude"),
            OverviewAI("grok", "Grok", "62%", "Thu 14:20", 62),
            OverviewAI("antigravity", "Antigravity", if (alerts) "9%" else "91%", "Jan 7",
                if (alerts) 9 else 91, low = alerts),
            OverviewAI(HIGGSFIELD, "Higgsfield", "574 cr", "Renews Jan 6")
        ),
        devices = listOf(
            OverviewDevice(null, "S24 Ultra", "phone", "", space(4.0, 12), space(84.0, 256)),
            OverviewDevice("one", "ThinkPad", "laptop", "blue",
                space(if (alerts) 2.5 else 12.5, 32), space(127.0, 512), lowRam = alerts, cpu = 71),
            OverviewDevice("two", "Omarchy", "drive", "violet", space(7.0, 16), space(96.0, 256), cpu = 12)
        ),
        stamp = "AI · 09:41"
    )

    private fun summary(alerts: Boolean = true) = Glance(
        if (alerts) Verdict("Use Grok first", "Refills tomorrow, partly unused.", "Grok", Tone.GOOD, "grok")
        else Verdict("Plenty of room", "Nothing needs you."),
        ready = if (alerts) 4 else 5, total = 5, first = if (alerts) "grok" else null,
        today = if (!alerts) emptyList() else listOf(
            Moment(now + 48 * MINUTE, "codex", "Codex Personal is back"),
            Moment(now + 154 * MINUTE, "claude", "Claude 5-hour refills"),
            Moment(now + 204 * MINUTE, "codex", "1 Codex Personal reset credit expires", true),
            Moment(now + 540 * MINUTE, "antigravity", "Antigravity Gemini · 5h refills")),
        week = (0L..7L).map { day ->
            Day(today.plusDays(day), when (day) {
                1L -> listOf(DayMark("grok", "Grok refills"))
                3L -> listOf(DayMark("claude", "Claude refills"), DayMark("codex-work", "Codex Work refills"))
                4L -> listOf(DayMark("antigravity", "Antigravity refills"))
                5L -> listOf(DayMark("codex", "Codex Personal ends", true))
                7L -> listOf(DayMark(HIGGSFIELD, "Higgsfield renews"))
                else -> emptyList()
            })
        }
    )
    private val quietWeek get() = summary(false).week.map { it.copy(marks = emptyList()) }

    private fun sizes(data: Overview = example(), glance: Glance = summary()) =
        OverviewWidgetLayout(app, data, glance, now).layouts()
    private fun layout(data: Overview = example(), glance: Glance = summary(), width: Int = 320, height: Int = 360) =
        RoomWidget.forSize(sizes(data, glance), width, height)
    private fun View.children(id: Int) = findViewById<ViewGroup>(id).let { group ->
        (0 until group.childCount).map { group.getChildAt(it) }
    }
    private fun View.rows() = children(R.id.overview_rows)
    private fun View.entries() = rows().filter { it.id == R.id.overview_row }
    private fun View.text(id: Int) = findViewById<TextView>(id).text.toString()
    private fun View.color(id: Int) = findViewById<TextView>(id).currentTextColor
    private fun View.shown(id: Int) = findViewById<View>(id).visibility == View.VISIBLE
    private fun View.tap(): Intent {
        assertTrue(performClick())
        return shadowOf(app).nextStartedActivity
    }

    private fun View.render(width: Int, height: Int, name: String) {
        val w = app.dp(width)
        val h = app.dp(height)
        measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY))
        layout(0, 0, w, h)
        val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        draw(Canvas(bitmap))
        val output = File("build/reports/phone/widget-overview-$name-$width-$height.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        bitmap.recycle()
        val section = findViewById<ViewGroup>(R.id.overview_rows)
        assertTrue(section.bottom <= h)
        for (child in rows()) {
            assertTrue(child.bottom <= section.height)
            assertTrue("Clipped a row at $width × $height", child.height >= app.dp(18))
        }
        // Whatever shows below the rows is whole.
        for (band in listOf(R.id.overview_today, R.id.overview_week)) {
            if (shown(band)) assertTrue("Clipped a band at $width × $height",
                findViewById<View>(band).bottom <= h - app.dp(6))
        }
    }

    @Test fun bothThemesFitSixSubscriptionsAndThreeDevicesAndCompactViewKeepsBothSections() {
        for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            Store.setWidgetAppearance(app, WidgetAppearance(mode))
            for (alerts in listOf(true, false)) {
                val state = if (alerts) "alerts" else "quiet"
                val data = example(alerts)
                val sizes = sizes(data, summary(alerts))
                for ((w, h) in listOf(240 to 180, 320 to 360, 360 to 460)) {
                    val root = RoomWidget.forSize(sizes, w, h).apply(app, FrameLayout(app))
                    root.render(w, h, "$mode-$state")
                    val headers = root.rows().filter { it.id == R.id.overview_columns }
                    val rows = root.entries()
                    assertEquals(2, headers.size)
                    assertEquals(data.stamp, root.text(R.id.overview_stamp))
                    assertEquals(if (alerts) "Use Grok first" else "Plenty of room", root.text(R.id.overview_verdict))
                    if (w == 240) {
                        assertTrue(headers.all { it.text(R.id.overview_section).contains("+") })
                        assertEquals(3, rows.size)
                        assertEquals("S24 Ultra", rows.last().text(R.id.overview_name))
                        // The one machine shown is the phone, which reports no CPU. No column for it.
                        assertFalse(headers.last().shown(R.id.overview_extra_title))
                        assertFalse(rows.last().shown(R.id.overview_extra))
                        assertFalse(root.shown(R.id.overview_today))
                        assertFalse(root.shown(R.id.overview_week))
                    } else {
                        assertEquals(9, rows.size)
                        assertEquals(5, rows.count { it.findViewById<View>(R.id.overview_bar).visibility == View.VISIBLE })
                        assertEquals("574 cr", rows[5].text(R.id.overview_first))
                        assertEquals("Renews Jan 6", rows[5].text(R.id.overview_second))
                        assertEquals("84 / 256", rows[6].text(R.id.overview_second))
                        // Today needs something to happen. The week comes once there is room for it.
                        assertEquals(alerts, root.shown(R.id.overview_today))
                        assertEquals(h == 460, root.shown(R.id.overview_week))
                    }
                }
            }
        }
    }

    @Test fun sentenceRowsPinsAndDaysOpenWhatTheyNameAndOnlyRefreshStaysOnTheHomeScreen() {
        val root = layout(height = 460).apply(app, FrameLayout(app))
        assertEquals(MainActivity::class.java.name, root.tap().component?.className)
        assertEquals("grok", root.findViewById<View>(R.id.overview_verdict).tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals("grok", root.findViewById<View>(R.id.overview_note).tap().getStringExtra(RoomWidget.ACCOUNT))
        val entries = root.entries()
        assertEquals("codex", entries[0].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals("codex-work", entries[1].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals(HIGGSFIELD, entries[5].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals(DevicesActivity::class.java.name, entries.last().tap().component?.className)
        val pins = root.children(R.id.overview_pins).filter { it.isClickable }
        assertEquals(listOf("codex", "claude", "codex", "antigravity"), pins.map { it.tap().getStringExtra(RoomWidget.ACCOUNT) })
        val days = root.children(R.id.overview_days)
        assertEquals(8, days.size)
        assertEquals(listOf("grok", "claude", "antigravity", "codex", HIGGSFIELD),
            days.filter { it.isClickable }.map { it.tap().getStringExtra(RoomWidget.ACCOUNT) })
        val button = root.findViewById<View>(R.id.overview_refresh)
        assertEquals("Refresh", button.contentDescription)
        assertTrue(button.performClick())
        assertNull(shadowOf(app).nextStartedActivity)
        val check = shadowOf(app).broadcastIntents.last { it.action == WidgetRefresh.OVERVIEW }
        assertEquals(OverviewWidget::class.java.name, check.component?.className)
        assertFalse(app.packageManager.getReceiverInfo(check.component!!, 0).exported)
        // A sentence about a machine leads to Devices.
        val machine = summary().copy(verdict = Verdict("ThinkPad is low on memory", "The rest has room.",
            "low on memory", Tone.WARN, "one", true))
        val low = layout(glance = machine).apply(app, FrameLayout(app))
        assertEquals(DevicesActivity::class.java.name,
            low.findViewById<View>(R.id.overview_verdict).tap().component?.className)
    }

    @Test fun sentenceTakesTheColorOfItsNewsAndTheRowItNamesStandsOut() {
        Store.setWidgetAppearance(app, WidgetAppearance(WidgetMode.DARK))
        val root = layout().apply(app, FrameLayout(app))
        val rows = root.entries()
        val mint = rows[0].color(R.id.overview_second)
        assertEquals(mint, root.color(R.id.overview_verdict))
        assertEquals("Refills tomorrow, partly unused.", root.text(R.id.overview_detail))
        // Out, and back within the hour: the wait is the one green thing in the row.
        assertEquals("Out", rows[0].text(R.id.overview_first))
        assertEquals("10:29", rows[0].text(R.id.overview_second))
        assertEquals("Codex Personal, out. Back 10:29", rows[0].contentDescription)
        assertNotEquals(mint, rows[1].color(R.id.overview_second))
        assertEquals(rows[0].color(R.id.overview_first), rows[4].color(R.id.overview_first))
        assertNotEquals(rows[0].color(R.id.overview_first), rows[1].color(R.id.overview_first))
        assertEquals("Grok, 62% left. Resets Thu 14:20. Use first", rows[3].contentDescription)
        assertEquals(listOf(3), rows.indices.filter { rows[it].background != null })
        val critical = rows[0].color(R.id.overview_first)
        fun title(verdict: Verdict) = layout(glance = summary().copy(verdict = verdict)).apply(app, FrameLayout(app))
            .color(R.id.overview_verdict)
        assertEquals(critical, title(Verdict("Codex Personal is back at 10:29", "", "10:29", Tone.BAD, "codex")))
        assertEquals(rows[7].color(R.id.overview_first),
            title(Verdict("ThinkPad is low on memory", "", "low on memory", Tone.WARN, "one", true)))
        assertEquals(rows[1].color(R.id.overview_name), title(Verdict("Plenty of room", "Nothing needs you.")))
    }

    @Test fun cpuGetsAColumnOnlyWhenAMachineReportsIt() {
        val root = layout().apply(app, FrameLayout(app))
        val header = root.rows().last { it.id == R.id.overview_columns }
        assertEquals(listOf("Devices · GiB free", "CPU", "RAM", "Disk"), listOf(R.id.overview_section,
            R.id.overview_extra_title, R.id.overview_first_title, R.id.overview_second_title).map { header.text(it) })
        val rows = root.entries()
        assertEquals(listOf("—", "71%", "12%"), rows.takeLast(3).map { it.text(R.id.overview_extra) })
        assertTrue(rows.takeLast(3).all { it.shown(R.id.overview_extra) })
        assertTrue(rows.take(6).none { it.shown(R.id.overview_extra) })
        assertEquals("ThinkPad. CPU 71% busy. RAM free 2.5 / 32 GiB. Disk free 127 / 512 GiB", rows[7].contentDescription)
        val busy = example().let { it.copy(devices = it.devices.map { d -> d.copy(cpu = d.cpu?.let { 96 }) }) }
        val hot = layout(busy).apply(app, FrameLayout(app)).entries()
        assertEquals(hot[7].color(R.id.overview_first), hot[7].color(R.id.overview_extra))
        assertNotEquals(hot[6].color(R.id.overview_first), hot[7].color(R.id.overview_extra))
        // Phones and older servers send none. The two columns keep their full names.
        val plain = example().let { it.copy(devices = it.devices.map { d -> d.copy(cpu = null) }) }
        val old = layout(plain).apply(app, FrameLayout(app))
        val columns = old.rows().last { it.id == R.id.overview_columns }
        assertFalse(columns.shown(R.id.overview_extra_title))
        assertEquals(listOf("Devices · GiB", "RAM free", "Disk free"), listOf(R.id.overview_section,
            R.id.overview_first_title, R.id.overview_second_title).map { columns.text(it) })
        assertTrue(old.entries().none { it.shown(R.id.overview_extra) })
    }

    @Test fun rowsComeFirstThenTodayThenTheWeek() {
        val heights = sizes().keys.map { it.height.toInt() }
        assertEquals(heights.sorted(), heights)
        fun at(height: Int) = layout(height = height).apply(app, FrameLayout(app))
        val all = heights[heights.size - 3]
        assertEquals(9, at(all).entries().size)
        assertFalse(at(all).shown(R.id.overview_today))
        assertTrue(at(heights[heights.size - 2]).shown(R.id.overview_today))
        assertFalse(at(heights[heights.size - 2]).shown(R.id.overview_week))
        val full = at(heights.last())
        assertTrue(full.shown(R.id.overview_today) && full.shown(R.id.overview_week))
        assertEquals(9, full.entries().size)
        assertTrue(full.text(R.id.overview_today_next).startsWith("10:29 Codex Personal is back  ·  12:15 Claude 5-hour refills  ·  "))
        assertEquals("Tomorrow  ·  Grok refills", full.text(R.id.overview_week_next))
        // Twelve places, soonest on the left. Two events in one hour sit side by side.
        val pins = full.children(R.id.overview_pins)
        assertEquals(12, pins.size)
        assertEquals(listOf(1, 3, 4, 7), pins.indices.filter { pins[it].isClickable })
        assertEquals("13:05, 1 Codex Personal reset credit expires", pins[4].contentDescription)
        val days = full.children(R.id.overview_days)
        assertEquals("Today", days[0].text(R.id.overview_day_name))
        assertEquals(today.dayOfMonth.toString(), days[0].text(R.id.overview_day_number))
        assertTrue(days[0].shown(R.id.overview_day_none))
        assertTrue(days[3].shown(R.id.overview_day_first) && days[3].shown(R.id.overview_day_second))
        assertFalse(days[1].shown(R.id.overview_day_second))
        // The day a plan ends is the one that stands out.
        assertNotEquals(days[4].color(R.id.overview_day_number), days[5].color(R.id.overview_day_number))
        assertEquals("Fri 1, Antigravity refills".substringAfter(", "), days[4].contentDescription.toString().substringAfter(", "))
        // Few rows leave room for both at the smallest size.
        val small = example().let { it.copy(ai = it.ai.take(1), devices = emptyList()) }
        val least = layout(small, summary(), 240, 180).apply(app, FrameLayout(app))
        assertEquals(1, least.entries().size)
        assertTrue(least.shown(R.id.overview_today))
        least.render(240, 180, "one-account")
    }

    @Test fun reapplyRemovesWhatPassedAndReclaimsSpaceWithoutLosingSavedStatus() {
        val root = layout(height = 460).apply(app, FrameLayout(app))
        assertEquals(9, root.entries().size)
        assertTrue(root.shown(R.id.overview_today) && root.shown(R.id.overview_week))
        assertEquals(1, root.entries().count { it.background != null })
        val saved = example(false).devices[1].copy(state = "Saved", cpu = null)
        val quiet = example(false).copy(devices = listOf(saved))
        val calm = summary(false).copy(week = quietWeek)
        layout(quiet, calm, 240, 180).reapply(app, root)
        assertFalse(root.shown(R.id.overview_today))
        assertFalse(root.shown(R.id.overview_week))
        assertEquals("Plenty of room", root.text(R.id.overview_verdict))
        assertEquals(3, root.entries().size)
        assertTrue(root.entries().none { it.background != null })
        val row = root.entries().last()
        assertEquals("Saved", row.text(R.id.overview_state))
        assertFalse(row.shown(R.id.overview_extra))
        assertEquals(row.color(R.id.overview_state), row.color(R.id.overview_first))
        val nothing = Glance(Verdict("Refresh to see your room", "Subscriptions and devices, in one look."),
            null, 0, null, emptyList(), quietWeek)
        layout(Overview(emptyList(), emptyList()), nothing).reapply(app, root)
        assertTrue(root.rows().isEmpty())
        assertTrue(root.shown(R.id.overview_empty))
        assertEquals("Refresh to see your room", root.text(R.id.overview_verdict))
    }

    @Test fun launcherAlternativesStayBoundedWithManyAccountsAndDevices() {
        val data = example()
        val many = data.copy(
            ai = List(20) { data.ai.first().copy(id = "codex-$it") },
            devices = List(20) { data.devices[1].copy(id = "peer-$it") }
        )
        val crowded = summary().copy(today = List(20) { summary().today[it % 4].copy(at = now + (it + 1) * 20 * MINUTE) })
        for (snapshot in listOf(many, Overview(emptyList(), many.devices))) {
            val sizes = sizes(snapshot, crowded)
            assertTrue(sizes.size <= 16)
            val parcel = Parcel.obtain()
            try {
                RemoteViews(sizes).writeToParcel(parcel, 0)
                assertTrue("Widget parcel is ${parcel.dataSize()} bytes", parcel.dataSize() < 512 * 1024)
            } finally {
                parcel.recycle()
            }
            // More events than places still draws twelve, and the text names them in order.
            val tallest = sizes.maxByOrNull { it.key.height }!!.value.apply(app, FrameLayout(app))
            assertEquals(12, tallest.children(R.id.overview_pins).count { it.isClickable })
        }
    }

    @Test fun providerDrawsTheSameSentenceAsTheAppInClockTimes() {
        val host = syntheticHost()
        Store.connect(app, host)
        val current = System.currentTimeMillis()
        val reset = current + 40 * MINUTE
        Store.finish(app, host, mapOf("codex" to org.json.JSONObject("""{"checkedAt":$current,"availability":"ready",
            "limits":[{"id":"session","label":"5-hour","left":62,"scope":"account","resetAt":$reset,"startAt":${reset - 300 * MINUTE}}]}""")), null)
        val readings = Store.load(app)
        val data = app.overview(current, readings, widget = true)
        val widget = app.glance(current, readings, data, widget = true)
        val phone = app.glance(current, readings, app.overview(current, readings))
        // A widget may be redrawn late, so it names the time. The app counts down.
        assertEquals("Codex resets at ${app.clock(reset, true)}, 62% unused", widget.verdict.title)
        assertEquals("Codex resets in 40m, 62% unused", phone.verdict.title)
        val root = RoomWidget.forSize(OverviewWidgetLayout(app, data, widget, current).layouts(), 320, 360)
            .apply(app, FrameLayout(app))
        assertEquals(widget.verdict.title, root.text(R.id.overview_verdict))
        assertEquals(1, root.children(R.id.overview_pins).count { it.isClickable })
        // Twenty minutes on, the reading is a saved one and the sentence stops speaking for the present.
        val later = current + 20 * MINUTE
        val old = app.overview(later, readings, widget = true)
        val aged = app.glance(later, readings, old, widget = true)
        assertEquals("Saved readings", aged.verdict.title)
        assertEquals("Refresh for a current look. Next: Codex 5-hour refills, ${app.clock(reset, true)}.", aged.verdict.detail)
        assertNull(aged.ready)
    }
}
