package io.github.faisalmahdy.roomleft

import android.app.Application
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Looper
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
import android.widget.ListView
import android.widget.Switch
import android.widget.TextView
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.util.concurrent.TimeUnit

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
class DevicesScreenTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private fun View.flatten(): List<View> = listOf(this) + if (this is ViewGroup)
        (0 until childCount).flatMap { getChildAt(it).flatten() } else emptyList()
    private fun View.labels() = flatten().filterIsInstance<TextView>().filter { it.visibility == View.VISIBLE }
    private fun View.values() = labels().map { it.text.toString() }

    @Test fun localActionsOpenOnlySystemSettings() {
        val phone = app.phoneCard(syntheticPhone())
        phone.labels().single { it.text == "Storage settings" }.performClick()
        assertEquals(Settings.ACTION_INTERNAL_STORAGE_SETTINGS, shadowOf(app).nextStartedActivity.action)
        phone.labels().single { it.text == "Apps" }.performClick()
        assertEquals(Settings.ACTION_MANAGE_APPLICATIONS_SETTINGS, shadowOf(app).nextStartedActivity.action)
        val feed = decodeDevices(FEED)
        for (peer in feed.devices) {
            val texts = app.remoteCard(peer, feed.generatedAt, peer.id == feed.selfId).values()
            assertFalse("Storage settings" in texts || "Apps" in texts)
        }
    }

    @Test fun devicesAccessibleBeforeServerSetupAndAbsentFromSampleMode() {
        val main = Robolectric.buildActivity(MainActivity::class.java).setup()
        val root = main.get().window.decorView
        val link = root.labels().first { it.text == "Devices" }
        (link.parent as View).performClick()
        assertEquals(DevicesActivity::class.java.name, shadowOf(main.get()).nextStartedActivity.component?.className)
        root.labels().first { "Explore sample" in it.text }.performClick()
        assertFalse("Devices" in root.values())
        main.pause().stop().destroy()
        assertNull(Store.capacityHost(app))
    }

    @Test fun partialAndMissingReadingsNeverShowMadeUpCapacityOrCurrentWarnings() {
        val rows = decodeDevices(FEED)
        fun card(id: String) = app.remoteCard(rows.devices.single { it.id == id }, rows.generatedAt, false).values()
        assertTrue(card("pc").containsAll(listOf("Stale", "RAM unavailable", "C:  ·  NTFS")))
        assertFalse("Low space" in card("pc"))
        val stale = rows.devices.single { it.id == "pc" }
        assertTrue(app.remoteCard(stale, rows.generatedAt, false).labels()
            .none { it.currentTextColor == app.low || it.currentTextColor == app.coral })
        assertTrue(card("offline").containsAll(listOf("Offline", "Storage unavailable", "Last seen 1m ago")))
        assertTrue("Awaiting" in card("mac"))
        assertTrue("Swap" in card("server"))
        assertTrue("10.0 GiB reserved" in card("server"))
        val server = rows.devices.single { it.id == "server" }
        val swapFull = server.copy(sample = server.sample!!.copy(swap = Capacity(4096, 0)))
        assertFalse(app.remoteCard(swapFull, rows.generatedAt, true).values().any { "Low" in it })
        val unavailable = app.phoneCard(DeviceSample(1, null, emptyList())).values()
        assertTrue(unavailable.containsAll(listOf("Unavailable", "RAM unavailable", "Storage unavailable")))
        assertFalse("Live" in unavailable)
        assertFalse(unavailable.any { "GiB" in it })
    }

    @Test fun serverWithoutAiKeepsTheDashboardConnectedAndDevicesAvailable() {
        val host = syntheticHost()
        Store.connect(app, host)
        Store.setAutomatic(app, false)
        Store.finish(app, host, emptyMap(), null, "0.3.0")
        val main = Robolectric.buildActivity(MainActivity::class.java).setup()
        val labels = main.get().window.decorView.values()
        assertTrue(labels.containsAll(listOf("Connected", "Devices", "Sync now")))
        assertTrue(labels.none { "unexpected" in it || "Waiting for" in it })
        main.pause().stop().destroy()
    }

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    @Config(qualifiers = "w320dp-h700dp-xxhdpi")
    fun narrowPhoneStacksLargeMonospaceValuesWithoutClipping() {
        RuntimeEnvironment.setFontScale(1.6f)
        try {
            Store.setWidgetAppearance(app, WidgetAppearance(WidgetMode.DARK, true,
                PaletteChoice(Palette.PHOSPHOR)))
            val body = app.column().apply {
                pad(16)
                put(app.devicesLink {})
                put(app.phoneCard(syntheticPhone()), top = 12)
                val data = decodeDevices(FEED)
                put(app.remoteCard(data.devices.first(), data.generatedAt, true), top = 12)
            }
            body.measure(View.MeasureSpec.makeMeasureSpec(app.dp(320), View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED))
            body.layout(0, 0, body.measuredWidth, body.measuredHeight)
            for (label in body.labels()) {
                assertTrue(label.text.toString(), label.width > label.paddingLeft + label.paddingRight)
                val layout = label.layout
                assertEquals(label.text.toString(), label.text.length, layout.getLineEnd(layout.lineCount - 1))
            }
            val title = body.labels().single { it.text == "Internal storage" }
            val available = body.labels().single { it.text == "9.0 GiB available" }
            assertSame(title.parent, available.parent)
            assertTrue(title.bottom <= available.top)
        } finally {
            RuntimeEnvironment.setFontScale(1f)
        }
    }

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun smallPhoneShowsReadingsAndExplicitConsentInLightAndDark() {
        for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            Store.connect(app, "")
            Store.setWidgetAppearance(app, WidgetAppearance(mode, true))
            // Drive the view with a synthetic feed, without starting the network lifecycle.
            val controller = Robolectric.buildActivity(DevicesActivity::class.java).create()
            val activity = controller.get()
            var changes = 0
            val screen = DevicesScreen(activity, {}) { changes++ }
            val root = screen.root
            activity.dashboardContent(root)
            screen.connection()
            screen.local(syntheticPhone())
            fun draw(name: String) {
                val width = 1080
                val height = 2340
                root.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
                    View.MeasureSpec.makeMeasureSpec(height, View.MeasureSpec.EXACTLY))
                root.layout(0, 0, width, height)
                val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                root.draw(Canvas(bitmap))
                val output = File("build/reports/phone/$name.png")
                output.parentFile?.mkdirs()
                output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
                bitmap.recycle()
                assertTrue(root.labels().none { it.width == 0 && it.text.isNotBlank() })
            }
            draw("devices-local-" + mode.name.lowercase())
            assertTrue(root.values().containsAll(listOf("Devices", "This phone", "RAM", "Internal storage",
                "Low space", "3.0 GiB available", "9.0 GiB available", "Connect server")))
            assertTrue(root.flatten().none { it is Switch })
            val host = syntheticHost()
            Store.connect(app, host)
            screen.connection()
            val data = decodeDevices(FEED.replace("55000", "95000"))
            screen.update(CapacityUpdate(data, null, null))
            draw("devices-" + mode.name.lowercase())
            assertTrue(root.values().containsAll(listOf("home", "1 of 4 live  ·  Updates every 12 seconds")))
            assertFalse("my-phone" in root.values())
            val toggle = root.flatten().filterIsInstance<Switch>().single()
            assertFalse(toggle.isChecked)
            assertTrue(toggle.isEnabled)
            toggle.performClick()
            assertTrue(toggle.isChecked)
            assertTrue(Store.sharing(app, host))
            screen.update(CapacityUpdate(null, CapacityIssue.OLD_SERVER, null))
            assertTrue(toggle.isEnabled)
            assertTrue(root.values().any { "Update your Room Left server" in it })
            toggle.performClick()
            assertFalse(Store.sharing(app, host))
            assertEquals(2, changes)
            screen.update(CapacityUpdate(data, null, null))
            shadowOf(Looper.getMainLooper()).idleFor(41, TimeUnit.SECONDS)
            assertTrue("0 of 4 live  ·  Updates every 12 seconds" in root.values())
            val list = root.flatten().filterIsInstance<ListView>().single()
            list.setSelection(1)
            draw("devices-peers-" + mode.name.lowercase())
            screen.clear()
            controller.destroy()
        }
    }
}
