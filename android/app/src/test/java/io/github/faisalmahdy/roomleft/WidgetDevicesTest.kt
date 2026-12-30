package io.github.faisalmahdy.roomleft

import android.app.Application
import android.os.Looper
import android.os.SystemClock
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.util.concurrent.TimeUnit

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class WidgetDevicesTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val host = syntheticHost()
    private val feed get() = decodeDevices(FEED)
    private val selected get() = WidgetDevices.selected(app)
    private val received get() = SystemClock.elapsedRealtime()
    private fun advance(ms: Long) = shadowOf(Looper.getMainLooper()).idleFor(ms, TimeUnit.MILLISECONDS)

    @Before fun connect() {
        advance(2 * 24 * 60 * MINUTE)
        Store.connect(app, host)
    }

    @Test fun onlyChosenSummariesPersistInOrder() {
        WidgetDevices.record(app, host, feed, received)
        assertTrue(selected.isEmpty())
        WidgetDevices.select(app, host, feed, received, listOf("offline", "phone", "server", "unknown", "offline"))
        assertEquals(listOf("offline", "server"), selected.map { it.id })
        assertEquals(false, selected.first().online)
        assertEquals(feed.devices.first().sample!!.disks.single(), selected.last().disk)
        val cache = Store.prefs(app).all.values.joinToString()
        assertFalse(cache.contains("studio"))
        assertFalse(cache.contains("laptop"))
        assertFalse(cache.contains("swap"))
        WidgetDevices.select(app, host, null, received, listOf("server", "pc"))
        assertEquals("server", selected.single().id)
        assertFalse(Store.prefs(app).all.values.joinToString().contains("ipad"))
        WidgetDevices.clearReadings(app)
        assertEquals(WidgetPeer("server", "home", os = "linux"), selected.single())
        WidgetDevices.clear(app)
        assertTrue(selected.isEmpty())
        assertEquals(host, Store.capacityHost(app))
    }

    @Test fun processorLoadStaysWithItsReadingAndLeavesWithIt() {
        fun busy(load: Double?) = feed.copy(devices = feed.devices.map {
            if (it.id == "server") it.copy(sample = it.sample!!.copy(cpu = load)) else it
        })
        WidgetDevices.select(app, host, busy(71.4), received, listOf("server", "offline"))
        assertEquals(71.4, selected.first().cpu!!, 0.0)
        assertNull(selected.last().cpu)
        assertTrue(Store.prefs(app).all.values.joinToString().contains("71.4"))
        // The next reading replaces it. A server that stops sending it shows none.
        WidgetDevices.record(app, host, busy(3.0), received)
        assertEquals(3.0, selected.first().cpu!!, 0.0)
        WidgetDevices.record(app, host, busy(null), received)
        assertNull(selected.first().cpu)
        WidgetDevices.record(app, host, busy(88.0), received)
        WidgetDevices.clearReadings(app)
        assertNull(selected.first().cpu)
        assertFalse(Store.prefs(app).all.values.joinToString().contains("88"))
    }

    @Test fun smallestAvailableFractionWinsBeforePercentageRounding() {
        val small = Disk("C:", "NTFS", Capacity(100, 10), false)
        val tight = Disk("D:", "NTFS", Capacity(1000, 99, 151), false)
        val sample = DeviceSample(feed.generatedAt, null, listOf(small, tight))
        val pc = feed.devices.single { it.id == "pc" }.copy(sample = sample)
        WidgetDevices.select(app, host, feed.copy(devices = listOf(pc)), received, listOf("pc"))
        assertEquals(tight, selected.single().disk)
        assertNull(selected.single().memory)
    }

    @Test fun upgrading034KeepsTheSameWidgetPeersAndReportsBeforeTheFirstCheck() {
        WidgetDevices.select(app, host, feed, received, listOf("pc", "server"))
        val original = selected
        val prefs = Store.prefs(app)
        val old = org.json.JSONObject(prefs.getString("widgetPeers", null)!!)
        val peers = old.getJSONArray("peers")
        for (i in 0 until peers.length()) peers.getJSONObject(i).remove("os")
        prefs.edit().putString("widgetPeers", old.toString()).apply()
        assertEquals(original.map { it.copy(os = "") }, selected)
        assertTrue(DeviceStyles.save(app, "pc", host, DeviceStyle("Studio", "laptop", "blue")))
        WidgetDevices.record(app, host, feed, received)
        assertEquals(listOf("windows", "linux"), selected.map { it.os })
        assertEquals("Studio", DeviceStyles.get(app, selected.first().id).alias)
    }

    @Test fun serverClockAndPickerDelayDoNotMakeAnOldReadingNew() {
        val time = received
        advance(12_000)
        // Robolectric advances elapsed time independently of the JVM wall clock.
        val age = received - time + 45_001L
        val earliest = System.currentTimeMillis() - age
        WidgetDevices.select(app, host, feed, time, listOf("pc"))
        val original = selected.single()
        assertTrue(original.at!! in earliest..(System.currentTimeMillis() - age))
        WidgetDevices.record(app, host, null, received)
        assertEquals(original.copy(online = null), selected.single())
        WidgetDevices.record(app, host, feed, time)
        assertNull(selected.single().online)
        val expired = WidgetDevices.selected(app, System.currentTimeMillis() + 24 * 60 * MINUTE)
        assertEquals(WidgetPeer("pc", "studio", os = "windows"), expired.single())
        assertFalse(Store.prefs(app).all.values.joinToString().contains("NTFS"))
    }

    @Test fun sameNameIsNotIdentityAndMissingDevicesLoseTheirReadings() {
        val pc = feed.devices.single { it.id == "pc" }
        WidgetDevices.select(app, host, feed, received, listOf("pc"))
        WidgetDevices.record(app, host, feed.copy(devices = listOf(pc.copy(name = "desktop"))), received)
        assertEquals("desktop", selected.single().name)
        WidgetDevices.record(app, host, feed.copy(devices = listOf(pc.copy(id = "different"))), received)
        assertEquals(WidgetPeer("pc", "desktop", os = "windows"), selected.single())
        WidgetDevices.select(app, host, null, received, emptyList())
        WidgetDevices.record(app, host, feed, received)
        assertTrue(selected.isEmpty())
    }

    @Test fun futureAndExpiredSamplesNeverReachWidget() {
        val device = feed.devices.first()
        val now = 100_000_000L
        for (at in listOf(now + 1, now - 24 * 60 * MINUTE, 0L)) {
            val bad = device.copy(sample = device.sample!!.copy(at = at))
            WidgetDevices.select(app, host, feed.copy(generatedAt = now, devices = listOf(bad)), received, listOf(device.id))
            assertEquals(WidgetPeer(device.id, device.name, true, os = device.os), selected.single())
        }
    }

    @Test fun changesOfHostSeparateSelectionsAndRejectLateReplies() {
        WidgetDevices.select(app, host, feed, received, listOf("pc"))
        assertEquals("pc", selected.single().id)
        val other = syntheticHost("other")
        Store.connect(app, other)
        assertTrue(selected.isEmpty())
        WidgetDevices.select(app, other, feed, received, listOf("mac"))
        WidgetDevices.record(app, host, null, received)
        WidgetDevices.select(app, host, feed, received, listOf("pc"))
        assertEquals(WidgetPeer("mac", "laptop", true, os = "macOS"), selected.single())
        Store.connect(app, "")
        assertTrue(selected.isEmpty())
        Store.connect(app, host)
        assertTrue(selected.isEmpty())
    }
}
