package io.github.faisalmahdy.roomleft

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.Switch

/** Shared by the dashboard and the launcher's widget settings shortcut. */
class WidgetStyleActivity : Activity() {
    private lateinit var choice: WidgetAppearance

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val key = AppWidgetManager.EXTRA_APPWIDGET_ID
        val widgetId = intent.getIntExtra(key, AppWidgetManager.INVALID_APPWIDGET_ID)
        val result = Intent().putExtra(key, widgetId)
        setResult(RESULT_CANCELED, result)
        if (intent.action == AppWidgetManager.ACTION_APPWIDGET_CONFIGURE) {
            val provider = ComponentName(this, RoomWidget::class.java)
            if (widgetId !in AppWidgetManager.getInstance(this).getAppWidgetIds(provider)) {
                finish()
                return
            }
        }

        choice = Store.widgetAppearance(this)
        if (state != null) {
            val mode = WidgetMode.entries.firstOrNull { it.name == state.getString("mode") }
            choice = WidgetAppearance(mode ?: choice.mode, state.getBoolean("glass", choice.glass))
        }
        val renderPreview = RoomWidget.stylePreview(this)
        val form = column().apply { pad(18) }
        form.put(text(getString(R.string.widget_style), 21, ink, true))
        form.put(text(getString(R.string.widget_style_hint), 14, dim), top = 6)

        val scene = form.put(FrameLayout(this).apply {
            background = shape(panel, 20)
            clipToOutline = true
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
            addView(Coast(context), FULL, FULL)
        }, h = dp(152), top = 18)
        val preview = FrameLayout(this).apply { pad(12, 16) }
        scene.addView(preview, FULL, FULL)
        val modes = form.put(RadioGroup(this).apply {
            orientation = RadioGroup.HORIZONTAL
            background = shape(0xFF0A0A0A.toInt(), 16)
            pad(4)
        }, top = 16)
        val buttons = WidgetMode.entries.associateWith { mode ->
            RadioButton(this).apply {
                id = View.generateViewId()
                buttonDrawable = null
                setText(mode.label)
                textSize = 15f
                minimumHeight = dp(48)
                gravity = Gravity.CENTER
                modes.addView(this, RadioGroup.LayoutParams(0, WRAP, 1f))
            }
        }
        modes.check(buttons.getValue(choice.mode).id)
        val glass = form.put(Switch(this).apply {
            setText(R.string.widget_glass)
            setTextColor(ink)
            textSize = 16f
            minimumHeight = dp(52)
            isChecked = choice.glass
        }, top = 6)

        fun update() {
            val selected = buttons.entries.first { it.value.isChecked }.key
            choice = WidgetAppearance(selected, glass.isChecked)
            for ((mode, button) in buttons) {
                button.background = if (mode == selected) shape(0xFF303034.toInt(), 12, 0xFF47474E.toInt()) else null
                button.setTextColor(if (mode == selected) ink else dim)
            }
            preview.removeAllViews()
            preview.addView(renderPreview(choice).apply(this, preview), FULL, FULL)
        }
        modes.setOnCheckedChangeListener { _, _ -> update() }
        glass.setOnCheckedChangeListener { _, _ -> update() }
        update()

        form.put(button(getString(R.string.widget_apply), true) {
            Store.setWidgetAppearance(this, choice)
            setResult(RESULT_OK, result)
            finish()
        }, top = 8)
        form.put(text(getString(android.R.string.cancel), 15, dim, true).apply {
            gravity = Gravity.CENTER
            minimumHeight = dp(48)
            tap { finish() }
        }, top = 4)
        setContentView(ScrollView(this).apply {
            background = shape(0xFF161618.toInt(), 26, 0xFF303034.toInt())
            clipToOutline = true
            addView(form, FULL, WRAP)
        })
        window.setLayout(dp(minOf(resources.configuration.screenWidthDp - 32, 400)), WRAP)
    }

    override fun onSaveInstanceState(state: Bundle) {
        state.putString("mode", choice.mode.name)
        state.putBoolean("glass", choice.glass)
        super.onSaveInstanceState(state)
    }
}
