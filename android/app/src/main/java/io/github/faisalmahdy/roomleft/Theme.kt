package io.github.faisalmahdy.roomleft

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.roundToInt

internal val ink = 0xFFF2FAF9.toInt()
internal val dim = 0xFFA8BDC6.toInt()
internal val mint = 0xFF6BE1C1.toInt()
internal val low = 0xFFFFBC71.toInt()
internal val coral = 0xFFFF9395.toInt()
internal val night = 0xFF0D181F.toInt()
internal val panel = 0xFF18272F.toInt()
internal val border = 0xFF2A404A.toInt()
internal const val FULL = ViewGroup.LayoutParams.MATCH_PARENT
internal const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT

internal fun Context.dp(size: Int) = (size * resources.displayMetrics.density).roundToInt()
internal fun View.pad(x: Int, y: Int = x) = setPadding(context.dp(x), context.dp(y), context.dp(x), context.dp(y))
internal fun Context.shape(color: Int, corner: Int, outline: Int? = null) = GradientDrawable().apply {
    cornerRadius = dp(corner).toFloat()
    setColor(color)
    outline?.let { setStroke(dp(1), it) }
}
internal fun View.tap(action: () -> Unit) {
    val mask = context.shape(Color.WHITE, 14)
    background = RippleDrawable(ColorStateList.valueOf(0x336BE1C1), background, mask)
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
        if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        includeFontPadding = false
        gravity = Gravity.CENTER_VERTICAL
    }
internal fun logoResource(id: String) = when (providerOf(id)) {
    "codex" -> R.drawable.logo_codex
    "claude" -> R.drawable.logo_claude
    "grok" -> R.drawable.logo_grok
    "antigravity" -> R.drawable.logo_antigravity
    else -> R.drawable.tide
}
internal fun Context.logo(id: String) = ImageView(this).apply { setImageResource(logoResource(id)) }
internal fun Context.button(title: String, primary: Boolean = false, action: () -> Unit) =
    text(title, 15, if (primary) night else mint, true).apply {
        minimumHeight = dp(48)
        background = shape(if (primary) mint else 0xFF1C373B.toInt(), 15)
        pad(13, 10)
        gravity = Gravity.CENTER
        tap(action)
    }
internal fun shade(left: Int) = when {
    left <= 10 -> coral
    left <= 30 -> low
    else -> mint
}

/** Paint against the actual measured bounds on the first frame, including after rotation. */
internal class Meter(context: Context, private val percent: Int, private val fill: Int) : View(context) {
    constructor(context: Context) : this(context, 0, mint)
    private val brush = Paint(Paint.ANTI_ALIAS_FLAG)
    override fun onDraw(canvas: Canvas) {
        val radius = height / 2f
        brush.color = 0xFF344953.toInt()
        canvas.drawRoundRect(0f, 0f, width.toFloat(), height.toFloat(), radius, radius, brush)
        if (percent > 0) {
            brush.color = fill
            canvas.drawRoundRect(0f, 0f, width * percent / 100f, height.toFloat(), radius, radius, brush)
        }
    }
}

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
