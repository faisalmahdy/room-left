package io.github.faisalmahdy.roomleft

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface

/** RemoteViews cannot host custom views. Draw only the icon and ring, leaving text native. */
internal fun Context.widgetDial(id: String, percent: Int?, stale: Boolean, account: Int?, colors: RoomPalette): Bitmap {
    // One small bitmap per provider is shared by all sizes of the same snapshot.
    val size = dp(64).coerceAtMost(256)
    val image = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(image)
    canvas.scale(size / 64f, size / 64f)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 4.5f
        // A neutral translucent track works on both backgrounds with one shared bitmap.
        color = 0x5481848D
    }
    // A credit balance has no denominator, so it gets the mark and no quota track.
    if (id != HIGGSFIELD) canvas.drawCircle(32f, 32f, 29f, paint)
    if (id != HIGGSFIELD && percent != null && percent > 0) {
        paint.color = if (stale) colors.dim else colors.meter(percent)
        paint.strokeCap = Paint.Cap.ROUND
        canvas.drawArc(3f, 3f, 61f, 61f, -90f, percent * 3.6f, false, paint)
    }
    val logo = requireNotNull(getDrawable(logoResource(id))).mutate()
    val inset = when (providerOf(id)) {
        HIGGSFIELD -> 7
        "antigravity" -> 11
        "claude" -> 15
        else -> 16
    }
    logo.setBounds(inset, inset, 64 - inset, 64 - inset)
    if (stale || (percent == null && id != HIGGSFIELD)) logo.alpha = 165
    logo.draw(canvas)
    // A number remains legible when two subscriptions share a logo and names
    // are hidden. Keep the opposite corner free for the stale clock.
    if (account != null) {
        paint.style = Paint.Style.FILL
        paint.color = colors.night
        canvas.drawCircle(51f, 13f, 13f, paint)
        paint.color = colors.mint
        paint.textAlign = Paint.Align.CENTER
        paint.typeface = Typeface.DEFAULT_BOLD
        paint.textSize = 21f
        canvas.drawText(account.toString(), 51f, 13f - (paint.ascent() + paint.descent()) / 2f, paint)
    }
    if (stale) {
        // A clock also distinguishes a cached reading when the strip has no header.
        paint.style = Paint.Style.FILL
        paint.color = colors.night
        canvas.drawCircle(53f, 53f, 11f, paint)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 2.5f
        paint.color = colors.dim
        canvas.drawCircle(53f, 53f, 8f, paint)
        canvas.drawLine(53f, 49f, 53f, 53f, paint)
        canvas.drawLine(53f, 53f, 56f, 55f, paint)
    }
    return image
}
