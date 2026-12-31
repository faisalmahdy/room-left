package io.github.faisalmahdy.roomleft

import android.content.Context
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.drawable.Icon
import android.os.Build
import android.widget.RemoteViews

internal enum class WidgetMode(val label: Int, val glass: Int, val solid: Int) {
    SYSTEM(R.string.widget_system, R.drawable.widget_background, R.drawable.widget_solid),
    LIGHT(R.string.widget_light, R.drawable.widget_glass_light, R.drawable.widget_solid_light),
    DARK(R.string.widget_dark, R.drawable.widget_glass_dark, R.drawable.widget_solid_dark)
}

/** How the Overview widget lays out its readings. Every design shows the same facts. */
internal enum class WidgetDesign(val label: Int) {
    BOARD(R.string.widget_design_board), DIALS(R.string.widget_design_dials),
    FUEL(R.string.widget_design_fuel), TILES(R.string.widget_design_tiles),
    HEADLINE(R.string.widget_design_headline)
}

internal data class WidgetAppearance(
    val mode: WidgetMode = WidgetMode.SYSTEM, val glass: Boolean = true,
    val palette: PaletteChoice = PaletteChoice(), val design: WidgetDesign = WidgetDesign.BOARD
)

/** Android 12+ launchers can switch the same RemoteViews between day and
 * night without asking the app to refresh. Supply both treatments together. */
internal class WidgetPalette(private val context: Context, style: WidgetAppearance) {
    private val background = if (style.glass) style.mode.glass else style.mode.solid
    private val followSystem = style.mode == WidgetMode.SYSTEM
    private val light = style.palette.colors(false)
    private val dark = style.palette.colors(true)
    private val current = if (style.mode.isDark(context)) dark else light

    private val resources = if (followSystem) context.resources else
        context.createConfigurationContext(Configuration().apply {
            uiMode = if (current.dark) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
        }).resources

    fun surface(view: RemoteViews) {
        view.setInt(R.id.widget_root, "setBackgroundResource", background)
        if (Build.VERSION.SDK_INT >= 31) {
            // Keep the gradient's original alpha and clear any previous tint when
            // the launcher reuses a view after returning to the default Tide.
            fun tint(c: RoomPalette) = if (c == Palette.TIDE.colors(c.dark)) null else ColorStateList.valueOf(c.night)
            if (followSystem) view.setColorStateList(R.id.widget_root, "setBackgroundTintList", tint(light), tint(dark))
            else view.setColorStateList(R.id.widget_root, "setBackgroundTintList", tint(current))
        }
    }

    fun refreshIcon(view: RemoteViews, id: Int, busy: Boolean, color: (RoomPalette) -> Int = { it.mint }) {
        view.setImageViewResource(id, if (busy) R.drawable.ic_widget_checking else R.drawable.ic_widget_refresh)
        tint(view, id, color)
    }

    /** Tints a white shape, such as the ring of a pin, in a palette color. */
    fun tint(view: RemoteViews, id: Int, color: (RoomPalette) -> Int) {
        if (Build.VERSION.SDK_INT >= 31) {
            if (followSystem) view.setColorStateList(id, "setImageTintList",
                ColorStateList.valueOf(color(light)), ColorStateList.valueOf(color(dark)))
            else view.setColorStateList(id, "setImageTintList", ColorStateList.valueOf(color(current)))
        } else view.setInt(id, "setColorFilter", color(current))
    }

    /** A palette color at part strength. The strength is the picture's own, since
     * the color filter of an older Android blends a see-through tint with white. */
    fun wash(view: RemoteViews, id: Int, alpha: Int, color: (RoomPalette) -> Int) {
        tint(view, id, color)
        view.setInt(id, "setImageAlpha", alpha)
    }

    /** Text in any palette color, such as the canvas color on a solid tile. */
    fun ink(view: RemoteViews, id: Int, color: (RoomPalette) -> Int) {
        if (Build.VERSION.SDK_INT >= 31 && followSystem) view.setColorInt(id, "setTextColor", color(light), color(dark))
        else view.setTextColor(id, color(current))
    }

    fun fill(view: RemoteViews, id: Int, color: (RoomPalette) -> Int) {
        if (Build.VERSION.SDK_INT >= 31 && followSystem) view.setColorInt(id, "setBackgroundColor", color(light), color(dark))
        else view.setInt(id, "setBackgroundColor", color(current))
    }

    fun text(view: RemoteViews, id: Int, color: Int) {
        // Muted readings and warnings keep the widget's higher-contrast colors
        // across palettes, including on glass over a bright or dark wallpaper.
        if (color != R.color.widget_text && color != R.color.widget_mint) {
            if (Build.VERSION.SDK_INT >= 31 && followSystem) view.setColor(id, "setTextColor", color)
            else view.setTextColor(id, resources.getColor(color, null))
            return
        }
        fun resolve(c: RoomPalette) = if (color == R.color.widget_mint) c.mint else c.ink
        if (Build.VERSION.SDK_INT >= 31 && followSystem) {
            view.setColorInt(id, "setTextColor", resolve(light), resolve(dark))
        } else view.setTextColor(id, resolve(current))
    }

    // Draw only once for all sizes. The preview uses the editor's pending selection.
    fun dial(reading: Reading, percent: Int?, stale: Boolean) = image(R.id.widget_logo) {
        context.widgetDial(reading.id, percent, stale, reading.accountNumber, it)
    }

    fun image(id: Int, draw: (RoomPalette) -> Bitmap): (RemoteViews) -> Unit {
        if (Build.VERSION.SDK_INT >= 31 && followSystem) {
            val day = Icon.createWithBitmap(draw(light))
            val night = Icon.createWithBitmap(draw(dark))
            return { it.setIcon(id, "setImageIcon", day, night) }
        }
        val bitmap = draw(current)
        return { it.setImageViewBitmap(id, bitmap) }
    }
}
