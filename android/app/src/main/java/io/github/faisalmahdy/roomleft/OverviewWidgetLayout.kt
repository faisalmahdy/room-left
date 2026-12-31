package io.github.faisalmahdy.roomleft

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.text.SpannableString
import android.text.Spanned
import android.text.format.DateFormat
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import java.text.NumberFormat
import java.time.format.TextStyle
import java.util.Locale
import kotlin.math.roundToInt

/** All launcher sizes share one snapshot. Only the explicit Refresh action requests a check.
 * The widget says what the app's home screen says: the same sentence, the same readings.
 * A [WidgetDesign] only decides how they are laid out. */
internal class OverviewWidgetLayout(
    private val context: Context, private val data: Overview, private val glance: Glance,
    private val now: Long = System.currentTimeMillis(),
    style: WidgetAppearance = Store.widgetAppearance(context)
) {
    private val design = style.design
    private val palette = WidgetPalette(context, style)
    private val open = launch(Intent(context, MainActivity::class.java))
    private val devices = launch(Intent(context, DevicesActivity::class.java))
    private val refresh = WidgetRefresh.pending(context, WidgetRefresh.OVERVIEW)
    private val checking = WidgetRefresh.quotasBusy || PhoneWidget.devicesBusy
    private val issue = Store.error(context)
    private val accounts = mutableMapOf<String, PendingIntent>()
    private val bars = mutableMapOf<OverviewAI, (RemoteViews) -> Unit>()
    private val icons = mutableMapOf<String, Bitmap>()
    private val numbers = NumberFormat.getNumberInstance().apply {
        isGroupingUsed = false
        maximumFractionDigits = 1
    }
    private val dash = context.getString(R.string.widget_dash)
    private val busyToday = glance.today.isNotEmpty()
    private val busyWeek = glance.week.any { it.marks.isNotEmpty() }
    private val ai = data.ai
    private val empty = data.ai.isEmpty() && data.devices.isEmpty()
    // One color for the whole sentence, so it survives a switch between day and night.
    private val tone = when {
        glance.verdict.key.isEmpty() -> R.color.widget_text
        glance.verdict.tone == Tone.BAD -> R.color.widget_critical
        glance.verdict.tone == Tone.WARN -> R.color.widget_low
        else -> R.color.widget_mint
    }
    // The machine a small size has one line for: the tightest one, or else the first.
    private val tight = data.devices.firstOrNull { it.id == data.lowDevice?.id && (it.lowRam || it.lowDisk) }
        ?: data.devices.firstOrNull { it.lowRam || it.lowDisk }

    /** What a height has room for on the board. */
    private data class Fit(val rows: Int, val today: Boolean = false, val week: Boolean = false)

    /** One size of a design: the height it needs, how much of that may stretch and how to
     * draw it. [draw] takes the spare room, in rows, that it should leave empty. */
    private class Step(val need: Int, val flex: Int, val draw: (air: Int) -> RemoteViews)

    private fun launch(intent: Intent) = PendingIntent.getActivity(context, 0,
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or
            Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE)

    private fun account(id: String?) = if (id == null) open else accounts.getOrPut(id) {
        launch(Intent(context, MainActivity::class.java)
            .setAction("${RoomWidget.ACCOUNT}.$id").putExtra(RoomWidget.ACCOUNT, id))
    }

    private fun views(layout: Int) = RemoteViews(context.packageName, layout)

    private fun RemoteViews.show(id: Int, visible: Boolean) =
        setViewVisibility(id, if (visible) View.VISIBLE else View.GONE)

    private fun RemoteViews.add(view: RemoteViews) = addView(R.id.overview_rows, view)

    fun layouts(): Map<SizeF, RemoteViews> = when (design) {
        WidgetDesign.BOARD -> board()
        WidgetDesign.DIALS -> ladder(dials())
        WidgetDesign.FUEL -> ladder(fuel())
        WidgetDesign.TILES -> ladder(tiles())
        WidgetDesign.HEADLINE -> ladder(headline())
    }

    // ------------------------------------------------------------------ sizes

    private fun board(): Map<SizeF, RemoteViews> = buildMap {
        // Weighted data rows share all remaining height, including between
        // launcher size breakpoints. Rows come first, then today, then the week.
        val fixed = CARD + (if (data.ai.isNotEmpty()) SECTION else 0) + (if (data.devices.isNotEmpty()) SECTION else 0) +
            (if (data.ai.isNotEmpty() && data.devices.isNotEmpty()) GAP else 0)
        fun need(fit: Fit) = fixed + ROW * fit.rows + (if (fit.today) TODAY else 0) + (if (fit.week) WEEK else 0)
        val total = data.ai.size + data.devices.size
        val initial = ((SMALLEST - fixed) / ROW).coerceAtLeast(2).coerceAtMost(total)
        val last = maxOf(initial, minOf(12, total))
        val steps = buildList {
            add(Fit(initial))
            // A system-themed RemoteViews sends both day and night bars over
            // Binder. Use fewer intermediate sizes for short lists.
            for (count in initial + 1..last) {
                if (count != last && (count > 9 || (data.ai.size < 5 && count % 2 != 0))) continue
                add(Fit(count))
            }
            if (busyToday) add(Fit(last, today = true))
            if (busyWeek) add(Fit(last, busyToday, week = true))
        }
        // Few rows leave room for more, even at the smallest size.
        val start = steps.indexOfLast { need(it) <= SMALLEST }.coerceAtLeast(0)
        put(SizeF(WIDTH, SMALLEST.toFloat()), rows(steps[start]))
        for (step in steps.drop(start + 1)) put(SizeF(WIDTH, need(step).toFloat()), rows(step))
    }

    /** [fill] draws the accounts and [tail] what follows them. Room to spare goes between the two,
     * or below both when there are no accounts to keep apart from the rest. */
    private fun step(
        head: Int, layout: Int, flex: Float, fixed: Int = 0, today: Boolean = false, week: Boolean = false,
        tail: RemoteViews.() -> Unit = {}, fill: RemoteViews.() -> Unit
    ): Step {
        val day = today && busyToday
        val days = week && busyWeek
        val stretch = (flex * ROW).roundToInt()
        return Step(head + stretch + fixed + (if (day) TODAY else 0) + (if (days) WEEK else 0), stretch) { air ->
            frame(layout, day, days) {
                fill()
                if (ai.isEmpty()) tail()
                for ((rows, block) in AIR) if (air and rows != 0) add(views(block))
                if (ai.isNotEmpty()) tail()
            }
        }
    }

    /** [steps] run from the least a design shows to the most. Each gets the height it needs. */
    private fun ladder(steps: List<Step>): Map<SizeF, RemoteViews> = buildMap {
        // A step that needs no more height than an earlier one shows more in the same room.
        val kept = mutableListOf<Step>()
        for (step in steps) {
            kept.removeAll { it.need >= step.need }
            kept += step
        }
        // Few accounts leave room for more, even at the smallest size.
        val used = kept.drop(kept.indexOfLast { it.need <= SMALLEST }.coerceAtLeast(0))
        used.forEachIndexed { index, step ->
            val height = if (index == 0) SMALLEST else step.need
            put(SizeF(WIDTH, height.toFloat()), step.draw(0))
            // Until the next step fits, spare room stretches this one. Bars and tiles look
            // wrong at twice their size, so sizes past that give the rest to an empty block.
            val limit = used.getOrNull(index + 1)?.need ?: TALLEST
            var body = step.flex * STRETCH
            var spare = 0
            while (step.flex > 0 && spare < 4 && size + used.size - index <= SIZES) {
                val tall = (step.need - step.flex + body).roundToInt()
                if (tall > limit - ROW) break
                val air = ((body - step.flex * REST) / ROW).roundToInt().coerceAtMost(31)
                if (tall > height && air > 0) {
                    put(SizeF(WIDTH, tall.toFloat()), step.draw(air))
                    spare++
                }
                body *= GROWTH
            }
        }
    }

    // ------------------------------------------------------------------ what every design shares

    /** The sentence, the refresh button and both bands. [fill] adds what a design puts between them. */
    private fun frame(layout: Int, today: Boolean, week: Boolean, fill: RemoteViews.() -> Unit) = views(layout).apply {
        palette.surface(this)
        setOnClickPendingIntent(R.id.widget_root, open)
        head()
        removeAllViews(R.id.overview_rows)
        show(R.id.overview_empty, empty)
        palette.text(this, R.id.overview_empty, R.color.widget_muted)
        fill()
        today(today)
        week(week)
    }

    private fun accent(colors: RoomPalette) = when (tone) {
        R.color.widget_critical -> colors.coral
        R.color.widget_low -> colors.low
        else -> colors.mint
    }

    private fun stamp() = when {
        checking -> context.getString(R.string.phone_widget_checking)
        issue != null -> context.getString(R.string.overview_widget_retry)
        else -> data.stamp
    }

    /** The logo of the account a sentence names. A sentence about anything else gets the app's. */
    private fun mark() = glance.verdict.takeIf { !it.device }?.id?.let(::logoResource) ?: R.drawable.tide

    private fun RemoteViews.refreshButton(color: (RoomPalette) -> Int = { it.mint }) {
        setOnClickPendingIntent(R.id.overview_refresh, refresh)
        palette.refreshIcon(this, R.id.overview_refresh, checking, color)
        setContentDescription(R.id.overview_refresh, context.getString(
            if (checking) R.string.phone_widget_checking else R.string.overview_widget_refresh))
    }

    private fun RemoteViews.head() {
        refreshButton()
        // The sentence leads to what it names.
        val verdict = glance.verdict
        val subject = if (verdict.device) devices else account(verdict.id)
        setTextViewText(R.id.overview_verdict, verdict.title)
        palette.text(this, R.id.overview_verdict, tone)
        setOnClickPendingIntent(R.id.overview_verdict, subject)
        setTextViewText(R.id.overview_detail, verdict.detail)
        palette.text(this, R.id.overview_detail, R.color.widget_muted)
        setOnClickPendingIntent(R.id.overview_note, subject)
        setTextViewText(R.id.overview_stamp, stamp())
        palette.text(this, R.id.overview_stamp, R.color.widget_muted)
        when (design) {
            WidgetDesign.BOARD -> {
                palette.wash(this, R.id.overview_card, 40) { accent(it) }
                setImageViewResource(R.id.overview_mark, mark())
            }
            WidgetDesign.HEADLINE -> palette.text(this, R.id.overview_brand, R.color.widget_text)
            else -> Unit
        }
    }

    private fun color(stale: Boolean, low: Boolean = false) = when {
        stale -> R.color.widget_muted
        low -> R.color.widget_low
        else -> R.color.widget_text
    }

    // While an account is out, it says so and when it returns.
    private fun OverviewAI.figure() = if (out) context.getString(R.string.overview_widget_out) else value
    private fun OverviewAI.due() = if (out) back ?: reset else reset
    private fun OverviewAI.alarm() = (low || out) && !stale
    private fun OverviewAI.ink() = if (alarm()) R.color.widget_critical else color(stale)
    private fun OverviewAI.first() = id == glance.first
    private fun OverviewAI.meter(): (RoomPalette) -> Int = { colors ->
        when {
            stale -> colors.dim
            out -> colors.action
            low -> colors.coral
            else -> colors.healthy
        }
    }

    /** "Resets Jan 4", "Back 10:29", or a state that has no date. */
    private fun OverviewAI.date(): String? {
        val reset = due()
        return when {
            reset == dash -> null
            out && back != null -> context.getString(R.string.overview_widget_back, reset)
            stale || out || id == HIGGSFIELD -> reset
            else -> context.getString(R.string.widget_reset, reset)
        }
    }

    private fun said(item: OverviewAI): String {
        val summary = when {
            item.out -> context.getString(R.string.overview_widget_is_out, item.name)
            item.value == dash -> item.name
            else -> context.getString(R.string.widget_summary, item.name, item.value)
        }
        return listOfNotNull(summary, item.date(),
            if (item.first()) context.getString(R.string.overview_widget_first) else null).joinToString(". ")
    }

    /** Under a Codex logo, "Codex Personal" beside "Codex Work" only needs its second word. */
    private val short = ai.associate { item ->
        val provider = providerOf(item.id)
        val prefix = if (provider == "grok") "Grok" else providers[provider]
        val shared = ai.count { providerOf(it.id) == provider } > 1
        item.id to if (shared && prefix != null && item.title.startsWith("$prefix ")) item.title.removePrefix("$prefix ")
            else item.title
    }

    /** Fills a bar or a ring to [share] percent. An empty one draws nothing. */
    private fun RemoteViews.level(id: Int, share: Int?, strength: Int = 255, color: (RoomPalette) -> Int) {
        if (share == null || share <= 0) return
        show(id, true)
        setInt(id, "setImageLevel", share.coerceAtMost(100) * 100)
        palette.wash(this, id, strength, color)
    }

    private fun RemoteViews.tag() {
        show(R.id.overview_tag, true)
        palette.tint(this, R.id.overview_tag_back) { it.mint }
        palette.ink(this, R.id.overview_tag_text) { it.night }
    }

    private fun more(count: Int, tap: PendingIntent = open) = views(R.layout.overview_more).apply {
        setTextViewText(R.id.overview_cell, context.getString(R.string.overview_widget_extra, count))
        palette.text(this, R.id.overview_cell, R.color.widget_mint)
        setOnClickPendingIntent(R.id.overview_cell, tap)
    }

    private fun lines(count: Int, columns: Int, limit: Int) =
        if (count == 0) 0 else (minOf(count, limit) + columns - 1) / columns

    /** Lines of [columns] cells. When [items] outnumber [limit], the last cell counts the rest. */
    private fun <T> RemoteViews.grid(
        layout: Int, items: List<T>, columns: Int, limit: Int, tap: PendingIntent = open, cell: (T) -> RemoteViews
    ) {
        val shown = if (items.size > limit) items.take(limit - 1) else items
        val cells = shown.map(cell) + listOfNotNull(if (items.size > limit) more(items.size - shown.size, tap) else null)
        for (group in cells.chunked(columns.coerceAtLeast(1))) add(views(layout).apply {
            for (view in group) addView(R.id.overview_line, view)
            repeat(columns - group.size) { addView(R.id.overview_line, views(R.layout.overview_blank)) }
        })
    }

    /** What happens next, and the one machine that needs a look. */
    private fun RemoteViews.foot() = add(views(R.layout.overview_foot).apply {
        val next = glance.today.firstOrNull()
        val alert = tight?.let {
            context.getString(if (it.lowRam) R.string.overview_widget_low_ram else R.string.overview_widget_low_disk, it.name)
        }
        val count = data.devices.size.takeIf { it > 0 }?.let {
            context.resources.getQuantityString(R.plurals.overview_widget_machines, it, it)
        }
        val event = next?.let { "${context.clock(it.at, true)} ${it.text}" }
        val left = event ?: alert ?: count.orEmpty()
        val right = if (event != null) alert ?: count.orEmpty() else if (alert != null) count.orEmpty() else ""
        setTextViewText(R.id.overview_name, left)
        setTextViewText(R.id.overview_second, right)
        fun warn(text: String) = if (text == alert || (text == event && next?.warn == true)) R.color.widget_low
            else R.color.widget_muted
        palette.text(this, R.id.overview_name, warn(left))
        palette.text(this, R.id.overview_second, warn(right))
        setOnClickPendingIntent(R.id.overview_name, if (next != null) account(next.id) else devices)
        setOnClickPendingIntent(R.id.overview_second, devices)
    })

    /** Device rows under their heading. A design with bars draws the two capacities as bars. */
    private fun RemoteViews.machines(shown: List<OverviewDevice>, layout: Int = R.layout.overview_row) {
        if (shown.isEmpty()) return
        // A column none of these rows fills would only push the names aside.
        val cpu = shown.any { it.cpu != null }
        add(columns(false, data.devices.size - shown.size, cpu))
        for (item in shown) add(deviceRow(item, cpu, layout))
    }

    // ------------------------------------------------------------------ board

    private fun rows(fit: Fit) = frame(R.layout.overview_widget_board, fit.today, fit.week) {
        // Reserve a row in each populated section. Loan spare slots to the other section.
        val reserved = minOf(data.devices.size, maxOf(1, (fit.rows + 1) / 3))
        val aiCount = minOf(fit.rows - reserved, data.ai.size)
        val deviceCount = fit.rows - aiCount
        if (aiCount > 0) {
            add(columns(true, data.ai.size - aiCount).panel(R.id.overview_columns, R.drawable.overview_panel_top))
            data.ai.take(aiCount).forEachIndexed { index, item ->
                val end = index == aiCount - 1
                add(aiRow(item).panel(R.id.overview_row, when {
                    item.first() -> if (end) R.drawable.overview_first_bottom else R.drawable.overview_first_mid
                    end -> R.drawable.overview_panel_bottom
                    else -> R.drawable.overview_panel_mid
                }))
            }
        }
        if (aiCount > 0 && deviceCount > 0) add(views(R.layout.overview_gap))
        if (deviceCount > 0) {
            val shown = data.devices.take(deviceCount)
            val cpu = shown.any { it.cpu != null }
            add(columns(false, data.devices.size - deviceCount, cpu).panel(R.id.overview_columns, R.drawable.overview_panel_top))
            shown.forEachIndexed { index, item ->
                add(deviceRow(item, cpu).panel(R.id.overview_row,
                    if (index == shown.size - 1) R.drawable.overview_panel_bottom else R.drawable.overview_panel_mid))
            }
        }
    }

    /** A section is one panel: its heading is the top piece and its last row the bottom one. */
    private fun RemoteViews.panel(id: Int, piece: Int) = apply {
        setInt(id, "setBackgroundResource", piece)
        val edge = context.dp(8)
        setViewPadding(id, edge, 0, edge, 0)
    }

    private fun columns(ai: Boolean, more: Int, cpu: Boolean = false) =
        views(R.layout.overview_columns).apply {
            setOnClickPendingIntent(R.id.overview_columns, if (ai) open else devices)
            var title = context.getString(if (ai) R.string.overview_widget_ai else R.string.overview_widget_devices)
            if (more > 0) title = context.getString(R.string.overview_widget_more, title, more)
            // With a CPU column the unit moves to the title, and the two headings get short.
            val wide = !ai && cpu
            if (!ai) title = context.getString(
                if (wide) R.string.overview_widget_units_free else R.string.overview_widget_units, title)
            setTextViewText(R.id.overview_section, title)
            setTextViewText(R.id.overview_first_title, context.getString(when {
                ai -> R.string.overview_widget_remaining
                wide -> R.string.overview_widget_ram
                else -> R.string.phone_widget_memory
            }))
            setTextViewText(R.id.overview_second_title, context.getString(when {
                ai -> R.string.overview_widget_reset
                wide -> R.string.overview_widget_disk_short
                else -> R.string.overview_widget_disk
            }))
            show(R.id.overview_extra_title, wide)
            palette.text(this, R.id.overview_section, if (more > 0) R.color.widget_mint else R.color.widget_text)
            palette.text(this, R.id.overview_extra_title, R.color.widget_muted)
            palette.text(this, R.id.overview_first_title, R.color.widget_muted)
            palette.text(this, R.id.overview_second_title, R.color.widget_muted)
        }

    private fun aiRow(item: OverviewAI) = views(R.layout.overview_row).apply {
        setOnClickPendingIntent(R.id.overview_row, account(item.id))
        setImageViewResource(R.id.overview_symbol, logoResource(item.id))
        setTextViewText(R.id.overview_name, item.name)
        setTextViewText(R.id.overview_first, item.figure())
        setTextViewText(R.id.overview_second, item.due())
        setContentDescription(R.id.overview_row, said(item))
        palette.text(this, R.id.overview_name, color(item.stale))
        palette.text(this, R.id.overview_first, item.ink())
        palette.text(this, R.id.overview_second, if (item.soon) R.color.widget_mint else R.color.widget_muted)
        // An account that is out shows the wait instead: how much of the window has passed.
        val share = if (item.out) item.elapsed else item.percent
        if (share != null) {
            show(R.id.overview_bar, true)
            bars.getOrPut(item) {
                palette.image(R.id.overview_bar) { colors ->
                    val image = Bitmap.createBitmap(120, 4, Bitmap.Config.ARGB_8888)
                    val canvas = Canvas(image)
                    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = colors.track }
                    canvas.drawRoundRect(0f, 0f, 120f, 4f, 2f, 2f, paint)
                    paint.color = item.meter()(colors)
                    canvas.drawRoundRect(0f, 0f, 1.2f * share.coerceIn(0, 100), 4f, 2f, 2f, paint)
                    image
                }
            }(this)
        }
    }

    // One white drawing per shape, tinted in place. Every size shares it, and a
    // launcher that follows the system needs no second copy for the night.
    private fun RemoteViews.symbol(item: OverviewDevice) {
        setImageViewBitmap(R.id.overview_symbol, icons.getOrPut(item.icon) {
            DeviceSymbols.bitmap(item.icon, Color.WHITE, 36)
        })
        palette.tint(this, R.id.overview_symbol) { if (item.state != null) it.dim else DeviceSymbols.tint(item.color, it) }
    }

    private fun load(item: OverviewDevice) = item.cpu?.let { context.getString(R.string.overview_widget_percent, it) }

    private fun cpuInk(item: OverviewDevice) = when {
        item.cpu == null -> R.color.widget_muted
        item.cpu >= 90 -> R.color.widget_low
        else -> R.color.widget_text
    }

    private fun said(item: OverviewDevice) = listOfNotNull(item.name, item.state,
        load(item)?.let { context.getString(R.string.overview_widget_busy, it) },
        item.ram?.let { context.getString(R.string.overview_widget_capacity,
            context.getString(R.string.phone_widget_memory), capacity(it)) },
        item.disk?.let { context.getString(R.string.overview_widget_capacity,
            context.getString(R.string.overview_widget_disk), capacity(it)) }).joinToString(". ")

    private fun RemoteViews.gauge(id: Int, item: OverviewDevice, space: Capacity?, low: Boolean, strength: Int = 255) =
        level(id, space?.availablePercent, strength) { if (item.state != null) it.dim else if (low) it.low else it.healthy }

    private fun deviceRow(item: OverviewDevice, cpu: Boolean, layout: Int = R.layout.overview_row) = views(layout).apply {
        val stale = item.state != null
        setOnClickPendingIntent(R.id.overview_row, devices)
        symbol(item)
        setTextViewText(R.id.overview_name, item.name)
        palette.text(this, R.id.overview_name, color(stale))
        if (stale) {
            show(R.id.overview_state, true)
            setTextViewText(R.id.overview_state, item.state)
            palette.text(this, R.id.overview_state, R.color.widget_muted)
        }
        if (cpu) {
            show(R.id.overview_extra, true)
            setTextViewText(R.id.overview_extra, load(item) ?: dash)
            palette.text(this, R.id.overview_extra, cpuInk(item))
        }
        setTextViewText(R.id.overview_first, capacity(item.ram))
        setTextViewText(R.id.overview_second, capacity(item.disk))
        setContentDescription(R.id.overview_row, said(item))
        palette.text(this, R.id.overview_first, color(stale, item.lowRam))
        palette.text(this, R.id.overview_second, color(stale, item.lowDisk))
        if (layout == R.layout.overview_device_fuel) {
            gauge(R.id.overview_fill, item, item.ram, item.lowRam, BAR_STRENGTH)
            gauge(R.id.overview_fill_second, item, item.disk, item.lowDisk, BAR_STRENGTH)
        }
    }

    private fun amount(bytes: Long): String {
        val value = bytes.toDouble() / (1L shl 30)
        return if (bytes > 0 && value < .1) "<0.1" else numbers.format(value)
    }

    private fun capacity(space: Capacity?): CharSequence {
        if (space == null) return dash
        val free = amount(space.available)
        return SpannableString("$free / ${amount(space.total)}").apply {
            setSpan(StyleSpan(Typeface.BOLD), 0, free.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            setSpan(RelativeSizeSpan(.82f), free.length, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }

    // ------------------------------------------------------------------ dials

    /** A ring for every account. The smallest sizes line them up in one strip. */
    private fun dials(): List<Step> {
        val shown = data.devices.take(LISTED)
        val section = if (shown.isEmpty()) FOOT else SECTION
        val strip = if (ai.isEmpty()) 0f else STRIP
        val full = lines(ai.size, 3, 12) * DIALS
        fun RemoteViews.rings(all: Boolean) =
            if (all) grid(R.layout.overview_dials, ai, minOf(ai.size, 3), 12) { dial(it, true) }
            else grid(R.layout.overview_dials_compact, ai, minOf(ai.size, 6), 6) { dial(it, false) }
        val note: RemoteViews.() -> Unit = { foot() }
        val list: RemoteViews.() -> Unit = { if (shown.isEmpty()) foot() else machines(shown) }
        val layout = R.layout.overview_widget
        return buildList {
            if (ai.size > 3) {
                add(step(HEAD, layout, strip, FOOT, tail = note) { rings(false) })
                add(step(HEAD, layout, strip + shown.size, section, tail = list) { rings(false) })
                add(step(HEAD, layout, strip + shown.size, section, true, tail = list) { rings(false) })
                add(step(HEAD, layout, strip + shown.size, section, true, true, list) { rings(false) })
            } else {
                add(step(HEAD, layout, full, FOOT, tail = note) { rings(true) })
                add(step(HEAD, layout, full + shown.size, section, tail = list) { rings(true) })
            }
            add(step(HEAD, layout, full + shown.size, section, true, tail = list) { rings(true) })
            add(step(HEAD, layout, full + shown.size, section, true, true, list) { rings(true) })
        }
    }

    private fun dial(item: OverviewAI, full: Boolean) =
        views(if (full) R.layout.overview_dial else R.layout.overview_dial_compact).apply {
            setOnClickPendingIntent(R.id.overview_cell, account(item.id))
            setContentDescription(R.id.overview_cell, said(item))
            setImageViewResource(R.id.overview_symbol, logoResource(item.id))
            setTextViewText(R.id.overview_first, item.figure())
            palette.text(this, R.id.overview_first, item.ink())
            setTextViewText(R.id.overview_name, if (full) item.name else short[item.id])
            palette.text(this, R.id.overview_name, if (full) color(item.stale) else R.color.widget_muted)
            // An account that is out shows the wait instead: how much of the window has passed.
            level(R.id.overview_fill, if (item.out) item.elapsed else item.percent, color = item.meter())
            if (item.first()) {
                show(R.id.overview_back, true)
                palette.wash(this, R.id.overview_back, 44) { it.mint }
            }
            if (!full) return@apply
            if (item.first()) tag() else {
                setTextViewText(R.id.overview_second, item.date().orEmpty())
                palette.text(this, R.id.overview_second, if (item.soon) R.color.widget_mint else R.color.widget_muted)
            }
        }

    // ------------------------------------------------------------------ fuel

    /** Each account is one thick bar and its fill is what is left. The smallest sizes
     * put two short bars on a line. */
    private fun fuel(): List<Step> {
        val shown = data.devices.take(LISTED)
        val section = if (shown.isEmpty()) FOOT else SECTION
        val list = shown.size * GAUGE
        val whole = ai.size <= BARS
        val bars = (if (whole) ai.size else BARS - 1) * BAR + (if (whole) 0f else PAIRS)
        fun RemoteViews.minis(limit: Int) = grid(R.layout.overview_fuel_line, ai, 2, limit) { bar(it, true) }
        fun RemoteViews.full() {
            for (item in if (whole) ai else ai.take(BARS - 1)) add(bar(item, false))
            if (!whole) add(views(R.layout.overview_pairs).apply {
                addView(R.id.overview_line, more(ai.size - BARS + 1))
            })
        }
        val note: RemoteViews.() -> Unit = { foot() }
        val gauges: RemoteViews.() -> Unit = {
            if (shown.isEmpty()) foot() else machines(shown, R.layout.overview_device_fuel)
        }
        val layout = R.layout.overview_widget
        return buildList {
            if (ai.size > 2) {
                add(step(HEAD, layout, lines(ai.size, 2, 6) * MINI, FOOT, tail = note) { minis(6) })
                val mini = lines(ai.size, 2, 8) * MINI
                add(step(HEAD, layout, mini + list, section, tail = gauges) { minis(8) })
                add(step(HEAD, layout, mini + list, section, true, tail = gauges) { minis(8) })
                add(step(HEAD, layout, mini + list, section, true, true, gauges) { minis(8) })
            } else {
                add(step(HEAD, layout, bars, FOOT, tail = note) { full() })
                add(step(HEAD, layout, bars + list, section, tail = gauges) { full() })
            }
            add(step(HEAD, layout, bars + list, section, true, tail = gauges) { full() })
            add(step(HEAD, layout, bars + list, section, true, true, gauges) { full() })
        }
    }

    private fun bar(item: OverviewAI, mini: Boolean) =
        views(if (mini) R.layout.overview_fuel_mini else R.layout.overview_fuel).apply {
            setOnClickPendingIntent(R.id.overview_cell, account(item.id))
            setContentDescription(R.id.overview_cell, said(item))
            setImageViewResource(R.id.overview_symbol, logoResource(item.id))
            setTextViewText(R.id.overview_name, if (mini) short[item.id] else item.name)
            palette.text(this, R.id.overview_name, color(item.stale))
            setTextViewText(R.id.overview_first, item.figure())
            palette.text(this, R.id.overview_first, item.ink())
            // An empty bar is the news while an account is out. A thin line counts the wait.
            if (item.out) level(R.id.overview_wait, item.elapsed) { it.action }
            else level(R.id.overview_fill, item.percent, if (item.first()) FIRST_STRENGTH else BAR_STRENGTH, item.meter())
            if (mini) return@apply
            setTextViewText(R.id.overview_second, item.date().orEmpty())
            palette.text(this, R.id.overview_second, if (item.soon) R.color.widget_mint else R.color.widget_muted)
            if (item.first()) tag()
        }

    // ------------------------------------------------------------------ tiles

    /** A tile for every account and machine. The smallest size is one solid tile for
     * the sentence with the rest as small tiles beside it. */
    private fun tiles(): List<Step> {
        val grid = lines(ai.size, 2, 8) * TILE
        val row = if (data.devices.isEmpty()) 0f else DEVICE_TILE
        fun RemoteViews.accounts() = grid(R.layout.overview_tiles, ai, 2, 8) { tile(it) }
        val machineTiles: RemoteViews.() -> Unit = {
            grid(R.layout.overview_device_tiles, data.devices, minOf(data.devices.size, 3), 3, devices) { deviceTile(it) }
        }
        val layout = R.layout.overview_widget
        return buildList {
            if (!empty) add(Step(SMALLEST, 0) { hero() })
            add(step(HEAD, layout, grid) { accounts() })
            add(step(HEAD, layout, grid, today = true) { accounts() })
            add(step(HEAD, layout, grid + row, today = true, tail = machineTiles) { accounts() })
            add(step(HEAD, layout, grid + row, today = true, week = true, tail = machineTiles) { accounts() })
        }
    }

    private fun tile(item: OverviewAI) = views(R.layout.overview_tile).apply {
        // The account to use first is the one solid tile.
        val solid = item.first() && !item.stale
        setOnClickPendingIntent(R.id.overview_cell, account(item.id))
        setContentDescription(R.id.overview_cell, said(item))
        setImageViewResource(R.id.overview_symbol, logoResource(item.id))
        setTextViewText(R.id.overview_name, item.name)
        setTextViewText(R.id.overview_first, item.figure())
        setTextViewText(R.id.overview_second, when {
            item.first() -> context.getString(R.string.overview_widget_first)
            item.out && item.back != null -> context.getString(R.string.overview_widget_back, item.due())
            else -> item.due()
        })
        if (solid) {
            setImageViewResource(R.id.overview_back, R.drawable.overview_plate)
            palette.tint(this, R.id.overview_back) { it.mint }
            for (text in listOf(R.id.overview_name, R.id.overview_first, R.id.overview_second)) {
                palette.ink(this, text) { it.night }
            }
            setImageViewResource(R.id.overview_track, R.drawable.overview_plate)
            palette.wash(this, R.id.overview_track, 56) { it.night }
        } else {
            if (item.alarm() && item.out) {
                setImageViewResource(R.id.overview_back, R.drawable.overview_plate)
                palette.wash(this, R.id.overview_back, 36) { it.coral }
            }
            palette.text(this, R.id.overview_name, color(item.stale))
            palette.text(this, R.id.overview_first, item.ink())
            palette.text(this, R.id.overview_second, if (item.soon) R.color.widget_mint else R.color.widget_muted)
        }
        val meter = item.meter()
        level(R.id.overview_fill, if (item.out) item.elapsed else item.percent) { if (solid) it.night else meter(it) }
    }

    private fun free(space: Capacity?) = space?.let { amount(it.available) } ?: dash

    private fun deviceTile(item: OverviewDevice) = views(R.layout.overview_device_tile).apply {
        val stale = item.state != null
        setOnClickPendingIntent(R.id.overview_cell, devices)
        setContentDescription(R.id.overview_cell, said(item))
        symbol(item)
        setTextViewText(R.id.overview_name, item.name)
        palette.text(this, R.id.overview_name, color(stale))
        // An old reading says so where its CPU figure would be.
        if (stale) setTextViewText(R.id.overview_state, item.state)
        palette.text(this, R.id.overview_state, R.color.widget_muted)
        setTextViewText(R.id.overview_extra, if (stale) "" else load(item) ?: dash)
        palette.text(this, R.id.overview_extra, cpuInk(item))
        setTextViewText(R.id.overview_first, free(item.ram))
        setTextViewText(R.id.overview_second, free(item.disk))
        palette.text(this, R.id.overview_first, color(stale, item.lowRam))
        palette.text(this, R.id.overview_second, color(stale, item.lowDisk))
        palette.text(this, R.id.overview_first_title, R.color.widget_muted)
        palette.text(this, R.id.overview_second_title, R.color.widget_muted)
        gauge(R.id.overview_fill, item, item.ram, item.lowRam)
        gauge(R.id.overview_fill_second, item, item.disk, item.lowDisk)
    }

    private fun hero() = views(R.layout.overview_widget_hero).apply {
        palette.surface(this)
        setOnClickPendingIntent(R.id.widget_root, open)
        val verdict = glance.verdict
        // A sentence with no news is a quiet tile. News takes its color.
        val plain = verdict.key.isEmpty()
        val on: (RoomPalette) -> Int = { if (plain) it.ink else it.night }
        val soft: (RoomPalette) -> Int = { if (plain) it.dim else it.night }
        if (plain) palette.wash(this, R.id.overview_card, 30) { it.ink }
        else palette.wash(this, R.id.overview_card, 255) { accent(it) }
        refreshButton { if (plain) it.mint else it.night }
        setOnClickPendingIntent(R.id.overview_hero, if (verdict.device) devices else account(verdict.id))
        setContentDescription(R.id.overview_hero, listOf(verdict.title, verdict.detail).filter { it.isNotEmpty() }.joinToString(". "))
        // "Use Grok first" becomes a name and its figure, the way the other tiles read.
        val pick = ai.firstOrNull { it.first() && it.id == verdict.id }
        setTextViewText(R.id.overview_caption, context.getString(
            if (pick != null) R.string.overview_widget_first else R.string.app_name))
        palette.ink(this, R.id.overview_caption, soft)
        setImageViewResource(R.id.overview_mark, mark())
        setTextViewText(R.id.overview_verdict, pick?.let { short[it.id] } ?: verdict.title)
        palette.ink(this, R.id.overview_verdict, on)
        show(R.id.overview_figure, pick != null)
        setTextViewText(R.id.overview_figure, pick?.figure().orEmpty())
        palette.ink(this, R.id.overview_figure, on)
        setTextViewText(R.id.overview_detail, pick?.date() ?: verdict.detail)
        palette.ink(this, R.id.overview_detail, soft)
        setTextViewText(R.id.overview_stamp, stamp())
        palette.ink(this, R.id.overview_stamp, soft)

        removeAllViews(R.id.overview_rows)
        val others = ai.filter { it != pick }
        val machine = tight ?: data.devices.firstOrNull()
        val places = if (machine == null) 6 else 5
        val shown = if (others.size > places) others.take(places - 1) else others
        val cells = shown.map { mini(it) } + listOfNotNull(
            if (others.size > places) more(others.size - shown.size) else null, machine?.let { miniDevice(it) })
        for (group in cells.chunked(2)) add(views(R.layout.overview_minis).apply {
            for (view in group) addView(R.id.overview_line, view)
            repeat(2 - group.size) { addView(R.id.overview_line, views(R.layout.overview_blank)) }
        })
        // Two tiles would each be half the widget tall.
        repeat(2 - (cells.size + 1) / 2) { add(views(R.layout.overview_minis)) }
    }

    private fun mini(item: OverviewAI) = views(R.layout.overview_mini).apply {
        setOnClickPendingIntent(R.id.overview_cell, account(item.id))
        setContentDescription(R.id.overview_cell, said(item))
        setImageViewResource(R.id.overview_symbol, logoResource(item.id))
        setTextViewText(R.id.overview_name, short[item.id])
        palette.text(this, R.id.overview_name, R.color.widget_muted)
        setTextViewText(R.id.overview_first, item.figure())
        palette.text(this, R.id.overview_first, item.ink())
        if (item.alarm() && item.out) {
            setImageViewResource(R.id.overview_back, R.drawable.overview_plate)
            palette.wash(this, R.id.overview_back, 36) { it.coral }
        }
    }

    private fun miniDevice(item: OverviewDevice) = views(R.layout.overview_mini).apply {
        // Memory, unless the disk is the one thing that is low.
        val disk = item.lowDisk && !item.lowRam
        val space = if (disk) item.disk else item.ram
        val unit = context.getString(if (disk) R.string.overview_widget_disk_short else R.string.overview_widget_ram)
        setOnClickPendingIntent(R.id.overview_cell, devices)
        setContentDescription(R.id.overview_cell, said(item))
        symbol(item)
        setTextViewText(R.id.overview_name, item.name)
        palette.text(this, R.id.overview_name, R.color.widget_muted)
        val free = free(space)
        setTextViewText(R.id.overview_first, if (space == null) item.state ?: dash else SpannableString("$free GiB $unit").apply {
            setSpan(RelativeSizeSpan(.62f), free.length, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        })
        palette.text(this, R.id.overview_first, color(item.state != null, item.lowRam || item.lowDisk))
    }

    // ------------------------------------------------------------------ headline

    /** The sentence, large. The accounts are chips at first and a list once there is room. */
    private fun headline(): List<Step> {
        val shown = data.devices.take(LISTED)
        val section = if (shown.isEmpty()) FOOT else SECTION
        // The sentence already names the account to use first.
        val others = ai.filter { !it.first() }
        val across = if (others.size <= 3) others.size else (minOf(others.size, 6) + 1) / 2
        val chips = lines(others.size, across, 6) * CHIPS
        val pairs = lines(ai.size, 2, 10) * PAIRS
        val soon = glance.today.take(3)
        fun RemoteViews.chips() = grid(R.layout.overview_chips, others, across, 6) { chip(it) }
        fun RemoteViews.pairs() = grid(R.layout.overview_pairs, ai, 2, 10) { pair(it) }
        val note: RemoteViews.() -> Unit = { foot() }
        val list: RemoteViews.() -> Unit = { if (shown.isEmpty()) foot() else machines(shown) }
        val layout = R.layout.overview_widget_headline
        return buildList {
            add(step(TITLE, layout, chips, FOOT, tail = note) { chips() })
            add(step(TITLE, layout, chips, FOOT, true, tail = note) { chips() })
            add(step(TITLE, layout, pairs + shown.size, section, true, tail = list) { pairs() })
            add(step(TITLE, layout, pairs + shown.size, section, true, true, list) { pairs() })
            // With the most room, the next things today are spelled out above their line.
            if (soon.isNotEmpty()) add(step(TITLE, layout, pairs + shown.size + soon.size * MOMENT, section, true, true, {
                list()
                for (next in soon) add(moment(next))
            }) { pairs() })
        }
    }

    private fun chip(item: OverviewAI) = views(R.layout.overview_chip).apply {
        setOnClickPendingIntent(R.id.overview_cell, account(item.id))
        setContentDescription(R.id.overview_cell, said(item))
        setImageViewResource(R.id.overview_symbol, logoResource(item.id))
        setTextViewText(R.id.overview_first, item.figure())
        palette.text(this, R.id.overview_first, item.ink())
    }

    private fun pair(item: OverviewAI) = views(R.layout.overview_pair).apply {
        setOnClickPendingIntent(R.id.overview_cell, account(item.id))
        setContentDescription(R.id.overview_cell, said(item))
        setImageViewResource(R.id.overview_symbol, logoResource(item.id))
        setTextViewText(R.id.overview_name, item.name)
        palette.text(this, R.id.overview_name, color(item.stale))
        setTextViewText(R.id.overview_first, item.figure())
        palette.text(this, R.id.overview_first, if (item.first() && !item.stale) R.color.widget_mint else item.ink())
    }

    private fun moment(moment: Moment) = views(R.layout.overview_moment).apply {
        val time = context.clock(moment.at, true)
        setOnClickPendingIntent(R.id.overview_cell, account(moment.id))
        setContentDescription(R.id.overview_cell, "$time, ${moment.text}")
        setTextViewText(R.id.overview_first, time)
        palette.text(this, R.id.overview_first, if (moment.warn) R.color.widget_low else R.color.widget_text)
        setImageViewResource(R.id.overview_symbol, logoResource(moment.id))
        setTextViewText(R.id.overview_name, moment.text)
        palette.text(this, R.id.overview_name, if (moment.warn) R.color.widget_low else R.color.widget_muted)
    }

    // ------------------------------------------------------------------ today and the week

    /** The next 24 hours as a line. Twelve places keep their share of any width,
     * which a picture of the line could not do without stretching. */
    private fun RemoteViews.today(visible: Boolean) {
        show(R.id.overview_today, visible)
        if (!visible) return
        setOnClickPendingIntent(R.id.overview_today, open)
        palette.text(this, R.id.overview_today_title, R.color.widget_text)
        // As many as fit, soonest first. The line ends in an ellipsis, never in small print.
        setTextViewText(R.id.overview_today_next,
            glance.today.joinToString("  ·  ") { "${context.clock(it.at, true)} ${it.text}" })
        palette.text(this, R.id.overview_today_next, R.color.widget_muted)
        for (tick in TICKS) palette.text(this, tick, R.color.widget_muted)
        palette.tint(this, R.id.overview_now) { it.mint }
        palette.fill(this, R.id.overview_track) { it.track }
        val places = arrayOfNulls<Moment>(PLACES)
        for (moment in glance.today) {
            val wanted = (DayLine.place(moment.at - now) * PLACES).toInt().coerceIn(0, PLACES - 1)
            // Two things in the same hour sit side by side, in the order they happen.
            val free = (wanted until PLACES).firstOrNull { places[it] == null }
                ?: (wanted downTo 0).firstOrNull { places[it] == null } ?: break
            places[free] = moment
        }
        removeAllViews(R.id.overview_pins)
        for (moment in places) addView(R.id.overview_pins, pin(moment))
    }

    private fun pin(moment: Moment?) = views(R.layout.overview_pin).apply {
        if (moment == null) return@apply
        for (part in listOf(R.id.overview_pin_ring, R.id.overview_pin_face, R.id.overview_pin_logo)) show(part, true)
        setImageViewResource(R.id.overview_pin_logo, logoResource(moment.id))
        palette.tint(this, R.id.overview_pin_ring) { if (moment.warn) it.low else it.mint }
        palette.tint(this, R.id.overview_pin_face) { it.night }
        setOnClickPendingIntent(R.id.overview_pin, account(moment.id))
        setContentDescription(R.id.overview_pin, "${context.clock(moment.at, true)}, ${moment.text}")
    }

    private fun RemoteViews.week(visible: Boolean) {
        show(R.id.overview_week, visible)
        if (!visible) return
        setOnClickPendingIntent(R.id.overview_week, open)
        palette.text(this, R.id.overview_week_title, R.color.widget_text)
        val index = glance.week.indexOfFirst { it.marks.isNotEmpty() }
        val soonest = glance.week[index]
        val title = when (index) {
            0 -> context.getString(R.string.overview_widget_today)
            1 -> context.getString(R.string.overview_widget_tomorrow)
            else -> soonest.date.dayOfWeek.getDisplayName(TextStyle.FULL, Locale.getDefault())
        }
        setTextViewText(R.id.overview_week_next, "$title  ·  " + soonest.marks.joinToString(", ") { it.text })
        palette.text(this, R.id.overview_week_next, R.color.widget_muted)
        removeAllViews(R.id.overview_days)
        glance.week.forEachIndexed { n, day -> addView(R.id.overview_days, day(n, day)) }
    }

    private fun day(index: Int, day: Day) = views(R.layout.overview_day).apply {
        val ids = day.marks.map { it.id }.distinct()
        val name = if (index == 0) context.getString(R.string.overview_widget_today)
            else day.date.dayOfWeek.getDisplayName(TextStyle.SHORT, Locale.getDefault())
        val number = day.date.dayOfMonth.toString()
        setTextViewText(R.id.overview_day_name, name)
        palette.text(this, R.id.overview_day_name, R.color.widget_muted)
        if (ids.isEmpty()) {
            setTextViewText(R.id.overview_day_number, number)
            palette.text(this, R.id.overview_day_number, R.color.widget_muted)
            palette.tint(this, R.id.overview_day_none) { it.track }
            return@apply
        }
        setTextViewText(R.id.overview_day_number, SpannableString(number).apply {
            setSpan(StyleSpan(Typeface.BOLD), 0, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        })
        // A plan that ends is the one date here that costs something.
        palette.text(this, R.id.overview_day_number,
            if (day.marks.any { it.ends }) R.color.widget_low else R.color.widget_text)
        show(R.id.overview_day_none, false)
        show(R.id.overview_day_first, true)
        setImageViewResource(R.id.overview_day_first, logoResource(ids[0]))
        if (ids.size == 2) {
            show(R.id.overview_day_second, true)
            setImageViewResource(R.id.overview_day_second, logoResource(ids[1]))
        } else if (ids.size > 2) {
            show(R.id.overview_day_more, true)
            setTextViewText(R.id.overview_day_more, context.getString(R.string.overview_widget_extra, ids.size - 1))
            palette.text(this, R.id.overview_day_more, R.color.widget_muted)
        }
        setOnClickPendingIntent(R.id.overview_day, account(ids[0]))
        setContentDescription(R.id.overview_day, "$name $number, " + day.marks.joinToString(", ") { it.text })
    }

    internal companion object {
        // Heights in dp. The smallest launcher size is 240 × 180.
        const val WIDTH = 240f
        const val SMALLEST = 180
        // Nothing new appears past the last step, and no phone has a taller widget than this.
        const val TALLEST = 640
        const val SIZES = 12
        // The sentence, its second line, the gap under them and the bottom edge.
        const val HEAD = 38 + 16 + 4 + 6
        // Board's card with its margins, and Headline's three lines.
        const val CARD = 4 + 50 + 2 + 6
        const val TITLE = 26 + 36 + 16 + 4 + 6
        const val SECTION = 18
        const val GAP = 2
        const val FOOT = 16
        const val ROW = 23
        const val TODAY = 52
        const val WEEK = 58
        const val PLACES = 12
        // The layouts hold the same weights: the height of a line, in rows.
        const val DIALS = 4.2f
        const val STRIP = 3.3f
        const val BAR = 1.5f
        const val MINI = 1.35f
        const val GAUGE = 1.05f
        const val TILE = 2.7f
        const val DEVICE_TILE = 3.1f
        const val CHIPS = 1.3f
        const val PAIRS = 1.05f
        const val MOMENT = .87f
        // How far a step may stretch, what it returns to, and how the sizes after it grow.
        const val STRETCH = 2f
        const val REST = 1.5f
        const val GROWTH = 1.33f
        const val LISTED = 4
        const val BARS = 8
        const val BAR_STRENGTH = 88
        const val FIRST_STRENGTH = 136
        val AIR = listOf(16 to R.layout.overview_air_16, 8 to R.layout.overview_air_8, 4 to R.layout.overview_air_4,
            2 to R.layout.overview_air_2, 1 to R.layout.overview_air_1)
        val TICKS = listOf(R.id.overview_tick_0, R.id.overview_tick_1, R.id.overview_tick_2,
            R.id.overview_tick_3, R.id.overview_tick_4, R.id.overview_tick_5)

        /** What the style editor shows before a choice is applied: the saved readings,
         * or an example on a phone that has none yet. */
        fun preview(context: Context): (WidgetAppearance) -> Map<SizeF, RemoteViews> {
            val now = System.currentTimeMillis()
            val readings = Store.load(context)
            var data = context.overview(now, readings, widget = true)
            var glance = context.glance(now, readings, data, widget = true)
            if (data.ai.isEmpty()) {
                fun date(days: Int) = DateFormat.format("MMM d", now + days * 24 * 60 * MINUTE).toString()
                data = data.copy(ai = listOf(
                    OverviewAI("claude", "Claude", "43%", date(3), 43),
                    OverviewAI("codex", "Codex", "72%", date(4), 72),
                    OverviewAI("grok", "Grok", "62%", date(1), 62),
                    OverviewAI("antigravity", "Antigravity", "9%", date(6), 9, low = true)))
                glance = glance.copy(verdict = Verdict(context.getString(R.string.widget_design_example),
                    context.getString(R.string.widget_design_example_detail), "Grok", Tone.GOOD, "grok"), first = "grok")
            }
            return { style -> OverviewWidgetLayout(context, data, glance, now, style).layouts() }
        }
    }
}
