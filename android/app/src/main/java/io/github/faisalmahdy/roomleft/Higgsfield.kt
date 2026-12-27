package io.github.faisalmahdy.roomleft

import android.content.Context
import android.view.Gravity
import android.widget.LinearLayout
import org.json.JSONObject
import java.text.NumberFormat

internal const val HIGGSFIELD = "higgsfield"

// Only accept the balance projection. Keep workspace identities and CLI data off the phone.
internal fun decodeHiggsfield(entry: JSONObject?, now: Long): JSONObject {
    fun error(code: String) = JSONObject().put("error", code)
    if (entry == null) return error("unreadable")
    if (!entry.isNull("error")) {
        val known = setOf("pending", "missing", "signed_out", "choose_workspace", "timeout", "failed")
        return error(entry.optString("error").takeIf { it in known } ?: "unreadable")
    }
    val at = entry.opt("checkedAt")
    if (at !is Long && at !is Int) return error("unreadable")
    val checkedAt = (at as Number).toLong()
    if (checkedAt !in 1..(now + MINUTE)) return error("unreadable")
    val report = entry.optJSONObject("report") ?: return error("unreadable")
    val credits = (report.opt("credits") as? Number)?.toDouble()
        ?.takeIf { it.isFinite() && it in 0.0..Float.MAX_VALUE.toDouble() } ?: return error("unreadable")
    val plan = (report.opt("plan") as? String)?.trim()?.takeIf { it.matches(Regex("[A-Za-z0-9 _+-]{1,48}")) }
    // Match the CLI's single-precision decimal without its expanded JSON rounding noise.
    return JSONObject().put("checkedAt", checkedAt).put("plan", plan)
        .put("credits", credits.toFloat().toString().toDouble())
}

internal data class Higgsfield(val credits: Double?, val plan: String?, val checkedAt: Long, val issue: String?) {
    fun fresh(now: Long) = credits != null && issue == null && now - checkedAt in -MINUTE..FRESH
}

internal fun creditAmount(value: Double): String {
    val format = NumberFormat.getNumberInstance().apply { maximumFractionDigits = 4 }
    return if (value > 0 && value < .0001) "<${format.format(.0001)}" else format.format(value)
}

internal fun Context.subscriptionCard(balance: Higgsfield, now: Long): LinearLayout {
    val card = column().apply { background = shape(panel, 19, border); pad(15, 11) }
    val header = card.put(row()).apply { minimumHeight = dp(48) }
    header.put(logo(HIGGSFIELD), dp(30), dp(30))
    val name = header.put(column(), 0, WRAP, 1f, start = 10)
    val fresh = balance.fresh(now)
    name.put(text("Higgsfield", 17, ink, true))
    val stamp = balance.checkedAt.takeIf { it > 0 }?.let {
        if (fresh) "Checked ${shortTime(it)}" else "Saved ${shortTime(it)}"
    }
    val detail = listOfNotNull(balance.plan, stamp).joinToString("  ·  ")
    if (detail.isNotEmpty()) name.put(text(detail, 12, dim), top = 3)
    balance.credits?.let { value ->
        val figures = header.put(column(), WRAP, start = 8).apply { gravity = Gravity.END }
        figures.put(text(creditAmount(value), 21, if (!fresh) dim else if (value == 0.0) coral else mint, true)
            .apply { maxWidth = dp(resources.configuration.screenWidthDp * 2 / 5) }, WRAP)
        figures.put(text("credits left", 12, dim), WRAP, top = 2)
    }
    val hint = when (balance.issue) {
        "signed_out" -> "Sign in to Higgsfield on your server."
        "choose_workspace" -> "Choose a Higgsfield workspace on your server."
        "missing" -> "Install the Higgsfield CLI on your server."
        "pending" -> "Waiting for the server to check your credits…"
        null -> null
        else -> "Couldn’t update your credit balance."
    }
    if (hint != null) card.put(text(hint, 13, dim), top = 8)
    return card
}
