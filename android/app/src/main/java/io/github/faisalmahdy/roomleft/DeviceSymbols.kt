package io.github.faisalmahdy.roomleft

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path

/** The same 24-unit drawings and keys as the desktop picker in app/ui/device-manager.js. */
internal object DeviceSymbols {
    private class Symbol(val label: String, val draw: Path.() -> Unit)
    private class Ink(val label: String, val light: Int, val dark: Int)

    private fun Path.box(left: Float, top: Float, right: Float, bottom: Float, radius: Float = 2f) =
        addRoundRect(left, top, right, bottom, radius, radius, Path.Direction.CW)

    private fun Path.line(x: Float, y: Float, endX: Float, endY: Float) {
        moveTo(x, y)
        lineTo(endX, endY)
    }

    private fun Path.dot(x: Float, y: Float) = line(x, y, x + .1f, y)

    private val shapes = mapOf(
        "laptop" to Symbol("Laptop") {
            box(4f, 4f, 20f, 16f, 1.8f)
            line(4f, 16f, 2f, 19f)
            quadTo(2f, 20f, 3.5f, 20f)
            lineTo(20.5f, 20f)
            quadTo(22f, 20f, 22f, 19f)
            lineTo(20f, 16f)
        },
        "desktop" to Symbol("Desktop") {
            box(2.5f, 4f, 21.5f, 17f)
            line(8f, 21f, 16f, 21f)
            line(12f, 17f, 12f, 21f)
        },
        "tower" to Symbol("Tower") {
            box(6f, 2f, 18f, 22f)
            line(9.5f, 6f, 14.5f, 6f)
            line(9.5f, 9.5f, 14.5f, 9.5f)
            addCircle(12f, 17f, 1.2f, Path.Direction.CW)
        },
        "mini" to Symbol("Mini PC") {
            line(2f, 13f, 4.8f, 6.5f)
            quadTo(5.2f, 5f, 7f, 5f)
            lineTo(17f, 5f)
            quadTo(18.8f, 5f, 19.2f, 6.5f)
            lineTo(22f, 13f)
            box(2f, 12f, 22f, 19f, 2.5f)
            line(6f, 15.5f, 9f, 15.5f)
            dot(17f, 15.5f)
        },
        "server" to Symbol("Server") {
            for (y in listOf(7f, 17f)) {
                box(3f, y - 4f, 21f, y + 4f)
                dot(7f, y)
                line(13f, y, 17f, y)
            }
        },
        "drive" to Symbol("Storage") {
            box(5f, 2f, 19f, 22f, 2.5f)
            addCircle(12f, 10f, 4f, Path.Direction.CW)
            line(12f, 10f, 15f, 13f)
            line(9f, 18f, 11f, 18f)
            dot(15f, 18f)
        },
        "cloud" to Symbol("Cloud") {
            moveTo(7f, 19f)
            cubicTo(1f, 19f, 0f, 10.5f, 5.8f, 9.15f)
            cubicTo(7.5f, 1.8f, 18f, 2.5f, 18.7f, 10.15f)
            cubicTo(24f, 11f, 23.5f, 19f, 18f, 19f)
            close()
        },
        "phone" to Symbol("Phone") {
            box(6f, 2f, 18f, 22f, 2.5f)
            line(11f, 18.5f, 13f, 18.5f)
        },
        "tablet" to Symbol("Tablet") {
            box(4f, 2f, 20f, 22f, 2.5f)
            line(10f, 18.5f, 14f, 18.5f)
        },
        "terminal" to Symbol("Terminal") {
            box(2f, 4f, 22f, 20f, 3f)
            line(6f, 9f, 9f, 12f)
            lineTo(6f, 15f)
            line(12f, 15f, 17f, 15f)
        },
        "chip" to Symbol("Chip") {
            box(5f, 5f, 19f, 19f)
            addRect(9f, 9f, 15f, 15f, Path.Direction.CW)
            for (pin in listOf(9f, 15f)) {
                line(pin, 2f, pin, 5f)
                line(pin, 19f, pin, 22f)
                line(2f, pin, 5f, pin)
                line(19f, pin, 22f, pin)
            }
        },
        "gamepad" to Symbol("Gaming") {
            line(8f, 6f, 16f, 6f)
            quadTo(20f, 6f, 21f, 11f)
            lineTo(22f, 17f)
            cubicTo(22f, 20f, 19f, 20f, 17f, 18f)
            lineTo(15f, 16f)
            lineTo(9f, 16f)
            lineTo(7f, 18f)
            cubicTo(5f, 20f, 2f, 20f, 2f, 17f)
            lineTo(3f, 11f)
            quadTo(4f, 6f, 8f, 6f)
            close()
            line(6f, 11f, 10f, 11f)
            line(8f, 9f, 8f, 13f)
            dot(15f, 12f)
            dot(17.5f, 10f)
        },
        "home" to Symbol("Home") {
            line(2f, 11f, 12f, 3f)
            lineTo(22f, 11f)
            line(5f, 9f, 5f, 21f)
            lineTo(10f, 21f)
            lineTo(10f, 14f)
            lineTo(14f, 14f)
            lineTo(14f, 21f)
            lineTo(19f, 21f)
            lineTo(19f, 9f)
        },
        "work" to Symbol("Work") {
            box(2f, 6f, 22f, 21f)
            line(9f, 6f, 9f, 3f)
            lineTo(15f, 3f)
            lineTo(15f, 6f)
            moveTo(2f, 12f)
            quadTo(12f, 16f, 22f, 12f)
            line(12f, 13f, 12f, 16f)
        }
    )

    private val inks = mapOf(
        "blue" to Ink("Blue", 0x2263BA, 0x8CBCFF),
        "violet" to Ink("Violet", 0x7847C2, 0xC4A1FF),
        "rose" to Ink("Rose", 0xB42E68, 0xFF98BB),
        "orange" to Ink("Orange", 0xB5530E, 0xFFB273),
        "green" to Ink("Green", 0x227846, 0x74DD9D),
        "graphite" to Ink("Graphite", 0x465366, 0xC1CAD7)
    )
    val icons: Map<String, String> = shapes.mapValues { it.value.label }
    val colors: Map<String, String> = inks.mapValues { it.value.label }

    fun automatic(os: String): String = when (os.lowercase()) {
        "android", "ios" -> "phone"
        "linux" -> "drive"
        else -> "desktop"
    }

    fun tint(color: String, palette: RoomPalette): Int {
        val ink = inks[color] ?: return palette.mint
        return Color.BLACK or if (palette.dark) ink.dark else ink.light
    }

    fun bitmap(icon: String, tint: Int, size: Int): Bitmap {
        val image = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val shape = shapes[icon] ?: shapes.getValue("desktop")
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = tint
            style = Paint.Style.STROKE
            strokeWidth = 1.8f
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
        }
        Canvas(image).apply {
            scale(size / 24f, size / 24f)
            drawPath(Path().apply(shape.draw), paint)
        }
        return image
    }
}
