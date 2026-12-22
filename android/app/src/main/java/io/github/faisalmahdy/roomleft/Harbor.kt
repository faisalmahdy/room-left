package io.github.faisalmahdy.roomleft

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Shader
import android.view.View
import kotlin.math.roundToInt

/** The masthead is a reading, too. One boat per account, drawn in stable feed order. */
internal class Harbor(context: Context, list: List<Reading>, now: Long) : View(context) {
    constructor(context: Context) : this(context, emptyList(), 0L)

    private enum class Boat { SAILING, GROUNDED, UNKNOWN }
    private val boats = list.map {
        when {
            Places.blocked(it, now) -> Boat.GROUNDED
            it.ready(now) -> Boat.SAILING
            else -> Boat.UNKNOWN
        }
    }
    private val fog = Boat.UNKNOWN in boats
    private val lit = Boat.GROUNDED in boats || list.any { row ->
        row.fresh(now) && row.limits.any { it.active(now) && !it.reached && it.left <= 10 }
    }
    // Account caps stack. Model choices are alternatives. Unknown accounts add no claimed room.
    private val tide = if (list.isEmpty()) 60 else list.mapIndexed { i, row ->
        if (boats[i] != Boat.SAILING) 0 else row.limits.filter { it.account }.minOfOrNull { it.left }
            ?: row.limits.maxOf { it.left }
    }.average().roundToInt()
    private val water = 126 - (tide * .18f).roundToInt()
    private val p = context.palette
    private val dark = p.dark
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeCap = Paint.Cap.ROUND }
    private val path = Path()

    init {
        if (list.isNotEmpty()) contentDescription = buildString {
            if (fog) append("Fog over the harbor. Some readings are unavailable. ")
            else append("Tide at $tide percent average room. ")
            val grounded = boats.count { it == Boat.GROUNDED }
            if (grounded > 0) append("$grounded of " + list.size + " boats aground. ")
            if (lit) append("The beacon is on. A limit needs attention.")
        }
    }

    private fun mix(a: Int, b: Int, percent: Int): Int {
        fun channel(shift: Int) = (((a shr shift) and 255) * (100 - percent) +
            ((b shr shift) and 255) * percent) / 100
        return Color.rgb(channel(16), channel(8), channel(0))
    }
    private fun alpha(c: Int, opacity: Int) = (c and 0xffffff) or (opacity shl 24)
    private fun tint(day: Int, night: Int, amount: Int = 22) =
        mix(if (dark) night else day, p.mint, amount)
    private val near = tint(0x153d46, 0x081c29, 5)
    private val ridge = tint(0x276569, 0x0c3343, 10)
    private val foam = tint(0xf4fffa, 0x89dfd0, 15)
    private val sun = if (dark) 0xfffff5cf.toInt() else 0xffffb575.toInt()
    private val gold = 0xffffe397.toInt()
    private val clamp = Shader.TileMode.CLAMP
    private fun wash(y: Int, end: Int, vararg colors: Int) =
        LinearGradient(0f, y.toFloat(), 0f, end.toFloat(), colors, null, clamp)
    private val sky = wash(0, 117, mix(p.night, p.mint, 9), tint(0xe6f5ef, 0x1e414e, 13),
        tint(0xfff7e2, 0x69858a, 8))
    private val sea = wash(water, 166, tint(0x64b9b1, 0x277285), tint(0xb8e2d5, 0x173d50, 10))
    private val halo = RadialGradient(284f, 71f, 55f, alpha(sun, 126), alpha(sun, 0), clamp)
    private val beam = LinearGradient(224f, 0f, 368f, 0f, alpha(gold, 0), alpha(gold, 192), clamp)
    private val lamp = RadialGradient(368f, 50f, 21f, gold, alpha(gold, 0), clamp)
    private val mist = wash(72, 146, alpha(foam, 0), alpha(foam, 105), alpha(foam, 12),
        alpha(foam, 65), alpha(foam, 0))
    private val leftFade = LinearGradient(200f, 0f, 309f, 0f, intArrayOf(p.night, alpha(p.night, 220),
        alpha(p.night, 62), alpha(p.night, 0)), floatArrayOf(0f, .38f, .72f, 1f), clamp)
    private val topFade = wash(0, 47, p.night, alpha(p.night, 60), alpha(p.night, 0))
    private val bottomFade = wash(128, 168, alpha(p.night, 0), alpha(p.night, 60), p.night)

    // A short screen gets an AT_MOST pass from ScrollView.fillViewport. Taking the entire
    // allowance there pushes Connect below the fold. Let the text set the actual height.
    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), resolveSize(context.dp(146), heightMeasureSpec))
    }

    // Coordinates use a 416 by 168 design grid. Keep the lamp circular on tablets and narrow phones.
    override fun onDraw(canvas: Canvas) = with(canvas) {
        val w = this@Harbor.width
        val h = this@Harbor.height
        val unit = minOf(w / 416f, h / 168f)
        if (unit <= 0f) return@with
        save()
        translate(w - 416f * unit, h - 168f * unit)
        scale(unit, unit)
        layer(sky)
        layer(halo)
        drawCircle(284f, 71f, 16f, color(sun))
        if (dark) {
            for (i in 0..22) drawCircle(217f + i * 53 % 196, 12f + i * 29 % 57,
                if (i % 4 == 0) 1.2f else .65f, color(alpha(foam, 145)))
            polygon(foam, 321,25, 322,29, 326,30, 322,31, 321,35, 320,31, 316,30, 320,29)
        } else {
            drawRoundRect(293f, 36f, 337f, 40f, 2f, 2f, color(0x94ffffff.toInt()))
            drawRoundRect(309f, 33f, 328f, 38f, 2f, 2f, paint)
        }
        val gull = tint(0x467476, 0x91c4ca)
        for (i in 0..1) {
            val x = 246 + i * 14
            val y = 54 - i * 10
            line(gull, x, y, x + 5, y + 2, 1.3f)
            line(gull, x + 5, y + 2, x + 10, y - 2, 1.3f)
        }
        polygon(tint(0x9fcac5, 0x497380), 185,89, 228,75, 246,80, 257,78, 276,87, 292,92,
            315,82, 327,84, 358,73, 384,76, 416,60, 416,140, 185,140)
        polygon(tint(0x65a7a3, 0x305464), 185,106, 228,89, 248,94, 263,91, 281,97, 300,100,
            324,95, 333,91, 348,90, 368,82, 395,79, 416,72, 416,141, 185,141)
        line(foam, 242, 93, 242, 133, 3.4f)
        for (y in 93..125 step 8) line(near, 242, y, 242, y + 3, 3.4f)
        line(near, 239, 92, 245, 92, 1.5f)
        layer(sea, water)
        for (i in 0..15) {
            val x = 277 + i * 11 % 17
            val y = water + 2 + i * 2
            val half = 16 - i / 2 - (i * 7 % 9)
            line(alpha(sun, 165 - i * 10), x - half, y, x + half, y)
            val ripple = 215 + (i * 29 % 118)
            line(alpha(foam, 105), ripple, y + 2, ripple + 13, y + 2, .7f)
        }
        for (i in boats.indices) boat(i)
        if (lit) {
            paint.shader = beam
            polygon(Color.WHITE, 219,37, 368,50, 219,74)
            paint.shader = null
            layer(lamp)
        }
        lighthouse()
        if (fog) layer(mist)
        layer(topFade)
        layer(bottomFade)
        layer(leftFade)
        restore()
    }

    private fun Canvas.boat(i: Int) {
        val columns = minOf(boats.size, 4)
        val row = i / 4
        val crowded = boats.size > 4
        val center = if (crowded) 282f else 288f
        val spacing = if (crowded) 19f else 21f
        val x = center + ((i % 4) - (columns - 1) / 2f) * spacing + row * 8
        save()
        translate(x, water + if (crowded) row * 13f + 1 else 2f)
        if (crowded) scale(.79f, .79f)
        val hull = if (boats[i] == Boat.UNKNOWN) alpha(foam, 125) else near
        if (boats[i] == Boat.GROUNDED) {
            drawOval(-10f, 0f, 10f, 5f, color(tint(0x98c4bf, 0x528092)))
            rotate(-14f)
            line(near, 0, -16, 5, -14, 1.5f)
        } else {
            polygon(if (boats[i] == Boat.UNKNOWN) hull else foam, 1,-15, 8,-4, 1,-4)
            if (boats[i] == Boat.SAILING) polygon(alpha(foam, 192), -1,-12, -7,-4, -1,-4)
            line(alpha(foam, 151), -5, 4, 5, 4)
        }
        line(hull, 0, -16, 0, -2, 1.3f)
        polygon(hull, -8,-2, 8,-2, 5,2, -5,2)
        restore()
    }

    private fun Canvas.lighthouse() {
        val white = tint(0xfffaea, 0xd5e0d7, 7)
        val shade = tint(0x98c4bf, 0x528092, 10)
        val red = mix(if (dark) 0xb45347 else 0xea7455, p.coral, 16)
        polygon(ridge, 338,116, 373,103, 400,85, 416,80, 416,168, 338,168)
        polygon(white, 362,56, 374,56, 379,106, 357,106)
        polygon(shade, 370,56, 374,56, 379,106, 370,106)
        polygon(red, 361,68, 375,68, 376,78, 360,78)
        polygon(red, 359,89, 377,89, 378,98, 358,98)
        line(near, 368, 36, 368, 42, 1.3f)
        polygon(near, 359,46, 368,39, 377,46)
        polygon(near, 358,54, 378,54, 375,59, 361,59)
        drawRect(362f, 46f, 374f, 54f, color(if (lit) gold else shade))
        for (x in 362..374 step 4) line(near, x, 46, x, 54, 1.3f)
        line(near, 365, 82, 365, 85, 1.8f)
        polygon(white, 380,95, 388,87, 396,95, 396,106, 380,106)
        polygon(shade, 396,94, 408,94, 408,106, 396,106)
        polygon(red, 377,96, 387,85, 402,85, 412,96, 394,96, 388,89, 381,96)
        polygon(tint(0x439586, 0x19505a), 329,123, 345,111, 353,110, 358,104, 370,105,
            378,108, 386,105, 416,96, 416,168, 329,168)
        polygon(ridge, 305,168, 314,150, 323,146, 322,133, 336,121, 349,119, 358,113, 367,114, 375,111, 384,113,
            407,101, 416,104, 416,168, 322,168)
        polygon(near, 316,168, 321,153, 334,148, 335,139, 347,128, 356,127, 362,120, 370,124, 381,120, 390,122,
            403,113, 416,111, 416,168, 335,168)
        for (i in 0..2) {
            val x = 393 + 11 * i
            val y = 89 - 12 * i
            for (j in 0..3) {
                val radius = 5 + j * 2 + i
                val base = y + 13 + j * 7 + i * 4
                polygon(near, x, base - 17 - i * 4, x - radius,base, x + radius,base)
            }
            line(near, x, y + 27, x, 122, 3f)
        }
    }

    private fun color(value: Int): Paint {
        paint.color = value
        return paint
    }
    private fun Canvas.layer(shader: Shader, y: Int = 0) {
        paint.shader = shader
        drawRect(0f, y.toFloat(), 416f, 168f, color(Color.WHITE))
        paint.shader = null
    }
    private fun Canvas.line(c: Int, x: Int, y: Int, endX: Int, endY: Int, stroke: Float = 1f) {
        paint.strokeWidth = stroke
        drawLine(x.toFloat(), y.toFloat(), endX.toFloat(), endY.toFloat(), color(c))
    }
    private fun Canvas.polygon(c: Int, vararg xy: Int) {
        path.rewind()
        path.moveTo(xy[0].toFloat(), xy[1].toFloat())
        for (i in 2 until xy.size step 2) path.lineTo(xy[i].toFloat(), xy[i + 1].toFloat())
        path.close()
        drawPath(path, color(c))
    }
}
