package io.github.faisalmahdy.roomleft

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.CheckBox
import android.widget.FrameLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView

/** Shared by the dashboard and the launcher's widget settings shortcut. */
class WidgetStyleActivity : Activity() {
    private lateinit var choice: WidgetAppearance

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val key = AppWidgetManager.EXTRA_APPWIDGET_ID
        val widgetId = intent.getIntExtra(key, AppWidgetManager.INVALID_APPWIDGET_ID)
        val result = Intent().putExtra(key, widgetId)
        setResult(RESULT_CANCELED, result)
        val manager = AppWidgetManager.getInstance(this)
        fun placed(widget: Class<*>) = widgetId in manager.getAppWidgetIds(ComponentName(this, widget))
        // Opened from the small AI widget, the sample is that widget. Otherwise it is
        // the Overview widget, the one with a choice of designs.
        val small = placed(RoomWidget::class.java)
        if (intent.action == AppWidgetManager.ACTION_APPWIDGET_CONFIGURE && !small && !placed(OverviewWidget::class.java)) {
            finish()
            return
        }

        choice = Store.widgetAppearance(this)
        if (state != null) {
            val mode = WidgetMode.entries.firstOrNull { it.name == state.getString("mode") }
            val design = WidgetDesign.entries.firstOrNull { it.name == state.getString("design") }
            choice = WidgetAppearance(mode ?: choice.mode, state.getBoolean("glass", choice.glass),
                PaletteChoice.from(state.getString("palette"), state.getString("paletteLight")), design ?: choice.design)
        }
        val width = (resources.configuration.screenWidthDp - 32).coerceIn(1, 400)
        val tall = if (small) 140 else 232
        val renderSmall = RoomWidget.stylePreview(this)
        val renderOverview = OverviewWidgetLayout.preview(this)
        fun renderPreview(style: WidgetAppearance) = if (small) renderSmall(style)
            else RoomWidget.forSize(renderOverview(style), width - 58, tall - 24)
        val root = column().apply {
            clipToOutline = true
            pad(16, 10)
        }
        val form = column().apply { pad(1, 6) }
        root.put(ScrollView(this).apply { addView(form, FULL, WRAP) }, weight = 1f)
        val heading = form.put(text(getString(R.string.appearance_title), 21, ink, true))
        val systemHint = form.put(text(getString(R.string.widget_style_hint), 14, dim), top = 6)

        val scene = form.put(FrameLayout(this).apply {
            background = shape(panel, 20)
            clipToOutline = true
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
            addView(Coast(context), FULL, FULL)
        }, h = dp(tall), top = 12)
        val preview = FrameLayout(this).apply { pad(12, 12) }
        scene.addView(preview, FULL, FULL)
        // The sample is only for looking at. Its rows must not open the app from here.
        scene.addView(View(this).apply { isClickable = true }, FULL, FULL)
        val columns = ((width - 34) / (88 * resources.configuration.fontScale)).toInt().coerceIn(1, 3)
        val designTitle = form.put(text(getString(R.string.widget_design), 15, ink, true), top = 12)
        val designHint = form.put(text(getString(R.string.widget_design_hint), 13, dim), top = 4)
        val designs = WidgetDesign.entries.chunked(columns).flatMap { group ->
            val line = form.put(row(), top = 7)
            group.mapIndexed { i, item ->
                item to line.put(text(getString(item.label), 14, dim, true).apply {
                    gravity = Gravity.CENTER
                    minimumHeight = dp(44)
                    isFocusable = true
                }, 0, WRAP, 1f, start = if (i == 0) 0 else 7)
            }
        }
        val modes = form.put(RadioGroup(this).apply {
            orientation = RadioGroup.HORIZONTAL
            pad(4)
        }, top = 12)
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
            textSize = 15f
            minimumHeight = dp(48)
            isChecked = choice.glass
        }, top = 6)

        val split = form.put(CheckBox(this).apply {
            setText(R.string.palette_split)
            textSize = 15f
            minimumHeight = dp(48)
            isChecked = choice.palette.light != null
            setPaddingRelative(dp(6), 0, 0, 0)
        })
        val caption = form.put(text("", 15, ink, true), top = 6)
        val hint = form.put(text(getString(R.string.palette_split_hint), 13, dim), top = 4)
        val swatches = Palette.entries.chunked(columns).flatMap { group ->
            val line = form.put(row(), top = 7)
            group.mapIndexed { i, item ->
                line.put(Swatch(item), 0, WRAP, 1f, start = if (i == 0) 0 else 7)
            }
        }

        val actions = root.put(row(), top = 8)
        val cancel = actions.put(text(getString(android.R.string.cancel), 15, dim, true).apply {
            gravity = Gravity.CENTER
            minimumHeight = dp(48)
            pad(10, 4)
            tap { finish() }
        }, WRAP)
        val apply = actions.put(button(getString(R.string.widget_apply), true) {
            Store.setWidgetAppearance(this, choice)
            setResult(RESULT_OK, result)
            finish()
        }, 0, WRAP, 1f, start = 8)

        fun update() {
            val selected = buttons.entries.first { it.value.isChecked }.key
            choice = choice.copy(mode = selected, glass = glass.isChecked)
            val dark = selected.isDark(this)
            val current = choice.palette.active(dark)
            val colors = current.colors(dark)
            root.background = shape(colors.night, 26, colors.border)
            modes.background = shape(colors.track, 16)
            for (label in listOf(heading, caption, glass, split, designTitle)) label.setTextColor(colors.ink)
            for (label in listOf(hint, systemHint, cancel, designHint)) label.setTextColor(colors.dim)
            for ((design, button) in designs) {
                button.isSelected = design == choice.design
                button.setTextColor(if (button.isSelected) colors.mint else colors.dim)
                button.background = shape(if (button.isSelected) colors.panel else colors.track, 12).apply {
                    if (button.isSelected) setStroke(dp(2), colors.mint)
                }
            }
            split.buttonTintList = ColorStateList.valueOf(colors.mint)
            glass.thumbTintList = ColorStateList.valueOf(if (glass.isChecked) colors.mint else colors.dim)
            glass.trackTintList = ColorStateList.valueOf(colors.track)
            apply.setTextColor(colors.night)
            apply.backgroundTintList = ColorStateList.valueOf(colors.mint)
            val title = when {
                !split.isChecked -> R.string.palette_shared
                dark -> R.string.palette_dark
                else -> R.string.palette_light
            }
            caption.text = getString(title, current.label)
            hint.visibility = if (split.isChecked) View.VISIBLE else View.GONE
            for (swatch in swatches) swatch.show(dark, current)
            for ((mode, button) in buttons) {
                button.background = if (mode == selected) shape(colors.panel, 12, colors.border) else null
                button.setTextColor(if (mode == selected) colors.mint else colors.dim)
            }
            preview.removeAllViews()
            preview.addView(renderPreview(choice).apply(this, preview), FULL, FULL)
        }
        for ((design, button) in designs) button.setOnClickListener {
            choice = choice.copy(design = design)
            update()
        }
        split.setOnCheckedChangeListener { _, separate ->
            val current = choice.palette.active(choice.mode.isDark(this))
            choice = choice.copy(palette = PaletteChoice(current, if (separate) current else null))
            update()
        }
        for (swatch in swatches) swatch.setOnClickListener {
            val editLight = split.isChecked && !choice.mode.isDark(this)
            val next = if (editLight) choice.palette.copy(light = swatch.item)
                else choice.palette.copy(base = swatch.item)
            choice = choice.copy(palette = next)
            update()
        }
        modes.setOnCheckedChangeListener { _, _ -> update() }
        glass.setOnCheckedChangeListener { _, _ -> update() }
        update()

        setContentView(root)
        window.setLayout(dp(width), WRAP)
    }

    /** Each swatch uses its actual canvas, type and accent pair. A checkmark
     * and accessibility selection state distinguish the active swatch. */
    private inner class Swatch(val item: Palette) : TextView(this@WidgetStyleActivity) {
        private val brush = Paint(Paint.ANTI_ALIAS_FLAG)
        private var sample = item.light

        init {
            text = item.label
            textSize = 13f
            typeface = Typeface.create(item.font ?: "sans-serif-medium", Typeface.NORMAL)
            gravity = Gravity.CENTER
            setPadding(dp(2), dp(19), dp(2), dp(4))
            minimumHeight = dp(52)
            isFocusable = true
        }

        fun show(dark: Boolean, current: Palette) {
            sample = item.colors(dark)
            isSelected = item == current
            setTextColor(sample.ink)
            background = shape(sample.night, 12).apply {
                setStroke(dp(if (isSelected) 2 else 1), if (isSelected) sample.mint else sample.border)
            }
            invalidate()
        }

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            val cx = width / 2f
            val cy = dp(13).toFloat()
            val radius = dp(5).toFloat()
            val gap = dp(14).toFloat()
            brush.color = sample.mint
            canvas.drawCircle(cx - gap, cy, radius, brush)
            brush.color = sample.action
            canvas.drawCircle(cx, cy, radius, brush)
            brush.color = sample.ink
            canvas.drawCircle(cx + gap, cy, radius, brush)
            if (isSelected) {
                val x = width - dp(14).toFloat()
                brush.color = sample.mint
                brush.strokeWidth = dp(2).toFloat()
                canvas.drawLine(x - dp(4), cy, x - dp(1), cy + dp(3), brush)
                canvas.drawLine(x - dp(1), cy + dp(3), x + dp(5), cy - dp(4), brush)
            }
        }
    }

    override fun onSaveInstanceState(state: Bundle) {
        state.putString("mode", choice.mode.name)
        state.putBoolean("glass", choice.glass)
        state.putString("palette", choice.palette.base.name)
        state.putString("paletteLight", choice.palette.light?.name)
        state.putString("design", choice.design.name)
        super.onSaveInstanceState(state)
    }
}
