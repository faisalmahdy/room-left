package io.github.faisalmahdy.roomleft

import android.content.Context
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.view.View
import org.json.JSONArray
import org.json.JSONObject
import java.util.TimeZone

// Preserve the start and the latest point in each time bucket. Repeated pulls
// of one server check must never count as independent observations.
private const val BUCKETS = 144
internal fun JSONObject.samples(): List<Sample> {
    val a = optJSONArray("history") ?: return emptyList()
    return buildList {
        for (i in 0 until minOf(a.length(), BUCKETS + 1)) {
            val pair = a.optJSONArray(i) ?: continue
            val sample = Sample(pair.optLong(0), pair.optInt(1, -1))
            if (sample.left in 0..100 && sample.at > (lastOrNull()?.at ?: 0)) add(sample)
        }
    }
}

private fun List<Sample>.asJson() = JSONArray().also { a ->
    for (point in this) a.put(JSONArray().put(point.at).put(point.left))
}

internal fun JSONObject.recordHistory(old: JSONObject?) {
    val at = optLong("checkedAt")
    val limits = optJSONArray("limits") ?: return
    val previous = old?.optJSONArray("limits")
    val byId = (0 until (previous?.length() ?: 0)).mapNotNull { previous?.optJSONObject(it) }
        .associateBy { it.optString("id") }
    for (i in 0 until limits.length()) {
        val q = limits.optJSONObject(i) ?: continue
        q.remove("history")
        val id = q.optString("id")
        val start = q.optLong("startAt")
        val end = q.optLong("resetAt")
        val left = q.optInt("left", -1)
        if (id.isBlank() || start <= 0 || at !in start until end || left !in 0..100) continue
        val points = byId[id]?.takeIf { it.optLong("startAt") == start && it.optLong("resetAt") == end }
            ?.samples().orEmpty().filterTo(mutableListOf()) { it.at in start until at }
        val width = (end - start) / BUCKETS + 1
        if (points.size > 1 && (points.last().at - start) / width == (at - start) / width)
            points.removeAt(points.lastIndex)
        points.add(Sample(at, left))
        q.put("history", points.asJson())
    }
}

internal data class Projection(val low: Double, val high: Double, val first: Long?, val last: Long?, val text: String)
internal fun Quota.projection(checked: Long): Projection? {
    val start = startAt ?: return null
    val end = resetAt ?: return null
    if (history.size < 2 || history.last().at != checked || reached) return null
    val raw = try {
        Native.forecast(history.asJson().toString(), start, end, checked,
            TimeZone.getDefault().getOffset(checked) / 1000)
    } catch (_: LinkageError) { return null } // No device ABI in local JVM tests.
    val row = JSONObject(raw)
    return if (!row.has("text")) null else Projection(row.getDouble("low"), row.getDouble("high"),
        row.optLong("outFirst").takeIf { it > 0 }, row.optLong("outLast").takeIf { it > 0 },
        row.getString("text"))
}

@android.annotation.SuppressLint("ViewConstructor") // Created exclusively in Kotlin.
internal class PaceBar(context: Context, private val percent: Int, private val fill: Int,
                       private val tick: Double? = null) : View(context) {
    private val brush = Paint(Paint.ANTI_ALIAS_FLAG)
    private val colors = context.palette
    override fun onDraw(canvas: Canvas) {
        val radius = height / 2f
        brush.color = colors.track
        canvas.drawRoundRect(0f, 0f, width.toFloat(), height.toFloat(), radius, radius, brush)
        if (percent > 0) {
            brush.color = fill
            canvas.drawRoundRect(0f, 0f, width * percent / 100f, height.toFloat(), radius, radius, brush)
        }
        tick?.let {
            val x = width * it.toFloat() / 100f
            brush.strokeWidth = context.dp(4).toFloat()
            brush.color = colors.panel
            canvas.drawLine(x, 0f, x, height.toFloat(), brush)
            brush.strokeWidth = context.dp(2).toFloat()
            brush.color = colors.ink
            canvas.drawLine(x, 0f, x, height.toFloat(), brush)
        }
    }
}

/** Recorded points and the range between recent and full-window usage rates. */
@android.annotation.SuppressLint("ViewConstructor") // Requires a measured quota window.
internal class HistoryPlot(context: Context, private val limit: Quota, private val forecast: Projection?) : View(context) {
    private val colors = context.palette
    private val brush = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Path()
    private val dash = DashPathEffect(floatArrayOf(context.dp(4).toFloat(), context.dp(4).toFloat()), 0f)
    init {
        contentDescription = "From ${limit.history.first().left}% to ${limit.left}% left across ${limit.history.size} readings"
    }
    override fun onDraw(canvas: Canvas) {
        val start = limit.startAt ?: return
        val end = limit.resetAt ?: return
        val edge = context.dp(5).toFloat()
        fun x(at: Long) = edge + (width - edge * 2) * (at - start).toFloat() / (end - start)
        fun y(left: Double) = edge + (height - edge * 2) * (1f - left.toFloat() / 100)
        brush.style = Paint.Style.STROKE
        brush.strokeWidth = context.dp(1).toFloat()
        brush.color = colors.border
        for (i in 0..4) canvas.drawLine(edge, y(i * 25.0), width - edge, y(i * 25.0), brush)
        brush.color = colors.dim
        brush.pathEffect = dash
        canvas.drawLine(edge, edge, width - edge, height - edge, brush)
        brush.pathEffect = null
        val last = limit.history.last()
        val cx = x(last.at)
        val cy = y(last.left.toDouble())
        if (forecast != null) {
            line.rewind()
            line.moveTo(cx, cy)
            line.lineTo(x(forecast.first ?: end), y(forecast.low))
            if (forecast.first != null && forecast.last == null) line.lineTo(x(end), y(0.0))
            line.lineTo(x(forecast.last ?: end), y(forecast.high))
            line.close()
            brush.style = Paint.Style.FILL
            brush.color = if (forecast.first == null) colors.mint else colors.low
            brush.alpha = 55
            canvas.drawPath(line, brush)
            brush.alpha = 210
            brush.style = Paint.Style.STROKE
            canvas.drawPath(line, brush)
        }
        line.rewind()
        for ((i, point) in limit.history.withIndex()) {
            if (i == 0) line.moveTo(x(point.at), y(point.left.toDouble()))
            else line.lineTo(x(point.at), y(point.left.toDouble()))
        }
        brush.strokeWidth = context.dp(2).toFloat()
        brush.color = colors.mint
        canvas.drawPath(line, brush)
        brush.style = Paint.Style.FILL
        canvas.drawCircle(cx, cy, edge * .85f, brush)
    }
}
