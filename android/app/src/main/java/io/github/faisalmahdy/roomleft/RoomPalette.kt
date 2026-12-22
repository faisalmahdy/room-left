package io.github.faisalmahdy.roomleft

import android.content.Context
import android.content.SharedPreferences
import android.content.res.Configuration
import android.graphics.Color

/** Opaque sRGB equivalents of the Windows palette tokens in app/ui/style.css.
 * Accent text gets extra ink where needed for contrast. Meters have their own
 * healthy color so Ember orange and T3 Chat pink never suggest a warning. */
internal class RoomPalette(
    val dark: Boolean, canvas: Int, text: Int, surface: Int, muted: Int,
    accent: Int, fill: Int, secondary: Int
) {
    val night = Color.BLACK or canvas
    val ink = Color.BLACK or text
    val panel = Color.BLACK or surface
    val dim = Color.BLACK or muted
    val mint = Color.BLACK or accent
    val healthy = Color.BLACK or fill
    val action = Color.BLACK or secondary
    val border = 0x20000000 or text
    val track = 0x22000000 or text
    val soft = 0x1C000000 or accent
    val low = Color.BLACK or if (dark) 0xFFCB78 else 0x8A4700
    val coral = Color.BLACK or if (dark) 0xFF9D9E else 0xAC2140

    fun shade(left: Int) = when {
        left <= 10 -> coral
        left <= 30 -> low
        else -> ink
    }
    fun meter(left: Int) = if (left <= 30) shade(left) else healthy
}

internal enum class Palette(val label: String, val light: RoomPalette, val dark: RoomPalette,
                            val font: String? = null) {
    TIDE("Tide",
        RoomPalette(false, 0xFCFCFC, 0x1B1B1E, 0xFFFFFF, 0x4D4D55, 0x006653, 0x008771, 0xA8540F),
        RoomPalette(true, 0x0A0A0A, 0xF5F5F5, 0x141414, 0xC3C3CA, 0x75E2C5, 0x47D2AE, 0xFFCF8A)),
    COCKPIT("Cockpit",
        RoomPalette(false, 0xECE8E0, 0x1B1D20, 0xF8F6F3, 0x4A4B4C, 0x006274, 0x26292D, 0x953490),
        RoomPalette(true, 0x0C0D0E, 0xECE5D3, 0x141415, 0xA5A195, 0x76D8E2, 0xE3DCC8, 0xEB9DEF), "sans-serif-condensed"),
    LEDGER("Ledger",
        RoomPalette(false, 0xF5EFE0, 0x1C2540, 0xFBF9F3, 0x4D5468, 0x244698, 0x1C2540, 0x8A5A00),
        RoomPalette(true, 0x15181F, 0xEBE4D1, 0x1D1F26, 0xA8A59A, 0xACC1FD, 0xD9D2BE, 0xE9C46A), "serif"),
    PHOSPHOR("Phosphor",
        RoomPalette(false, 0xF2EEE1, 0x13241A, 0xFAF9F4, 0x465247, 0x0C6B2E, 0x0C6B2E, 0x8F5600),
        RoomPalette(true, 0x050806, 0xC5F7D0, 0x0A100C, 0x87AB8F, 0x5CF08A, 0x5CF08A, 0xFFC247), "monospace"),
    SUMI("Sumi",
        RoomPalette(false, 0xF4F0E6, 0x1B1A18, 0xFBF9F5, 0x4C4A46, 0x323F59, 0x1B1A18, 0x7A6537),
        RoomPalette(true, 0x121110, 0xE9E4D8, 0x1A1817, 0xA5A299, 0xACBAD9, 0xE3DDCF, 0xD8C9A3), "serif"),
    AURORA("Aurora",
        RoomPalette(false, 0xF2F5FB, 0x131722, 0xFAFBFD, 0x444954, 0x006A72, 0x007B82, 0xA041B5),
        RoomPalette(true, 0x0A0C14, 0xF1F4FF, 0x12141C, 0xA8ABB5, 0x5BE0D1, 0x4BDECF, 0xE196F3)),
    BLUEPRINT("Blueprint",
        RoomPalette(false, 0xEEF3F8, 0x12305A, 0xF9FAFC, 0x465F82, 0x1A5DB0, 0x12305A, 0x9A5B00),
        RoomPalette(true, 0x0D2444, 0xE8F1FF, 0x162C4C, 0xA4B3C7, 0xA0D3FF, 0xDCEBFF, 0xFFD98A), "sans-serif-condensed"),
    T3_CODE("T3 Code",
        RoomPalette(false, 0xFCFCFC, 0x27272A, 0xFEFEFE, 0x58585A, 0x1C4DD0, 0x1B4ED8, 0x4F46E5),
        RoomPalette(true, 0x0A0A0A, 0xF5F5F5, 0x121212, 0xAAAAAA, 0x7BA3F7, 0x346BF1, 0x8B9CFF)),
    T3_CHAT("T3 Chat",
        RoomPalette(false, 0xFDF7FD, 0x501854, 0xFEFCFE, 0x7C507E, 0xBA2770, 0x6B3A7F, 0xAC1668),
        RoomPalette(true, 0x1F1A24, 0xF9F8FB, 0x27222C, 0xB5B3B9, 0xE57D9D, 0xD5C0F0, 0xF1C0E0)),
    GROVE("Grove",
        RoomPalette(false, 0xF3F7F4, 0x241523, 0xFAFCFB, 0x544853, 0x246F4B, 0x1B7D50, 0x8F6410),
        RoomPalette(true, 0x1B2821, 0xFFFAFF, 0x233029, 0xB8B9BA, 0x78D9A2, 0x69D69A, 0xE3B34E)),
    OCEAN("Ocean",
        RoomPalette(false, 0xF5F7F8, 0x241523, 0xFBFCFC, 0x544854, 0x2C669C, 0x2672AF, 0x0A6F75),
        RoomPalette(true, 0x17212B, 0xFFFAFF, 0x202933, 0xB7B7BE, 0x7DBEF0, 0x70B9EE, 0x5BD0D6)),
    EMBER("Ember",
        RoomPalette(false, 0xF9F7F6, 0x241523, 0xFDFCFB, 0x554853, 0x9B4D2C, 0x463A34, 0xB23535),
        RoomPalette(true, 0x291E1A, 0xFFFAFF, 0x312622, 0xBDB6B7, 0xF2A272, 0xE8DCCC, 0xF78A7A)),
    IRIS("Iris",
        RoomPalette(false, 0xF8F7F9, 0x241523, 0xFCFCFD, 0x554854, 0x594088, 0x7153B9, 0xA82C87),
        RoomPalette(true, 0x1D1929, 0xFFFAFF, 0x252131, 0xB8B4BD, 0xB8A4F8, 0x9D7DF2, 0xF099D8)),
    MOTEL("Motel",
        RoomPalette(false, 0xF7D7D3, 0x371D29, 0xFCF0EE, 0x644851, 0x085B63, 0x005E67, 0x982B5A),
        RoomPalette(true, 0x2A161E, 0xFEF0EC, 0x321E25, 0xBDACAC, 0x69E0DF, 0x5ADFDE, 0xFFB7BF)),
    BUTTER("Butter",
        RoomPalette(false, 0xF5EBB7, 0x162619, 0xFBF7E4, 0x49533D, 0x195537, 0x195B3B, 0x873616),
        RoomPalette(true, 0x201C0F, 0xF6F1DE, 0x282417, 0xB4AF9D, 0x91D5AB, 0x84D2A5, 0xF3E79C), "serif");

    fun colors(isDark: Boolean) = if (isDark) dark else light
}

internal fun WidgetMode.isDark(context: Context) = when (this) {
    WidgetMode.DARK -> true
    WidgetMode.LIGHT -> false
    WidgetMode.SYSTEM -> context.resources.configuration.uiMode and
        Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
}

internal data class PaletteChoice(val base: Palette = Palette.TIDE, val light: Palette? = null) {
    fun active(dark: Boolean): Palette = if (dark) base else light ?: base
    fun colors(dark: Boolean) = active(dark).colors(dark)

    fun write(editor: SharedPreferences.Editor) {
        editor.putString("palette", base.name).putString("paletteLight", light?.name)
    }

    companion object {
        fun read(prefs: SharedPreferences) = from(prefs.getString("palette", null), prefs.getString("paletteLight", null))
        fun from(base: String?, light: String?) = PaletteChoice(
            Palette.entries.firstOrNull { it.name == base } ?: Palette.TIDE,
            Palette.entries.firstOrNull { it.name == light }
        )
    }
}

internal val Context.currentPalette: Palette get() = Store.widgetAppearance(this).let {
    it.palette.active(it.mode.isDark(this))
}
internal val Context.palette: RoomPalette get() = Store.widgetAppearance(this).let {
    it.palette.colors(it.mode.isDark(this))
}
