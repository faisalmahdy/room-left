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
    private fun View.toggleCard(title: String) {
        var view: View = labels().single { it.text == title }
        while (!view.isClickable) view = view.parent as View
        assertTrue(view.performClick())
    }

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
        // The sample shows made-up machines. It never samples or shares this phone.
        root.labels().first { "Explore sample" in it.text }.performClick()
        assertTrue(root.values().containsAll(listOf("Devices", "Work laptop", "Home server", "Studio", "71%")))
        assertFalse(root.values().any { "Choose devices" in it || "Add your other devices" in it })
        main.pause().stop().destroy()
        assertNull(Store.capacityHost(app))
        assertNull(PhoneWidget.saved(app))
    }

    @Test @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun devicesKeepTheSameBottomBarAndReturnToTheChosenPlace() {
        val host = syntheticHost()
        Store.connect(app, host)
        Store.setAutomatic(app, false)
        Store.setDevicesAutomatic(app, false)
        Store.finish(app, host, emptyMap(), null, "0.3.0")
        val main = Robolectric.buildActivity(MainActivity::class.java).setup()
        val home = main.get().window.decorView
        assertTrue(home.flatten().first { it.contentDescription == Tab.DEVICES.title }.performClick())
        val started = shadowOf(main.get()).nextStartedActivityForResult
        assertEquals(DevicesActivity::class.java.name, started.intent.component?.className)
        assertTrue(started.intent.getBooleanExtra(DevicesActivity.TABS, false))
        val devices = Robolectric.buildActivity(DevicesActivity::class.java, started.intent).setup()
        val page = devices.get().window.decorView
        val places = Tab.entries.map { tab -> page.flatten().single { it.contentDescription == tab.title } }
        assertTrue(places.single { it.isSelected }.contentDescription == Tab.DEVICES.title)
        assertFalse(page.values().any { "Back" in it })
        page.snapshot("devices-tabs")
        assertTrue(places[Tab.SETTINGS.ordinal].performClick())
        assertTrue(devices.get().isFinishing)
        val result = shadowOf(devices.get())
        assertEquals(Tab.SETTINGS.name, result.resultIntent.getStringExtra(DevicesActivity.TAB))
        shadowOf(main.get()).receiveResult(started.intent, result.resultCode, result.resultIntent)
        main.pause().resume()
        assertTrue(home.values().containsAll(listOf("Settings", "Server", "Refresh", "Look")))
        home.snapshot("settings")
        devices.pause().stop().destroy()
        main.pause().stop().destroy()
        // Opened before a server is set, Devices is a page of its own with a way back.
        val alone = Robolectric.buildActivity(DevicesActivity::class.java).setup()
        assertTrue(alone.get().window.decorView.values().any { "Back" in it })
        assertTrue(alone.get().window.decorView.flatten().none { it.contentDescription == Tab.GLANCE.title })
        alone.pause().stop().destroy()
    }

    @Test fun partialAndMissingReadingsNeverShowMadeUpCapacityOrCurrentWarnings() {
        val rows = decodeDevices(FEED)
        fun card(id: String) = app.remoteCard(rows.devices.single { it.id == id }, rows.generatedAt, false).values()
        assertTrue(card("pc").containsAll(listOf("Stale", "RAM unavailable", "C:  ·  NTFS")))
        assertFalse("Low space" in card("pc"))
        val stale = rows.devices.single { it.id == "pc" }
        assertTrue(app.remoteCard(stale, rows.generatedAt, false).labels()
            .none { it.currentTextColor == app.low || it.currentTextColor == app.coral })
        assertTrue(card("offline").containsAll(listOf("Offline", "Storage unavailable")))
        assertTrue(card("offline").any { it.startsWith("Last seen ") })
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
        val root = main.get().window.decorView
        // No accounts is not a fault: the home screen still offers the devices.
        assertTrue(root.values().containsAll(listOf("Room Left", "AI", "Devices", "No AI accounts configured on this server.")))
        assertTrue(root.values().none { "unexpected" in it || "Waiting for" in it })
        assertTrue(root.flatten().first { it.contentDescription == Tab.LIMITS.title }.performClick())
        val labels = root.values()
        assertTrue(labels.containsAll(listOf("Connected", "Limits", "Devices", "Sync now")))
        assertTrue(labels.none { "unexpected" in it || "Waiting for" in it })
        main.pause().stop().destroy()
    }

    @Test fun compactCardsShowTheFullestDriveAndOnlyWarnOnCurrentReadings() {
        val data = decodeDevices(FEED)
        val peer = data.devices.first()
        val sample = requireNotNull(peer.sample)
        val extra = Disk("/data", "ext4", Capacity(256L shl 30, 4L shl 30), false)
        val host = peer.copy(sample = sample.copy(disks = sample.disks + extra))
        val fresh = app.remoteCard(host, data.generatedAt, true, expanded = false).values()
        assertTrue(fresh.containsAll(listOf("/data free", "4.0 GiB · 2%", "Low")))
        assertFalse("Swap" in fresh)
        val stale = app.remoteCard(host, data.generatedAt + 1, true, expanded = false).values()
        assertTrue("Stale" in stale)
        assertFalse("Low" in stale)
        val old = app.phoneCard(syntheticPhone(), fresh = false, expanded = false).values()
        assertTrue("Stale" in old)
        assertFalse("Low" in old)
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
                put(app.phoneCard(syntheticPhone(), expanded = false), top = 12)
                val data = decodeDevices(FEED)
                put(app.remoteCard(data.devices.first(), data.generatedAt, true), top = 12)
                put(app.remoteCard(data.devices.first(), data.generatedAt, true, expanded = false), top = 12)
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
            var checks = 0
            val screen = DevicesScreen(activity, {}, { checks++ }) { changes++ }
            val root = screen.root
            activity.dashboardContent(root)
            screen.connection()
            assertEquals(0, checks)
            root.labels().single { it.text == "Check now" }.performClick()
            assertEquals(1, checks)
            screen.busy(true)
            assertFalse(root.labels().single { it.text == "Checking…" }.isEnabled)
            screen.local(syntheticPhone().copy(at = System.currentTimeMillis()))
            screen.update(CapacityUpdate(null, null, null))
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
            assertTrue(root.values().containsAll(listOf("Manual refresh", "Check now", "RAM free", "Storage free",
                "38%", "7%", "3.0 GiB", "9.0 GiB", "Low")))
            root.toggleCard("This phone")
            draw("devices-local-detail-" + mode.name.lowercase())
            assertTrue(root.values().containsAll(listOf("Devices", "This phone", "RAM", "Internal storage",
                "Low space", "3.0 GiB available", "9.0 GiB available", "Connect server")))
            root.toggleCard("This phone")
            assertTrue(root.flatten().none { it is Switch })
            val host = syntheticHost()
            Store.connect(app, host)
            screen.connection()
            val data = decodeDevices(FEED.replace("55000", "95000"))
            screen.update(CapacityUpdate(data, null, null))
            draw("devices-" + mode.name.lowercase())
            assertTrue(root.values().containsAll(listOf("home", "Live 1/4  ·  Low 0  ·  Offline 1")))
            assertFalse("my-phone" in root.values())
            val peer = screen.getView(0, null, root)
            assertFalse("Swap" in peer.values())
            peer.toggleCard("home")
            assertTrue("Swap" in screen.getView(0, null, root).values())
            peer.toggleCard("home")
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
            assertTrue("Live 0/4  ·  Low 0  ·  Offline 1" in root.values())
            assertEquals(1, checks)
            screen.pause()
            Store.setDevicesAutomatic(app, true)
            screen.connection()
            assertTrue("Every 12 seconds" in root.values())
            Store.setDevicesAutomatic(app, false)
            screen.connection()
            val list = root.flatten().filterIsInstance<ListView>().single()
            list.setSelection(1)
            draw("devices-peers-" + mode.name.lowercase())
            screen.clear()
            controller.destroy()
        }
    }
}
