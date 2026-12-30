package io.github.faisalmahdy.roomleft

import android.app.Application
import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.time.LocalDateTime
import java.time.ZoneId

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w390dp-h844dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class GlanceScreenTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val now = LocalDateTime.of(2026, 12, 30, 9, 41).atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
    private val today = Subscriptions.today(now)
    private fun space(free: Double, total: Long) = Capacity(total shl 30, (free * (1L shl 30)).toLong())

    private fun rows(alerts: Boolean = true) = Overview(
        ai = listOf(
            if (alerts) OverviewAI("codex", "Codex Personal", "0%", "2d 4h", 0, low = true,
                out = true, back = "48m", elapsed = 84, soon = true)
            else OverviewAI("codex", "Codex Personal", "56%", "2h 10m", 56),
            OverviewAI("codex-work", "Codex Work", "72%", "3d 12h", 72),
            OverviewAI("claude", "Claude · Weekly", "43%", "2d 17h", 43, title = "Claude"),
            OverviewAI("grok", "Grok", "62%", "1d 5h", 62),
            OverviewAI("antigravity", "Antigravity", if (alerts) "9%" else "91%", "4d 4h",
                if (alerts) 9 else 91, low = alerts),
            OverviewAI(HIGGSFIELD, "Higgsfield", "574 cr", "Renews Jan 6")
        ),
        devices = listOf(
            OverviewDevice(null, "S24 Ultra", "phone", "", space(4.0, 12), space(84.0, 256)),
            OverviewDevice("one", "ThinkPad", "laptop", "blue",
                space(if (alerts) 2.5 else 12.5, 32), space(127.0, 512), lowRam = alerts, cpu = 71),
            OverviewDevice("two", "Omarchy", "server", "violet", space(7.0, 16), space(96.0, 256), cpu = 12),
            OverviewDevice("three", "Mac Studio", "desktop", "orange", null, null, state = "Offline")
        ),
        stamp = "AI · 09:41"
    )

    private fun summary(alerts: Boolean = true) = Glance(
        Verdict("Use Grok first", "Refills tomorrow, partly unused.", "Grok", Tone.GOOD, "grok"),
        ready = if (alerts) 4 else 5, total = 5, first = "grok",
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

    private val events = mutableListOf<String>()
    private fun screen(data: Overview = rows(), glance: Glance = summary(), busy: Boolean = false,
                       open: String? = null, view: GlanceView = GlanceView()): View {
        val actions = GlanceActions({ events.add("refresh") }, { events.add(it) }, { events.add("devices") },
            { events.add("show $it") }) { app.text("Limits of $it") }
        val root = app.glanceScreen(data, glance, now, busy, actions, open, view = view)
        root.setBackgroundColor(app.night)
        val width = app.dp(app.resources.configuration.screenWidthDp)
        root.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED))
        root.layout(0, 0, width, root.measuredHeight)
        return root
    }

    private fun View.views(): List<View> = listOf(this) + if (this is ViewGroup)
        (0 until childCount).flatMap { getChildAt(it).views() } else emptyList()
    // isShown needs a window. These screens are measured on their own.
    private fun View.visible() = generateSequence(this) { it.parent as? View }.all { it.visibility == View.VISIBLE }
    private fun View.labels() = views().filterIsInstance<TextView>().filter { it.visible() }
    private fun View.words() = labels().map { it.text.toString() }
    private fun View.find(label: String) = views().single {
        it.contentDescription == label || (it is TextView && it.text.toString() == label)
    }
    private fun View.press(label: String) {
        val target = generateSequence(find(label)) { it.parent as? View }.first { it.isClickable }
        assertTrue(target.performClick())
    }
    private fun View.cutShort() = labels().filter { label ->
        (0 until label.layout.lineCount).any { label.layout.getEllipsisCount(it) > 0 }
    }.map { it.text.toString() }
    private fun View.render(name: String) {
        labels().filter { it.text.isNotBlank() }.forEach { label ->
            assertTrue("No space for ${label.text}", label.width > 0 && label.height > 0)
            assertTrue("Clipped ${label.text}", label.layout.height <= label.height)
        }
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        draw(Canvas(bitmap))
        val output = File("build/reports/phone/glance-$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        bitmap.recycle()
    }

    @Test fun rowsOpenInPlaceAndEverythingElseNavigatesByAccountId() {
        val view = screen()
        assertTrue(events.isEmpty())
        assertTrue(view.find("Codex Work, 72% left, resets in 3d 12h").isClickable)
        view.press("Codex Work")
        view.press("Codex Personal, out, back in 48m")
        view.press("Grok, 62% left, resets in 1d 5h, use first")
        view.press("Higgsfield, 574 cr left, Renews Jan 6")
        view.press("Use Grok first")
        view.press("Claude 5-hour refills")
        view.press("Omarchy")
        view.press("Mac Studio")
        view.press("Refresh")
        assertEquals(listOf("codex-work", "codex", "grok", HIGGSFIELD, "show grok", "show claude",
            "devices", "devices", "refresh"), events)
        val busy = screen(busy = true)
        assertFalse(busy.find("Refresh").isEnabled)
        assertFalse(busy.find("Refresh").isClickable)
        assertTrue("Refreshing…" in busy.words())
    }

    @Test fun onlyTheOpenRowShowsItsLimitsAndCreditsHaveNoFakeQuota() {
        val closed = screen()
        assertFalse(closed.words().any { it.startsWith("Limits of") })
        assertEquals(listOf("Limits of claude"), screen(open = "claude").words().filter { it.startsWith("Limits of") })
        // Five accounts with a percentage, and RAM and disk for three devices that report.
        assertEquals(11, closed.views().count { it is PaceBar })
        assertTrue(closed.words().containsAll(listOf("574", "Credits", "Renews Jan 6", "Out", "48m", "Use first")))
        val out = closed.find("Codex Personal, out, back in 48m")
        assertEquals(app.coral, (out.find("Out") as TextView).currentTextColor)
        // The wait is nearly over, so the time is the one green thing in the row.
        assertEquals(app.mint, (out.find("48m") as TextView).currentTextColor)
        assertEquals(app.dim, (closed.find("Codex Work, 72% left, resets in 3d 12h").find("3d 12h") as TextView).currentTextColor)
        assertEquals(app.dim, (closed.find("Offline") as TextView).currentTextColor)
        assertEquals(app.low, (closed.find("RAM 2.5 of 32 GiB free") as TextView).currentTextColor)
        assertEquals("CPU 71% busy", closed.find("71%").contentDescription)
        assertEquals(1, closed.views().count { it.contentDescription == "CPU unavailable" })
    }

    @Test fun everyPaletteFitsWithoutClipping() {
        for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            Store.setWidgetAppearance(app, WidgetAppearance(mode))
            val alert = screen()
            val quiet = screen(rows(false), summary(false).copy(first = null,
                verdict = Verdict("Plenty of room", "Nothing needs you.")))
            alert.render("alerts-${mode.name.lowercase()}")
            quiet.render("quiet-${mode.name.lowercase()}")
            assertEquals(emptyList<String>(), alert.cutShort())
            assertTrue(quiet.height < alert.height)
            assertTrue("Nothing resets in the next 24 hours." in quiet.words())
            assertFalse(quiet.views().any { it is DayLine })
            assertFalse("Use first" in quiet.words())
            screen(open = "claude").render("open-${mode.name.lowercase()}")
        }
        Store.setWidgetAppearance(app, WidgetAppearance(WidgetMode.DARK, true, PaletteChoice(Palette.LEDGER)))
        screen().render("ledger")
    }

    @Test fun todayShowsThreeEventsUntilAskedAndRemembersIt() {
        val memory = GlanceView()
        val view = screen(view = memory)
        fun shown() = view.words()
        assertTrue(shown().containsAll(listOf("Codex Personal is back", "Claude 5-hour refills",
            "1 Codex Personal reset credit expires")))
        assertFalse("Antigravity Gemini · 5h refills" in shown())
        assertEquals(app.low, (view.find("1 Codex Personal reset credit expires") as TextView).currentTextColor)
        assertFalse((view.find("Antigravity Gemini · 5h refills").parent as View).visibility == View.VISIBLE)
        view.press("1 more today  ›")
        assertTrue("Antigravity Gemini · 5h refills" in shown())
        assertFalse("1 more today  ›" in shown())
        assertTrue(memory.allToday)
        val again = screen(view = memory)
        assertTrue("Antigravity Gemini · 5h refills" in again.words())
    }

    @Test fun weekStartsOnTheFirstBusyDayAndFollowsTheChosenOne() {
        val memory = GlanceView()
        val view = screen(view = memory)
        fun caption() = view.words().single { "  ·  " in it }
        assertEquals("Tomorrow  ·  Grok refills", caption())
        val twoDays = view.views().single { it.contentDescription?.endsWith("Claude refills, Codex Work refills") == true }
        assertTrue(twoDays.performClick())
        assertTrue(caption().endsWith("Claude refills  ·  Codex Work refills"))
        assertEquals(today.plusDays(3), memory.day)
        assertTrue(screen(view = memory).words().any { it.endsWith("Claude refills  ·  Codex Work refills") })
        val empty = screen(glance = summary().copy(week = summary().week.map { it.copy(marks = emptyList()) }))
        assertTrue("No refills or renewals this week." in empty.words())
    }

    @Test fun dayLineGivesTheFirstHoursTheMostRoom() {
        val hour = 60 * MINUTE
        assertEquals(0f, DayLine.place(0), 0f)
        assertEquals(.18f, DayLine.place(hour), .001f)
        assertEquals(.09f, DayLine.place(hour / 2), .001f)
        assertEquals(.54f, DayLine.place(6 * hour), .001f)
        assertEquals(.65f, DayLine.place(9 * hour), .001f)
        assertEquals(1f, DayLine.place(24 * hour), 0f)
        assertEquals(1f, DayLine.place(40 * hour), 0f)
        assertEquals(0f, DayLine.place(-hour), 0f)
    }

    @Test @Config(qualifiers = "w360dp-h780dp-xxhdpi")
    fun commonPhoneWidthKeepsEveryColumn() {
        val view = screen()
        view.render("360")
        assertEquals(emptyList<String>(), view.cutShort())
        val problem = summary().copy(first = null, verdict = Verdict("Antigravity Gemini · 5h is down to 9%",
            "ThinkPad is low on memory. The rest has room.", "9%", Tone.BAD, "antigravity"))
        screen(glance = problem).render("360-problem")
    }

    @Test @Config(qualifiers = "w320dp-h700dp-xxhdpi")
    fun narrowScreenShowsUnknownAndSavedReadingsWithoutLiveWarnings() {
        val sample = rows()
        val narrow = screen()
        narrow.render("narrow-alerts")
        assertEquals(emptyList<String>(), narrow.cutShort())
        // A date too long for its column breaks after the verb, never inside the date.
        assertEquals("Renews\nJan 6", narrow.find("Higgsfield, 574 cr left, Renews Jan 6").labels().last().text.toString())
        val saved = rows(false).devices[1].copy(name = "My work laptop", state = "Saved", disk = null, cpu = null)
        val stale = sample.ai.map { it.copy(stale = true, low = false, out = false, back = null, soon = false, reset = "Saved") }
        val view = screen(rows(false).copy(ai = stale, devices = listOf(saved)),
            summary(false).copy(ready = null, first = null, verdict = Verdict("Plenty of room", "Nothing needs you.")))
        assertEquals(7, view.words().count { it == "Saved" })
        assertFalse(view.words().any { it == "ready now" })
        assertEquals(app.dim, (view.find("RAM 12.5 of 32 GiB free") as TextView).currentTextColor)
        assertTrue(view.labels().none { it.currentTextColor == app.coral || it.currentTextColor == app.low })
        view.press("Disk unavailable")
        val empty = screen(Overview(emptyList(), emptyList()), summary(false).copy(ready = null, first = null,
            verdict = Verdict("Refresh to see your room", "Subscriptions and devices, in one look.")))
        empty.press("Choose devices to show")
        assertTrue("Refresh to check subscriptions." in empty.words())
        val alone = screen(rows(false).copy(devices = sample.devices.take(1)))
        alone.press("Add your other devices  ›")
        assertEquals(listOf("devices", "devices", "devices"), events)
    }

    @Test @Config(qualifiers = "w360dp-h780dp-xxhdpi")
    fun largeTextStillFits() {
        RuntimeEnvironment.setFontScale(1.3f)
        try {
            val view = screen()
            view.render("large-text")
            assertEquals(emptyList<String>(), view.cutShort())
        } finally {
            RuntimeEnvironment.setFontScale(1f)
        }
    }

    @Test fun bottomBarMarksTheCurrentPlaceAndReportsTheChosenOne() {
        val chosen = mutableListOf<Tab>()
        val bar = app.navBar(Tab.GLANCE) { chosen.add(it) }
        val width = app.dp(app.resources.configuration.screenWidthDp)
        bar.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED))
        bar.layout(0, 0, width, bar.measuredHeight)
        assertEquals(Tab.entries.map { it.title }, bar.views().filterIsInstance<TextView>().map { it.text.toString() })
        assertEquals(listOf("Glance"), bar.views().filter { it.isSelected }.map { it.contentDescription })
        for (tab in Tab.entries) assertTrue(bar.views().single { it.contentDescription == tab.title }.performClick())
        assertEquals(Tab.entries.toList(), chosen)
        assertTrue(bar.views().filter { it.isClickable }.all { it.height >= app.dp(48) && it.width >= app.dp(48) })
        bar.setBackgroundColor(app.night)
        val bitmap = Bitmap.createBitmap(bar.width, bar.height, Bitmap.Config.ARGB_8888)
        bar.draw(Canvas(bitmap))
        File("build/reports/phone").mkdirs()
        File("build/reports/phone/glance-nav.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bitmap.recycle()
    }
}
