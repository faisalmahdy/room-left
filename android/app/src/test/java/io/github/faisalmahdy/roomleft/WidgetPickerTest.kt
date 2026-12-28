package io.github.faisalmahdy.roomleft

import android.app.AlertDialog
import android.app.Application
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowDialog

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
class WidgetPickerTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val host = syntheticHost()
    private val feed = decodeDevices(FEED)

    private fun View.labels(): List<TextView> = when (this) {
        is TextView -> listOf(this)
        is ViewGroup -> (0 until childCount).flatMap { getChildAt(it).labels() }
        else -> emptyList()
    }

    private fun DevicesScreen.openPicker(summary: String): AlertDialog {
        root.measure(View.MeasureSpec.makeMeasureSpec(app.dp(360), View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(app.dp(780), View.MeasureSpec.EXACTLY))
        root.layout(0, 0, root.measuredWidth, root.measuredHeight)
        val entry = root.labels().single { it.text == "Widget devices" }.parent as View
        assertTrue(entry.labels().any { it.text == summary })
        assertTrue(entry.performClick())
        return ShadowDialog.getLatestDialog() as AlertDialog
    }

    private fun AlertDialog.toggle(name: String) {
        val list = listView
        val position = (0 until list.count).single { list.getItemAtPosition(it).toString() == name }
        val row = list.adapter.getView(position, null, list)
        list.performItemClick(row, position, list.getItemIdAtPosition(position))
    }

    private fun AlertDialog.finishChoice(button: Int = AlertDialog.BUTTON_POSITIVE) {
        assertTrue(getButton(button).performClick())
        shadowOf(Looper.getMainLooper()).idle()
    }

    private fun withScreen(test: (DevicesScreen) -> Unit) {
        Store.connect(app, host)
        val controller = Robolectric.buildActivity(DevicesActivity::class.java).setup()
        val activity = controller.get()
        val screen = DevicesScreen(activity, { fail("Unexpected connect") }, { fail("Unexpected refresh") }) {
            fail("Unexpected sharing change")
        }
        activity.dashboardContent(screen.root)
        try {
            screen.connection()
            test(screen)
            assertFalse(Store.sharing(app, host))
            assertFalse(Store.devicesAutomatic(app))
            assertEquals(0L, Store.synced(app))
        } finally {
            screen.clear()
            controller.pause().stop().destroy()
        }
    }

    @Test fun keepsThePhoneFirstAndUsesTapOrderWithoutFilteringTheDashboard() = withScreen { screen ->
        val empty = screen.openPicker("Phone only")
        assertTrue(empty.window!!.decorView.labels().any { "Check now" in it.text })
        empty.finishChoice()
        screen.update(CapacityUpdate(feed, null, null))
        val dialog = screen.openPicker("Phone only")
        assertEquals(feed.devices.size, dialog.listView.count)
        assertEquals(0, dialog.listView.checkedItemCount)
        dialog.toggle("studio")
        dialog.toggle("home")
        dialog.finishChoice()
        assertEquals(listOf("pc", "server"), WidgetDevices.selected(app).map { it.id })
        assertEquals(feed.devices, (0 until screen.count).map { screen.getItem(it) })

        screen.update(CapacityUpdate(null, CapacityIssue.UNAVAILABLE, null))
        val offline = screen.openPicker("Phone + 2")
        assertEquals(2, offline.listView.count)
        offline.toggle("studio")
        offline.finishChoice()
        assertEquals(listOf("server"), WidgetDevices.selected(app).map { it.id })
        val remaining = screen.openPicker("Phone + 1")
        remaining.toggle("home")
        remaining.finishChoice()
        assertTrue(WidgetDevices.selected(app).isEmpty())
    }

    @Test fun cancellingOrChangingServersDiscardsDraftSelections() = withScreen { screen ->
        screen.update(CapacityUpdate(feed, null, null))
        val cancelled = screen.openPicker("Phone only")
        cancelled.toggle("home")
        cancelled.finishChoice(AlertDialog.BUTTON_NEGATIVE)
        assertTrue(WidgetDevices.selected(app).isEmpty())
        val stale = screen.openPicker("Phone only")
        stale.toggle("studio")
        Store.connect(app, syntheticHost("new"))
        stale.finishChoice()
        assertTrue(WidgetDevices.selected(app).isEmpty())
    }
}
