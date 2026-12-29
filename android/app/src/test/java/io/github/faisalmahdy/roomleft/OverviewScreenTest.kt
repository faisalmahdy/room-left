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

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w390dp-h844dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class OverviewScreenTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private fun space(free: Double, total: Long) = Capacity(total shl 30, (free * (1L shl 30)).toLong())
    private fun example(alerts: Boolean = true) = Overview(
        ai = listOf(
            if (alerts) OverviewAI("codex", "Codex Personal", "6%", "2h", 6, low = true)
            else OverviewAI("codex", "Codex Personal", "56%", "2h", 56),
            OverviewAI("codex-work", "Codex Work", "72%", "3d", 72),
            OverviewAI("claude", "Claude · Weekly", "43%", "2d 17h", 43),
            OverviewAI("grok", "Grok", "62%", if (alerts) "48m" else "4h", 62),
            OverviewAI("antigravity", "Antigravity", "91%", "6d", 91),
            OverviewAI(HIGGSFIELD, "Higgsfield", "574 cr", "Renews Jan 6")
        ),
        devices = listOf(
            OverviewDevice(null, "S24 Ultra", "phone", "", space(4.0, 12), space(84.0, 256)),
            OverviewDevice("one", "ThinkPad", "laptop", "blue",
                space(if (alerts) 2.5 else 12.5, 32), space(127.0, 512), lowRam = alerts),
            OverviewDevice("two", "Omarchy", "server", "violet", space(7.0, 16), space(96.0, 256))
        ),
        lowAI = if (alerts) OverviewAlert("codex", "6%", "Codex Personal left") else null,
        lowDevice = if (alerts) OverviewAlert("one", "8%", "ThinkPad RAM free") else null,
        reminder = if (alerts) OverviewAlert("grok", "62%", "Grok · 62% left · Resets in 48m") else null,
        stamp = "Checked 09:41"
    )

    private val events = mutableListOf<String>()
    private fun screen(data: Overview, busy: Boolean = false): View {
        val root = app.overviewScreen(data, busy, { events.add("refresh") }, { events.add(it) },
            { events.add("devices") }, { events.add("settings") })
        root.setBackgroundColor(app.night)
        val width = app.dp(app.resources.configuration.screenWidthDp)
        root.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED))
        root.layout(0, 0, width, root.measuredHeight)
        return root
    }

    private fun View.views(): List<View> = listOf(this) + if (this is ViewGroup)
        (0 until childCount).flatMap { getChildAt(it).views() } else emptyList()
    private fun View.labels() = views().filterIsInstance<TextView>()
    private fun View.find(label: String) = views().single {
        it.contentDescription == label || (it is TextView && it.text.toString() == label)
    }
    private fun View.press(label: String) {
        val target = generateSequence(find(label)) { it.parent as? View }.first { it.isClickable }
        assertTrue(target.performClick())
    }
    private fun View.render(name: String) {
        labels().filter { it.text.isNotBlank() }.forEach { label ->
            assertTrue("No space for ${label.text}", label.width > 0 && label.height > 0)
            assertTrue("Clipped ${label.text}", label.layout.height <= label.height)
        }
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        draw(Canvas(bitmap))
        val output = File("build/reports/phone/overview-screen-$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        bitmap.recycle()
    }

    @Test fun summaryAndAlertsNavigateByAccountIdAndManualRefreshIsExplicit() {
        val data = example()
        val view = screen(data)
        assertTrue(events.isEmpty())
        assertTrue(view.find("Codex Work, 72% left, resets in 3d").isClickable)
        view.press("Codex Work")
        view.press(data.lowAI!!.label)
        view.press(data.lowDevice!!.label)
        view.press(data.reminder!!.label)
        view.press("Omarchy")
        view.press("574 cr")
        view.press("Settings")
        view.press("Refresh")
        assertEquals(listOf("codex-work", "codex", "devices", "grok", "devices", HIGGSFIELD,
            "settings", "refresh"), events)
        val busy = screen(data, busy = true)
        assertFalse(busy.find("Refresh").isEnabled)
        assertFalse(busy.find("Refresh").isClickable)
    }

    @Test fun quietScreenHasNoPlaceholderAndCreditsHaveNoFakeQuota() {
        for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            Store.setWidgetAppearance(app, WidgetAppearance(mode))
            val alert = screen(example())
            val quiet = screen(example(false))
            alert.render("alerts-${mode.name.lowercase()}")
            quiet.render("quiet-${mode.name.lowercase()}")
            assertTrue(quiet.height + app.dp(100) < alert.height)
            assertEquals("AI", quiet.labels().first { it.text != "Room Left" && it.text != "Checked 09:41" }.text)
            assertEquals(5, quiet.views().count { it is PaceBar })
            assertTrue(quiet.labels().map { it.text }.containsAll(listOf("574 cr", "Renews Jan 6")))
        }
    }

    @Test @Config(qualifiers = "w360dp-h780dp-xxhdpi")
    fun singleAlertAndResetOnlyStatesNeedNoSecondColumn() {
        val data = example()
        screen(data).render("360")
        val reminder = screen(example(false).copy(ai = data.ai.drop(1), reminder = data.reminder))
        reminder.render("reminder")
        reminder.press(data.reminder!!.label)
        val single = screen(data.copy(lowDevice = null, reminder = null))
        single.render("single")
        single.press(data.lowAI!!.label)
        assertEquals(listOf("grok", "codex"), events)
    }

    @Test @Config(qualifiers = "w320dp-h700dp-xxhdpi")
    fun narrowScreenShowsUnknownAndSavedReadingsWithoutLiveWarnings() {
        val sample = example()
        val close = sample.copy(lowDevice = OverviewAlert("one", "<20%", "ThinkPad RAM free"))
        val edge = screen(close)
        val value = edge.find("<20%") as TextView
        assertEquals(1, value.lineCount)
        assertTrue(value.paint.measureText("<20%") <= value.width)
        edge.press("ThinkPad RAM free")
        val saved = sample.devices[1].copy(name = "My work laptop", state = "Saved", disk = null)
        val view = screen(example(false).copy(devices = listOf(saved)))
        view.render("narrow")
        assertTrue(view.labels().any { it.text == "Saved" })
        assertFalse(view.labels().any { it.text.startsWith("•") })
        assertEquals(app.dim, (view.find("RAM 2.5 of 32 GiB free") as TextView).currentTextColor)
        view.press("Disk unavailable")
        val empty = screen(Overview(emptyList(), emptyList()))
        empty.press("Choose devices to show")
        assertEquals(listOf("devices", "devices", "devices"), events)
    }
}
