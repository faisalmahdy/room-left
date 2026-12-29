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
    private fun space(free: Double, total: Long) = Capacity(total shl 30, (free * (1L shl 30)).toLong())

    private fun example(alerts: Boolean = true) = Overview(
        ai = listOf(
            if (alerts) OverviewAI("codex", "Codex Personal", "6%", "11:41", 6, low = true)
            else OverviewAI("codex", "Codex Personal", "56%", "11:41", 56),
            OverviewAI("codex-work", "Codex Work", "72%", "Jan 4", 72),
            OverviewAI("claude", "Claude · Weekly", "43%", "Jan 3", 43),
            OverviewAI("grok", "Grok", "62%", if (alerts) "10:29" else "13:41", 62),
            OverviewAI("antigravity", "Antigravity", "91%", "Jan 7", 91),
            OverviewAI(HIGGSFIELD, "Higgsfield", "574 cr", "Renews Jan 6")
        ),
        devices = listOf(
            OverviewDevice(null, "S24 Ultra", "phone", "", space(4.0, 12), space(84.0, 256)),
            OverviewDevice("one", "ThinkPad", "laptop", "blue",
                space(if (alerts) 2.5 else 12.5, 32), space(127.0, 512), lowRam = alerts),
            OverviewDevice("two", "Omarchy", "drive", "violet", space(7.0, 16), space(96.0, 256))
        ),
        lowAI = if (alerts) OverviewAlert("codex", "6%", "Codex Personal left") else null,
        lowDevice = if (alerts) OverviewAlert("one", "8%", "ThinkPad RAM free") else null,
        reminder = if (alerts) OverviewAlert("grok", "62%", "Grok · 62% left · Resets 10:29") else null,
        stamp = "Checked 09:41"
    )

    private fun layout(data: Overview, width: Int = 320, height: Int = 360) =
        RoomWidget.forSize(OverviewWidgetLayout(app, data).layouts(), width, height)
    private fun View.rows() = findViewById<ViewGroup>(R.id.overview_rows).let { group ->
        (0 until group.childCount).map { group.getChildAt(it) }
    }
    private fun View.text(id: Int) = findViewById<TextView>(id).text.toString()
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
    }

    @Test fun bothThemesFitSixSubscriptionsAndThreeDevicesAndCompactViewKeepsBothSections() {
        for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            Store.setWidgetAppearance(app, WidgetAppearance(mode))
            for (alerts in listOf(true, false)) {
                val state = if (alerts) "alerts" else "quiet"
                val data = example(alerts)
                val sizes = OverviewWidgetLayout(app, data).layouts()
                for ((w, h) in listOf(240 to 180, 320 to 360, 360 to 460)) {
                    val root = RoomWidget.forSize(sizes, w, h).apply(app, FrameLayout(app))
                    root.render(w, h, "$mode-$state")
                    val headers = root.rows().filter { it.id == R.id.overview_columns }
                    val rows = root.rows().filter { it.id == R.id.overview_row }
                    assertEquals(2, headers.size)
                    assertEquals(data.stamp, root.text(R.id.overview_stamp))
                    assertEquals(alerts, root.findViewById<View>(R.id.overview_alerts).visibility == View.VISIBLE)
                    assertEquals(alerts, root.findViewById<View>(R.id.overview_reminder).visibility == View.VISIBLE)
                    if (w == 240) {
                        assertTrue(headers.all { it.text(R.id.overview_section).contains("+") })
                        assertEquals(if (alerts) 2 else 4, rows.size)
                        assertEquals("S24 Ultra", rows.last().text(R.id.overview_name))
                    } else {
                        assertEquals(9, rows.size)
                        assertEquals(5, rows.count { it.findViewById<View>(R.id.overview_bar).visibility == View.VISIBLE })
                        assertEquals("574 cr", rows[5].text(R.id.overview_first))
                        assertEquals("Renews Jan 6", rows[5].text(R.id.overview_second))
                        assertEquals("84 / 256", rows[6].text(R.id.overview_second))
                    }
                }
            }
        }
    }

    @Test fun onlyRefreshSendsAPrivateBroadcastWithoutOpeningTheApp() {
        val root = layout(example()).apply(app, FrameLayout(app))
        assertEquals(MainActivity::class.java.name, root.tap().component?.className)
        val entries = root.rows().filter { it.id == R.id.overview_row }
        assertEquals("codex", entries[0].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals("codex-work", entries[1].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals(HIGGSFIELD, entries[5].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals(DevicesActivity::class.java.name, entries.last().tap().component?.className)
        assertEquals("grok", root.findViewById<View>(R.id.overview_reminder).tap().getStringExtra(RoomWidget.ACCOUNT))
        val button = root.findViewById<View>(R.id.overview_refresh)
        assertTrue(button.performClick())
        assertNull(shadowOf(app).nextStartedActivity)
        val check = shadowOf(app).broadcastIntents.last { it.action == WidgetRefresh.OVERVIEW }
        assertEquals(OverviewWidget::class.java.name, check.component?.className)
        assertFalse(app.packageManager.getReceiverInfo(check.component!!, 0).exported)
    }

    @Test fun reapplyRemovesWarningsAndReclaimsSpaceWithoutLosingSavedStatus() {
        val current = example()
        val root = layout(current, 240, 180).apply(app, FrameLayout(app))
        assertEquals(4, root.rows().size)
        val saved = current.devices[1].copy(state = "Saved")
        val quiet = example(false).copy(devices = listOf(saved))
        layout(quiet, 240, 180).reapply(app, root)
        assertEquals(View.GONE, root.findViewById<View>(R.id.overview_alerts).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.overview_reminder).visibility)
        assertEquals(6, root.rows().size)
        val row = root.rows().last()
        assertEquals("Saved", row.text(R.id.overview_state))
        assertEquals(row.findViewById<TextView>(R.id.overview_state).currentTextColor,
            row.findViewById<TextView>(R.id.overview_first).currentTextColor)
        layout(Overview(emptyList(), emptyList())).reapply(app, root)
        assertTrue(root.rows().isEmpty())
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.overview_empty).visibility)
    }

    @Test fun reminderAndDeviceAlertCanEachStandAlone() {
        val data = example()
        val reminder = data.copy(lowAI = null, lowDevice = null)
        val root = layout(reminder).apply(app, FrameLayout(app))
        assertEquals(View.GONE, root.findViewById<View>(R.id.overview_alerts).visibility)
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.overview_reminder).visibility)
        layout(data.copy(lowAI = null, reminder = null)).reapply(app, root)
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.overview_alerts).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.overview_alert_ai).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.overview_divider).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.overview_reminder).visibility)
        val device = root.findViewById<View>(R.id.overview_alert_device)
        assertEquals(View.VISIBLE, device.visibility)
        assertEquals(DevicesActivity::class.java.name, device.tap().component?.className)
    }

    @Test fun launcherAlternativesStayBoundedWithManyAccountsAndDevices() {
        val data = example()
        val many = data.copy(
            ai = List(20) { data.ai.first().copy(id = "codex-$it") },
            devices = List(20) { data.devices.first().copy(id = "peer-$it") }
        )
        for (snapshot in listOf(many, Overview(emptyList(), many.devices))) {
            val sizes = OverviewWidgetLayout(app, snapshot).layouts()
            assertTrue(sizes.size <= 16)
            val parcel = Parcel.obtain()
            try {
                RemoteViews(sizes).writeToParcel(parcel, 0)
                assertTrue("Widget parcel is ${parcel.dataSize()} bytes", parcel.dataSize() < 512 * 1024)
            } finally {
                parcel.recycle()
            }
        }
    }
}
