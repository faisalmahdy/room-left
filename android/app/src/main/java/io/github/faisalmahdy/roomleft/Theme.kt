package io.github.faisalmahdy.roomleft

import android.app.Activity
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Build
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.roundToInt

internal val Context.ink get() = palette.ink
internal val Context.dim get() = palette.dim
internal val Context.mint get() = palette.mint
internal val Context.low get() = palette.low
internal val Context.coral get() = palette.coral
internal val Context.night get() = palette.night
internal val Context.panel get() = palette.panel
internal val Context.border get() = palette.border
internal const val FULL = ViewGroup.LayoutParams.MATCH_PARENT
internal const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT

internal fun Activity.dashboardContent(root: View) {
    @Suppress("DEPRECATION")
    if (Build.VERSION.SDK_INT in 30..34) window.setDecorFitsSystemWindows(false)
    root.setBackgroundColor(night)
    root.setOnApplyWindowInsetsListener { v, insets ->
        if (Build.VERSION.SDK_INT >= 30) {
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
        }
        insets
    }
    setContentView(root)
}

internal fun Activity.dashboardBars() {
    if (Build.VERSION.SDK_INT >= 30) {
        val bars = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
            android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        window.insetsController?.setSystemBarsAppearance(if (palette.dark) 0 else bars, bars)
    }
}

internal fun Context.dp(size: Int) = (size * resources.displayMetrics.density).roundToInt()
internal fun View.pad(x: Int, y: Int = x) = setPadding(context.dp(x), context.dp(y), context.dp(x), context.dp(y))
internal fun Context.shape(color: Int, corner: Int, outline: Int? = null) = GradientDrawable().apply {
    cornerRadius = dp(corner).toFloat()
    setColor(color)
    outline?.let { setStroke(dp(1), it) }
}
internal fun View.tap(action: () -> Unit) {
    val mask = context.shape(Color.WHITE, 14)
    background = RippleDrawable(ColorStateList.valueOf(context.palette.track), background, mask)
    isFocusable = true
    setOnClickListener { action() }
}
internal fun Context.column() = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
internal fun Context.row() = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
internal fun <T: View> LinearLayout.put(child: T, w: Int = FULL, h: Int = WRAP, weight: Float = 0f,
                                      top: Int = 0, start: Int = 0): T {
    addView(child, LinearLayout.LayoutParams(w, h, weight).also {
        it.topMargin = context.dp(top)
        it.marginStart = context.dp(start)
    })
    return child
}
internal fun Context.text(value: String, size: Int = 14, color: Int = ink, bold: Boolean = false) =
    TextView(this).apply {
        text = value
        setTextColor(color)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, size.toFloat())
        val face = context.currentPalette.font
        if (face != null) typeface = Typeface.create(face, if (bold) Typeface.BOLD else Typeface.NORMAL)
        else if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        includeFontPadding = false
        gravity = Gravity.CENTER_VERTICAL
    }
internal fun logoResource(id: String) = when (providerOf(id)) {
    "codex" -> R.drawable.logo_codex
    "claude" -> R.drawable.logo_claude
    "grok" -> R.drawable.logo_grok
    "antigravity" -> R.drawable.logo_antigravity
    HIGGSFIELD -> R.drawable.logo_higgsfield
    else -> R.drawable.tide
}
internal fun Context.logo(id: String) = ImageView(this).apply { setImageResource(logoResource(id)) }
internal fun Context.button(title: String, primary: Boolean = false, action: () -> Unit) =
    text(title, 15, if (primary) night else mint, true).apply {
        minimumHeight = dp(48)
        background = shape(if (primary) mint else palette.soft, 15)
        pad(13, 10)
        gravity = Gravity.CENTER
        tap(action)
    }
internal fun Context.shade(left: Int) = palette.shade(left)

/** Keep the lighthouse at the right edge without stretching the moon on narrow screens. */
internal class Coast(context: Context) : ImageView(context) {
    init {
        setImageResource(R.drawable.coast)
        scaleType = ScaleType.MATRIX
    }
    override fun onSizeChanged(w: Int, h: Int, oldW: Int, oldH: Int) {
        super.onSizeChanged(w, h, oldW, oldH)
        val scale = maxOf(w.toFloat() / drawable.intrinsicWidth, h.toFloat() / drawable.intrinsicHeight)
        imageMatrix = Matrix().apply {
            setScale(scale, scale)
            postTranslate((w - scale * drawable.intrinsicWidth) * .76f, (h - scale * drawable.intrinsicHeight) * .6f)
        }
    }
}

internal fun remaining(time: Long, now: Long): String {
    val mins = (time - now + MINUTE - 1) / MINUTE
    return when {
        mins <= 0 -> "Due"
        mins >= 1440 -> "${mins / 1440}d ${mins % 1440 / 60}h"
        mins >= 60 -> "${mins / 60}h ${mins % 60}m"
        else -> "${mins}m"
    }
}
