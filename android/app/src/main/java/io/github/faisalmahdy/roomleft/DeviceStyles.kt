package io.github.faisalmahdy.roomleft

import android.content.Context
import org.json.JSONObject

internal data class DeviceStyle(val alias: String = "", val icon: String = "", val color: String = "")

/** These are local overrides only. A null ID means this phone, even without a server. */
internal object DeviceStyles {
    private val nodeId = Regex("[A-Za-z0-9_-]{1,64}")
    private val forbidden = Regex("[\\p{Cc}\\p{Cs}\u061c\u200b\u200e\u200f\u2028-\u202e\u2060-\u206f\ufeff]")
    private val visible = Regex("[\\p{L}\\p{N}\\p{P}\\p{S}]")

    fun validName(value: String): Boolean {
        val name = value.trim()
        // Check before trimming so trailing controls cannot bypass desktop validation.
        return name.codePointCount(0, name.length) <= 32 && !forbidden.containsMatchIn(value) &&
            (name.isEmpty() || visible.containsMatchIn(name))
    }

    private fun DeviceStyle.valid() = validName(alias) &&
        (icon.isEmpty() || icon in DeviceSymbols.icons) &&
        (color.isEmpty() || color in DeviceSymbols.colors)

    // Store.connect clears peer overrides with the connection. Phone preferences
    // survive a server change, disconnect, or removal of the last widget.
    private fun prefs(context: Context, id: String?) = if (id == null)
        context.getSharedPreferences("phoneAppearance", Context.MODE_PRIVATE) else Store.prefs(context)

    private fun key(id: String?) = if (id == null) "phone" else "deviceStyle.$id"

    fun get(context: Context, id: String?): DeviceStyle {
        if (id != null && (!nodeId.matches(id) || Store.capacityHost(context) == null)) return DeviceStyle()
        return runCatching {
            val raw = prefs(context, id).getString(key(id), null) ?: return DeviceStyle()
            val row = JSONObject(raw)
            DeviceStyle(row.get("alias") as String, row.get("icon") as String, row.get("color") as String)
                .takeIf { it.valid() }
        }.getOrNull() ?: DeviceStyle()
    }

    fun save(context: Context, id: String?, host: String?, style: DeviceStyle): Boolean {
        if (!style.valid()) return false
        val alias = style.alias.trim()
        val value = if (alias.isEmpty() && style.icon.isEmpty() && style.color.isEmpty()) null else
            JSONObject().put("alias", alias).put("icon", style.icon).put("color", style.color).toString()
        if (id != null && (!nodeId.matches(id) || host == null || host != Store.capacityHost(context))) return false
        prefs(context, id).edit().putString(key(id), value).apply()
        return true
    }
}
