package io.github.faisalmahdy.roomleft

import android.content.Context
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.drawable.Drawable
import android.widget.ImageView

/** Line icons on the same 24-unit grid and stroke as [DeviceSymbols], drawn at any size. */
internal class Glyph(name: String, tint: Int) : Drawable() {
    private val path = Path().apply(shapes.getValue(name))
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = tint
        style = Paint.Style.STROKE
        strokeWidth = 1.8f
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }

    override fun draw(canvas: Canvas) {
        val size = minOf(bounds.width(), bounds.height())
        canvas.save()
        canvas.translate(bounds.exactCenterX() - size / 2f, bounds.exactCenterY() - size / 2f)
        canvas.scale(size / 24f, size / 24f)
        canvas.drawPath(path, paint)
        canvas.restore()
    }

    override fun setAlpha(alpha: Int) { paint.alpha = alpha }
    override fun setColorFilter(filter: ColorFilter?) { paint.colorFilter = filter }
    @Deprecated("Deprecated in Java")
    override fun getOpacity() = PixelFormat.TRANSLUCENT

    companion object {
        private fun Path.line(x: Float, y: Float, endX: Float, endY: Float) {
            moveTo(x, y)
            lineTo(endX, endY)
        }
        private fun Path.box(left: Float, top: Float, right: Float, bottom: Float, radius: Float = 2f) =
            addRoundRect(left, top, right, bottom, radius, radius, Path.Direction.CW)

        private fun shape(draw: Path.() -> Unit) = draw

        private val shapes = mapOf(
            "refresh" to shape {
                val ring = RectF(3f, 3f, 21f, 21f)
                addArc(ring, 225f, 135f)
                line(5.6f, 5.6f, 3f, 8f)
                moveTo(3f, 3f); lineTo(3f, 8f); lineTo(8f, 8f)
                addArc(ring, 45f, 135f)
                line(18.4f, 18.4f, 21f, 16f)
                moveTo(16f, 16f); lineTo(21f, 16f); lineTo(21f, 21f)
            },
            "glance" to shape {
                for (y in listOf(6.5f, 12f, 17.5f)) {
                    moveTo(2.5f, y)
                    quadTo(4.9f, y - 3.2f, 7.25f, y)
                    quadTo(9.6f, y + 3.2f, 12f, y)
                    quadTo(14.4f, y - 3.2f, 16.75f, y)
                    quadTo(19.1f, y + 3.2f, 21.5f, y)
                }
            },
            "limits" to shape {
                line(4f, 6f, 20f, 6f)
                line(4f, 12f, 14.5f, 12f)
                line(4f, 18f, 9f, 18f)
            },
            "devices" to shape {
                box(2.5f, 4f, 21.5f, 17f)
                line(8f, 21f, 16f, 21f)
                line(12f, 17f, 12f, 21f)
            },
            "dates" to shape {
                box(3f, 5f, 21f, 21f, 2.5f)
                line(3f, 10f, 21f, 10f)
                line(8f, 3f, 8f, 7f)
                line(16f, 3f, 16f, 7f)
            },
            "settings" to shape {
                for ((y, knob) in listOf(6f to 15f, 12f to 8f, 18f to 13f)) {
                    line(3f, y, knob - 2.4f, y)
                    addCircle(knob, y, 2.4f, Path.Direction.CW)
                    line(knob + 2.4f, y, 21f, y)
                }
            },
            "clock" to shape {
                addCircle(12f, 12f, 9f, Path.Direction.CW)
                moveTo(12f, 7f); lineTo(12f, 12f); lineTo(15.5f, 14f)
            },
            "open" to shape { moveTo(9f, 6f); lineTo(15f, 12f); lineTo(9f, 18f) },
            "down" to shape { moveTo(6f, 9f); lineTo(12f, 15f); lineTo(18f, 9f) },
            "up" to shape { moveTo(6f, 15f); lineTo(12f, 9f); lineTo(18f, 15f) }
        )
    }
}

internal fun Context.glyph(name: String, tint: Int) = ImageView(this).apply { setImageDrawable(Glyph(name, tint)) }
