package io.github.faisalmahdy.roomleft

import android.content.Context
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout

/** The five places in the app. Devices is its own activity and shows the same bar. */
internal enum class Tab(val title: String) {
    GLANCE("Glance"), LIMITS("Limits"), DEVICES("Devices"), DATES("Dates"), SETTINGS("Settings")
}

internal fun Context.navBar(current: Tab, select: (Tab) -> Unit): LinearLayout {
    val colors = palette
    val bar = column().apply { setBackgroundColor(colors.night) }
    bar.put(View(this).apply { setBackgroundColor(colors.border) }, FULL, (dp(1) / 2).coerceAtLeast(1))
    val places = bar.put(row()).apply { pad(4, 5) }
    for (tab in Tab.entries) {
        val on = tab == current
        val place = places.put(column(), 0, WRAP, 1f).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            minimumHeight = dp(52)
            contentDescription = tab.title
            isSelected = on
            tap { select(tab) }
        }
        place.put(glyph(tab.name.lowercase(), if (on) colors.mint else colors.dim), dp(54), dp(28)).apply {
            setPadding(0, dp(4), 0, dp(4))
            if (on) background = shape(colors.soft, 14)
        }
        place.put(text(tab.title, 11, if (on) colors.ink else colors.dim, on), WRAP, top = 4)
    }
    return bar
}

/** Distance from the top of [ancestor], through however many containers lie between. */
internal fun View.offsetIn(ancestor: View): Int {
    var y = 0
    var view = this
    while (view !== ancestor) {
        y += view.top
        view = view.parent as? View ?: break
    }
    return y
}
