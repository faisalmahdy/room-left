package io.github.faisalmahdy.roomleft

import android.app.Activity
import android.app.Dialog
import android.content.Context
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.text.Editable
import android.text.InputType
import android.text.SpannableString
import android.text.Spanned
import android.text.TextWatcher
import android.text.style.ImageSpan
import android.view.Gravity
import android.view.View
import android.view.Window
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast

/** The display name is never used to find a device or send a reading. */
internal data class DeviceIdentity(val id: String?, val name: String, val os: String) {
    fun title(style: DeviceStyle) = style.alias.ifEmpty { name }
    fun symbol(style: DeviceStyle) = style.icon.ifEmpty { DeviceSymbols.automatic(os) }
}

internal fun Context.widgetLabel(device: DeviceIdentity, suffix: String): CharSequence {
    val style = DeviceStyles.get(this, device.id)
    if (style == DeviceStyle()) return device.name + suffix
    val original = if (style.alias.isNotEmpty() && style.alias != device.name) " · " + device.name else ""
    val icon = DeviceSymbols.bitmap(device.symbol(style), DeviceSymbols.tint(style.color, palette), dp(19))
    return SpannableString("  " + device.title(style) + original + suffix).apply {
        setSpan(ImageSpan(this@widgetLabel, icon, ImageSpan.ALIGN_BASELINE), 0, 1, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    }
}

internal fun Context.deviceBadge(device: DeviceIdentity, style: DeviceStyle, edit: (() -> Unit)? = null) =
    FrameLayout(this).apply {
        val tint = DeviceSymbols.tint(style.color, palette)
        addView(ImageView(context).apply {
            setImageBitmap(DeviceSymbols.bitmap(device.symbol(style), tint, dp(26)))
        }, FrameLayout.LayoutParams(dp(26), dp(26), Gravity.CENTER))
        background = shape((tint and 0xffffff) or 0x1c000000, 15)
        if (edit != null) {
            addView(ImageView(context).apply {
                setImageResource(R.drawable.device_edit)
                setColorFilter(tint)
                background = shape(panel, 8)
                pad(2)
            }, FrameLayout.LayoutParams(dp(16), dp(16), Gravity.BOTTOM or Gravity.END))
            contentDescription = "Customize " + device.title(style)
            tooltipText = "Edit name and icon"
            tap(edit)
        }
    }

/** Changes stay in the dialog until Save, including Reset. */
internal fun Activity.editDevice(
    device: DeviceIdentity, host: String?, original: String? = null, changed: () -> Unit
): Dialog {
    val theme = if (palette.dark) android.R.style.Theme_Material_Dialog_NoActionBar
        else android.R.style.Theme_Material_Light_Dialog_NoActionBar
    val dialog = Dialog(this, theme)
    dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
    val sheet = column().apply {
        background = shape(panel, 24)
        pad(18, 14)
        isFocusableInTouchMode = true
    }
    val content = column()
    sheet.put(ScrollView(this).apply {
        addView(content)
        isVerticalScrollBarEnabled = false
    }, FULL, WRAP, 1f)
    val heading = content.put(row())
    heading.put(text("Customize device", 19, ink, true), 0, weight = 1f)
    val reset = heading.put(text("Reset", 14, mint, true).apply {
        minimumHeight = dp(46)
        pad(8, 4)
    }, WRAP)
    val initial = DeviceStyles.get(this, device.id)
    var icon = initial.icon
    var color = initial.color
    val preview = content.put(row(), top = 6).apply {
        background = shape(night, 18, border)
        pad(12)
    }
    val badge = preview.put(column(), dp(48), dp(48))
    val label = preview.put(column(), 0, weight = 1f, start = 12)
    val title = label.put(text("", 17, ink, true))
    val source = when {
        device.id != null -> "Tailscale · " + device.name
        original != null -> "This phone · " + original
        else -> "Android · This phone"
    }
    label.put(text(source, 12, dim), top = 3)
    val nameRow = content.put(row(), top = 17)
    nameRow.put(text("Display name", 14, ink, true), 0, weight = 1f)
    val count = nameRow.put(text("", 12, dim), WRAP)
    val name = content.put(EditText(this).apply {
        hint = device.name
        setSingleLine()
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_WORDS
        imeOptions = EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        contentDescription = "Display name"
        setTextColor(ink)
        setHintTextColor(dim)
        textSize = 16f
        background = shape(night, 13, border)
        minimumHeight = dp(48)
        pad(12, 9)
        setText(initial.alias)
        setSelection(length())
    }, top = 6)
    val error = content.put(text("", 13, coral), top = 5)
    val iconTitle = content.put(text("", 14, ink, true), top = 16)
    val icons = content.put(column(), top = 4)
    val colorTitle = content.put(text("", 14, ink, true), top = 14)
    val colors = content.put(row(), top = 2)
    content.put(text("Only on this phone. Tailscale names stay the same.", 12, dim), top = 6)
    val buttons = sheet.put(row(), top = 14)
    buttons.put(button("Cancel") { dialog.cancel() }, 0, weight = 1f)
    fun draft() = DeviceStyle(name.text.toString(), icon, color)
    val save = buttons.put(button("Save changes", true) {
        if (DeviceStyles.save(this, device.id, host, draft())) {
            dialog.dismiss()
            changed()
        } else {
            Toast.makeText(this, "Check the device name and connection, then try again.", Toast.LENGTH_LONG).show()
        }
    }, 0, weight = 1.5f, start = 10)

    fun updateName() {
        val raw = name.text.toString()
        val alias = raw.trim()
        val valid = DeviceStyles.validName(raw)
        val size = alias.codePointCount(0, alias.length)
        title.text = alias.takeIf { valid && it.isNotEmpty() } ?: device.name
        count.text = getString(R.string.device_name_count, size)
        count.setTextColor(if (valid) dim else coral)
        error.visibility = if (valid) View.GONE else View.VISIBLE
        if (!valid) error.text = if (size > 32) "Use up to 32 characters." else "Use a visible name without control characters."
        save.isEnabled = valid
        save.alpha = if (valid) 1f else .45f
    }

    val iconButtons = mutableMapOf<String, View>()
    val colorButtons = mutableMapOf<String, TextView>()
    fun updateStyle() {
        badge.removeAllViews()
        badge.put(deviceBadge(device, draft()), FULL, FULL)
        val tint = DeviceSymbols.tint(color, palette)
        iconTitle.text = getString(R.string.device_icon, DeviceSymbols.icons[icon] ?: "Auto")
        colorTitle.text = getString(R.string.device_color, DeviceSymbols.colors[color] ?: "Theme")
        for ((key, item) in iconButtons) {
            item.isSelected = key == icon
            item.background = if (item.isSelected)
                shape(0x1c000000 or (tint and 0xffffff), 13, tint).apply { setStroke(dp(2), tint) }
                else shape(night, 13, border)
            if (item is ImageView) item.setColorFilter(if (item.isSelected) tint else ink)
        }
        for ((key, mark) in colorButtons) {
            val holder = mark.parent as View
            holder.isSelected = key == color
            mark.text = if (holder.isSelected) "✓" else ""
        }
    }
    val choices = mapOf("" to "Auto") + DeviceSymbols.icons
    for (group in choices.entries.chunked(5)) {
        val line = icons.put(row(), top = 6)
        for ((key, caption) in group) {
            val item = if (key.isEmpty()) text("Auto", 12, mint, true).apply { gravity = Gravity.CENTER }
            else ImageView(this).apply {
                setImageBitmap(DeviceSymbols.bitmap(key, ink, dp(23)))
                scaleType = ImageView.ScaleType.CENTER
            }
            item.contentDescription = caption
            item.tooltipText = caption
            item.tap { icon = key; updateStyle() }
            iconButtons[key] = line.put(item, 0, dp(48), 1f, start = if (line.childCount == 0) 0 else 6)
        }
    }
    for ((key, caption) in mapOf("" to "Theme") + DeviceSymbols.colors) {
        val holder = colors.put(FrameLayout(this), 0, dp(48), 1f)
        holder.contentDescription = caption
        holder.tooltipText = caption
        holder.tap { color = key; updateStyle() }
        val swatch = DeviceSymbols.tint(key, palette)
        val mark = text("", 16, if (palette.dark) Color.BLACK else Color.WHITE, true).apply {
            gravity = Gravity.CENTER
            background = shape(swatch, 15)
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        holder.addView(mark, FrameLayout.LayoutParams(dp(29), dp(29), Gravity.CENTER))
        colorButtons[key] = mark
    }
    name.addTextChangedListener(object : TextWatcher {
        override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
        override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
        override fun afterTextChanged(s: Editable?) = updateName()
    })
    reset.tap {
        icon = ""
        color = ""
        name.setText("")
        updateStyle()
    }
    updateName()
    updateStyle()
    dialog.setContentView(sheet)
    sheet.requestFocus()
    dialog.window?.apply {
        setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN)
    }
    dialog.show()
    val width = minOf(resources.configuration.screenWidthDp - 24, 414)
    dialog.window?.setLayout(dp(width), WRAP)
    return dialog
}
