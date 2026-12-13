package io.github.faisalmahdy.roomleft

import android.content.Context
import android.content.res.Configuration
import android.os.Build
import android.widget.RemoteViews

internal enum class WidgetMode(val label: Int, val glass: Int, val solid: Int) {
    SYSTEM(R.string.widget_system, R.drawable.widget_background, R.drawable.widget_solid),
    LIGHT(R.string.widget_light, R.drawable.widget_glass_light, R.drawable.widget_solid_light),
    DARK(R.string.widget_dark, R.drawable.widget_glass_dark, R.drawable.widget_solid_dark)
}

internal data class WidgetAppearance(val mode: WidgetMode = WidgetMode.SYSTEM, val glass: Boolean = true)

/** The launcher may reinflate the same RemoteViews when the phone changes theme. */
internal class WidgetPalette(context: Context, style: WidgetAppearance) {
    val background = if (style.glass) style.mode.glass else style.mode.solid

    private val followSystem = style.mode == WidgetMode.SYSTEM
    private val colors = when (style.mode) {
        WidgetMode.SYSTEM -> context
        else -> context.createConfigurationContext(Configuration().apply {
            uiMode = if (style.mode == WidgetMode.DARK) Configuration.UI_MODE_NIGHT_YES
                     else Configuration.UI_MODE_NIGHT_NO
        })
    }

    fun text(view: RemoteViews, id: Int, color: Int) {
        if (Build.VERSION.SDK_INT >= 31 && followSystem) {
            view.setColor(id, "setTextColor", color)
        } else {
            view.setTextColor(id, colors.getColor(color))
        }
    }
}
