package io.github.faisalmahdy.roomleft

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.os.PersistableBundle
import android.text.InputFilter
import android.text.InputType
import android.view.View
import android.view.inputmethod.EditorInfo
import android.widget.CheckBox
import android.widget.EditText
import android.widget.ScrollView
import android.widget.Toast

/** Only the app card shows the note. Widgets and notifications have no note text. */
internal fun Places.controls(activity: Activity, reading: Reading, now: Long,
                             observe: (AlertDialog) -> Unit, render: () -> Unit): View? = with(activity) {
    val note = Places.get(activity, reading, now)
    val canHold = Places.blocked(reading, now)
    fun edit() = editPlace(reading, note, observe, render)
    if (note == null) return@with if (canHold) button("Hold my place") { edit() } else null
    val returned = note.returnedAt != 0L
    column().apply {
        put(text(if (returned) "You were here" else "Place held", 13, mint, true))
        put(text(note.text, 15, ink), top = 4)
        val actions = put(row(), top = 8)
        if (returned) {
            actions.put(button("Copy") {
                val clip = ClipData.newPlainText("Room Left", note.text)
                clip.description.extras = PersistableBundle().apply {
                    putBoolean("android.content.extra.IS_SENSITIVE", true)
                }
                getSystemService(ClipboardManager::class.java)?.setPrimaryClip(clip)
            }, 0, weight = 1f)
        } else if (canHold) {
            actions.put(button("Edit") { edit() }, 0, weight = 1f)
        }
        actions.put(button(if (returned) "Done" else "Forget") {
            Places.forget(activity, reading.id)
            render()
        }, 0, weight = 1f, start = if (actions.childCount > 0) 8 else 0)
    }
}

private fun Activity.editPlace(reading: Reading, note: Places.Note?,
                               observe: (AlertDialog) -> Unit, render: () -> Unit) {
    val host = Store.host(this)
    val form = column().apply { pad(22, 12) }
    form.put(text(reading.name, 14, dim, true))
    val field = form.put(EditText(this).apply {
        hint = "Where should you pick up?"
        setHintTextColor(dim)
        setTextColor(ink)
        setSingleLine()
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        imeOptions = EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING or EditorInfo.IME_ACTION_DONE
        importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO
        // Bound a paste while preserving up to 140 supplementary characters.
        filters = arrayOf(InputFilter.LengthFilter(Places.MAX * 2))
        setText(note?.text.orEmpty())
        setSelection(length())
    }, top = 8)
    form.put(text("One line, up to 140 characters. Only on this phone.", 13, dim), top = 4)
    val alert = form.put(CheckBox(this).apply {
        setText(R.string.notify_on_return)
        setTextColor(ink)
        isChecked = note?.alert == true
    }, top = 8)
    val hint = if (Store.automatic(this)) "A fresh sync must confirm availability."
        else "Automatic sync is off. Check again with Refresh."
    form.put(text(hint, 13, dim))
    val style = if (palette.dark) android.R.style.Theme_Material_Dialog_Alert
        else android.R.style.Theme_Material_Light_Dialog_Alert
    val dialog = AlertDialog.Builder(this, style)
        .setTitle("Hold my place")
        .setView(ScrollView(this).apply { addView(form) })
        .setNegativeButton("Cancel", null)
        .setPositiveButton("Save", null).show()
    observe(dialog)
    dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
        val input = field.text.toString()
        if (Places.clean(input).isEmpty()) {
            field.error = "Write one line to remember."
            return@setOnClickListener
        }
        if (input.codePointCount(0, input.length) > Places.MAX) {
            field.error = "Keep it to 140 characters."
            return@setOnClickListener
        }
        // An in-flight sync can remove or replace this account while the dialog is open.
        val current = Store.load(this).find { it.id == reading.id && it.nickname == reading.nickname }
        val now = System.currentTimeMillis()
        val saved = host.isNotEmpty() && host == Store.host(this) && current != null &&
            Places.hold(this, current, input, alert.isChecked, now)
        dialog.dismiss()
        if (!saved) Toast.makeText(this, "Reading changed. Check the account again.", Toast.LENGTH_SHORT).show()
        else if (alert.isChecked && Places.needsPermission(this))
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 710)
        render()
    }
}
