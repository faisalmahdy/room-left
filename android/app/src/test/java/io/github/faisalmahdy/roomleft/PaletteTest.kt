package io.github.faisalmahdy.roomleft

import android.app.Application
import android.graphics.Color
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PaletteTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()

    @Test fun palettesKeepTextReadableAndWarningsConsistent() {
        assertEquals(15, Palette.entries.size)
        assertEquals(PaletteChoice(), PaletteChoice.from("unknown", "unknown"))
        for (item in Palette.entries) for (dark in listOf(false, true)) {
            val c = item.colors(dark)
            val tide = Palette.TIDE.colors(dark)
            assertEquals(tide.coral, c.meter(10))
            assertEquals(tide.low, c.meter(11))
            assertEquals(tide.low, c.meter(30))
            assertEquals(c.healthy, c.meter(31))
            for (fg in listOf(c.ink, c.dim, c.mint, c.low, c.coral)) {
                for (bg in listOf(c.night, c.panel)) {
                    val a = Color.luminance(fg) + .05
                    val b = Color.luminance(bg) + .05
                    assertTrue("${item.label}, dark=$dark", maxOf(a, b) / minOf(a, b) >= 4.5)
                }
            }
        }
        for (item in listOf(Palette.T3_CHAT, Palette.EMBER)) {
            for (c in listOf(item.light, item.dark)) assertNotEquals(c.mint, c.healthy)
        }
    }

    @Test fun widgetDistinguishesFractionalRoomFromAnExhaustedLimit() {
        val now = System.currentTimeMillis()
        for (reached in listOf(false, true)) {
            val limit = Quota("5-hour", 0, null, reached = reached)
            val r = Reading("codex", "Codex", now, listOf(limit), null, null, null)
            val views = RoomWidget.layouts(app, listOf(r), now).values.first()
            val widget = views.apply(app, FrameLayout(app))
            val expected = if (reached) "0%" else "<1%"
            assertEquals(expected, widget.findViewById<TextView>(R.id.widget_value).text.toString())
            assertTrue(widget.findViewById<View>(R.id.widget_entry).contentDescription.contains(expected))
        }
    }

    @Test fun splitPaletteSurvivesRotationAndOnlyAppliesWhenConfirmed() {
        val editor = Robolectric.buildActivity(WidgetStyleActivity::class.java).setup()
        fun View.labels(): List<TextView> = when (this) {
            is TextView -> listOf(this)
            is ViewGroup -> (0 until childCount).flatMap { getChildAt(it).labels() }
            else -> emptyList()
        }
        fun click(label: String) = editor.get().window.decorView.labels().single { it.text == label }.performClick()
        click(app.getString(R.string.palette_split))
        click("Light")
        click("Motel")
        click("Dark")
        click("Phosphor")
        editor.recreate()
        assertEquals(WidgetAppearance(), Store.widgetAppearance(app))
        click("System")
        click(app.getString(R.string.widget_apply))
        assertEquals(PaletteChoice(Palette.PHOSPHOR, Palette.MOTEL), Store.widgetAppearance(app).palette)
        editor.pause().stop().destroy()

        // A launcher may apply the very same RemoteViews after a change of appearance.
        val views = RoomWidget.layouts(app, emptyList(), System.currentTimeMillis()).values.first()
        try {
            for (dark in listOf(true, false)) {
                RuntimeEnvironment.setQualifiers(if (dark) "+night" else "+notnight")
                val expected = if (dark) Palette.PHOSPHOR.dark else Palette.MOTEL.light
                val widget = views.apply(app, FrameLayout(app))
                assertSame(expected, app.palette)
                assertEquals(expected.mint, widget.findViewById<TextView>(R.id.widget_empty).currentTextColor)
                assertEquals(expected.night, widget.backgroundTintList?.defaultColor)
            }
        } finally {
            RuntimeEnvironment.setQualifiers("+notnight")
        }
    }
}
