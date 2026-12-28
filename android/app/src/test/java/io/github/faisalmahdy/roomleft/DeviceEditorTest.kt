package io.github.faisalmahdy.roomleft

import android.app.AlertDialog
import android.app.Application
import android.app.Dialog
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Looper
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.TextView
import java.io.File
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class DeviceEditorTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val host = syntheticHost()
    private val feed = decodeDevices(FEED)
    private fun View.all(): List<View> = listOf(this) + if (this is ViewGroup)
        (0 until childCount).flatMap { getChildAt(it).all() } else emptyList()
    private fun View.button(label: String) = all().single { it.isClickable &&
        (it.contentDescription == label || (it is TextView && it.text.toString() == label)) }
    private fun View.press(label: String) {
        val item = button(label)
        assertTrue(item.isEnabled)
        assertTrue(item.performClick())
        shadowOf(Looper.getMainLooper()).idle()
    }
    private fun View.shows(text: String) = all().filterIsInstance<TextView>().any { it.text.toString() == text }
    private fun View.layoutForPhone() {
        measure(View.MeasureSpec.makeMeasureSpec(app.dp(360), View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(app.dp(780), View.MeasureSpec.EXACTLY))
        layout(0, 0, measuredWidth, measuredHeight)
    }
    private fun Dialog.sheet() = requireNotNull(findViewById<ViewGroup>(android.R.id.content)).getChildAt(0)
    private fun View.capture(name: String, w: Int = 336, h: Int = 720) {
        measure(View.MeasureSpec.makeMeasureSpec(app.dp(w), View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(app.dp(h), View.MeasureSpec.AT_MOST))
        layout(0, 0, measuredWidth, measuredHeight)
        val target = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        draw(Canvas(target))
        val output = File("build/reports/phone/$name.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { assertTrue(target.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        target.recycle()
        assertTrue(button("Save changes").width > 0)
        assertTrue(button("Save changes").height > 0)
    }

    private fun withScreen(test: (DevicesScreen) -> Unit) {
        Store.connect(app, host)
        val controller = Robolectric.buildActivity(DevicesActivity::class.java).setup()
        val activity = controller.get()
        val screen = DevicesScreen(activity, { fail("Unexpected connect") }, { fail("Unexpected refresh") }) {
            fail("Unexpected sharing change")
        }
        try {
            activity.dashboardContent(screen.root)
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

    @Test fun editLivePeerThenResetFromSavedListWhileOffline() = withScreen { screen ->
        WidgetDevices.select(app, host, feed, SystemClock.elapsedRealtime(), listOf("server"))
        screen.update(CapacityUpdate(feed, null, null))
        fun server() = screen.getView(0, null, screen.root)
        server().press("Customize home")
        val edit = ShadowDialog.getLatestDialog().sheet()
        edit.all().filterIsInstance<EditText>().single().setText("Vault")
        edit.press("Server")
        edit.press("Violet")
        assertTrue(edit.shows("Vault"))
        assertTrue(edit.shows("Tailscale · home"))
        assertEquals(DeviceStyle(), DeviceStyles.get(app, "server"))
        edit.press("Save changes")
        assertEquals(DeviceStyle("Vault", "server", "violet"), DeviceStyles.get(app, "server"))
        assertTrue(server().shows("Vault") && server().shows("home"))
        assertEquals("home", screen.getItem(0).name)
        assertEquals("home", WidgetDevices.selected(app).single().name)
        screen.root.layoutForPhone()
        val widget = screen.root.all().filterIsInstance<TextView>().single { it.text == "Widget devices" }
        assertTrue((widget.parent as View).performClick())
        val list = ShadowDialog.getLatestDialog() as AlertDialog
        assertTrue(list.listView.getItemAtPosition(0).toString().contains("Vault · home"))
        list.cancel()
        shadowOf(Looper.getMainLooper()).idle()
        screen.update(CapacityUpdate(null, CapacityIssue.UNAVAILABLE, null))
        screen.root.layoutForPhone()
        screen.root.press("Customize Vault")
        val reset = ShadowDialog.getLatestDialog().sheet()
        reset.press("Reset")
        assertEquals("Vault", DeviceStyles.get(app, "server").alias)
        reset.press("Save changes")
        assertEquals(DeviceStyle(), DeviceStyles.get(app, "server"))
        assertEquals("server", WidgetDevices.selected(app).single().id)
    }

    @Test fun editPhoneBeforeCheckingAndKeepCustomNameAfterTheFirstReading() = withScreen { screen ->
        screen.root.layoutForPhone()
        screen.root.press("Customize This phone")
        val edit = ShadowDialog.getLatestDialog().sheet()
        val name = edit.all().filterIsInstance<EditText>().single()
        name.setText("x".repeat(33))
        assertFalse(edit.button("Save changes").isEnabled)
        name.setText("Pocket")
        edit.press("Phone")
        edit.press("Blue")
        edit.press("Save changes")
        assertEquals(DeviceStyle("Pocket", "phone", "blue"), DeviceStyles.get(app, null))
        screen.local(syntheticPhone())
        screen.root.layoutForPhone()
        assertTrue(screen.root.shows("Pocket") && screen.root.shows("This phone"))
        screen.root.press("Customize Pocket")
        val cancel = ShadowDialog.getLatestDialog().sheet()
        cancel.press("Reset")
        cancel.press("Cancel")
        assertEquals("Pocket", DeviceStyles.get(app, null).alias)
    }

    @Test fun lightAndDarkEditorsOfferEveryChoiceWithAVisibleSaveAction() {
        for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            Store.setWidgetAppearance(app, WidgetAppearance(mode))
            withScreen { screen ->
                screen.update(CapacityUpdate(feed, null, null))
                val pc = (0 until screen.count).single { screen.getItem(it).id == "pc" }
                screen.getView(pc, null, screen.root).press("Customize studio")
                val sheet = ShadowDialog.getLatestDialog().sheet()
                sheet.all().filterIsInstance<EditText>().single().setText("Studio")
                assertEquals(14, DeviceSymbols.icons.size)
                assertEquals(6, DeviceSymbols.colors.size)
                for (choice in DeviceSymbols.icons.values + DeviceSymbols.colors.values + listOf("Auto", "Theme")) {
                    sheet.press(choice)
                    assertTrue(sheet.button(choice).isSelected)
                }
                sheet.press("Laptop")
                sheet.press("Blue")
                sheet.capture("device-editor-" + mode.name.lowercase())
                sheet.capture("device-editor-small-" + mode.name.lowercase(), 296, 320)
                sheet.press("Cancel")
            }
        }
    }
}
