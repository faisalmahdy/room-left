package io.github.faisalmahdy.roomleft

import android.app.Application
import android.os.SystemClock
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class DeviceStylesTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val host = syntheticHost()
    private val phone = DeviceStyle("Pocket", "phone", "blue")
    private val laptop = DeviceStyle("Office", "laptop", "violet")

    @Test fun namesMatchDesktopLimitsAndSupportUnicode() {
        for (name in listOf("", "   ", " 🇹🇭 โต๊ะทำงาน ", "👩‍💻", "友".repeat(32), "🚀".repeat(32))) {
            assertTrue(name, DeviceStyles.validName(name))
        }
        for (bad in listOf("a\n", "\tname", "\u200b", "a\u2066b", "a\u202ab", "\u0000test",
            "\u200d", "\u0301", "x\uD800", "友".repeat(33), "🚀".repeat(33))) {
            assertFalse(DeviceStyles.validName(bad))
        }
    }

    @Test fun phoneWorksOfflineAndServerChangesRejectLateEdits() {
        assertTrue(DeviceStyles.save(app, null, null, phone))
        assertFalse(DeviceStyles.save(app, "phone", null, laptop))
        Store.connect(app, host)
        assertTrue(DeviceStyles.save(app, "phone", host, laptop))
        Store.connect(app, host)
        assertEquals(phone, DeviceStyles.get(app, null))
        assertEquals(laptop, DeviceStyles.get(app, "phone"))
        val other = syntheticHost("other")
        Store.connect(app, other)
        assertEquals(DeviceStyle(), DeviceStyles.get(app, "phone"))
        assertFalse(DeviceStyles.save(app, "phone", host, laptop))
        assertTrue(DeviceStyles.save(app, "phone", other, laptop))
        Store.connect(app, "")
        assertFalse(DeviceStyles.save(app, "phone", other, laptop))
        assertEquals(phone, DeviceStyles.get(app, null))
        Store.connect(app, other)
        assertEquals(DeviceStyle(), DeviceStyles.get(app, "phone"))
    }

    @Test fun invalidEditsLeaveThePreviousChoiceAndResetDeletesIt() {
        Store.connect(app, host)
        val before = Store.prefs(app).all
        assertTrue(DeviceStyles.save(app, "pc", host, laptop.copy(alias = "  Office  ")))
        for (id in listOf("", "../pc", "x".repeat(65))) {
            assertFalse(DeviceStyles.save(app, id, host, laptop))
        }
        for (style in listOf(laptop.copy(alias = "Invalid\n"), laptop.copy(icon = "custom.svg"),
            laptop.copy(color = "#123456"))) {
            assertFalse(DeviceStyles.save(app, "pc", host, style))
        }
        assertEquals(laptop, DeviceStyles.get(app, "pc"))
        assertTrue(DeviceStyles.save(app, "pc", host, DeviceStyle(alias = "  ")))
        assertEquals(DeviceStyle(), DeviceStyles.get(app, "pc"))
        assertEquals(before, Store.prefs(app).all)
    }

    @Test fun stylesFollowIdsWithoutRenamingReportsOrEnablingSharing() {
        Store.connect(app, host)
        val feed = decodeDevices(FEED)
        val pc = feed.devices.single { it.id == "pc" }
        assertTrue(DeviceStyles.save(app, pc.id, host, laptop))
        assertFalse(Store.prefs(app).all.values.joinToString().contains(pc.name))
        assertTrue(WidgetDevices.selected(app).isEmpty())
        WidgetDevices.select(app, host, feed, SystemClock.elapsedRealtime(), listOf(pc.id))
        val renamed = pc.copy(name = "new-name")
        WidgetDevices.record(app, host, feed.copy(devices = listOf(renamed)), SystemClock.elapsedRealtime())
        val saved = WidgetDevices.selected(app).single()
        assertEquals(renamed.name, saved.name)
        assertEquals(laptop, DeviceStyles.get(app, saved.id))
        assertEquals(DeviceStyle(), DeviceStyles.get(app, pc.name))
        WidgetDevices.clear(app)
        assertEquals(laptop, DeviceStyles.get(app, pc.id))
        val bytes = requireNotNull(phoneReport(syntheticPhone()))
        assertTrue(DeviceStyles.save(app, null, null, phone))
        assertArrayEquals(bytes, phoneReport(syntheticPhone()))
        assertFalse(Store.sharing(app, host))
        assertFalse(Store.devicesAutomatic(app))
        assertEquals(0L, Store.synced(app))
    }
}
