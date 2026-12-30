package io.github.faisalmahdy.roomleft

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import java.io.File

/** Draws a whole window to build/reports/phone, at a phone's size unless a page needs its full length. */
internal fun View.snapshot(name: String, width: Int = 1080, height: Int = 2340) {
    measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
        View.MeasureSpec.makeMeasureSpec(height, View.MeasureSpec.EXACTLY))
    layout(0, 0, width, height)
    val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    draw(Canvas(bitmap))
    val file = File("build/reports/phone/$name.png")
    file.parentFile?.mkdirs()
    file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    bitmap.recycle()
}
