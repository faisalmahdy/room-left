package io.github.faisalmahdy.roomleft

import android.app.Application
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Parcel
import android.view.View
import android.view.ViewGroup
import android.appwidget.AppWidgetManager
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.RemoteViews
import android.widget.TextView
import java.io.File
import java.time.LocalDateTime
import java.time.ZoneId
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class OverviewWidgetTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val now = LocalDateTime.of(2026, 12, 30, 9, 41).atZone(ZoneId.systemDefault()).toInstant().toEpochMilli()
    private val today = Subscriptions.today(now)
    private fun space(free: Double, total: Long) = Capacity(total shl 30, (free * (1L shl 30)).toLong())

    private fun example(alerts: Boolean = true) = Overview(
        ai = listOf(
            if (alerts) OverviewAI("codex", "Codex Personal", "0%", "Jan 1", 0, low = true,
                out = true, back = "10:29", elapsed = 84, soon = true)
            else OverviewAI("codex", "Codex Personal", "56%", "11:41", 56),
            OverviewAI("codex-work", "Codex Work", "72%", "Jan 4", 72),
            OverviewAI("claude", "Claude · Weekly", "43%", "Jan 3", 43, title = "Claude"),
            OverviewAI("grok", "Grok", "62%", "Thu 14:20", 62),
            OverviewAI("antigravity", "Antigravity", if (alerts) "9%" else "91%", "Jan 7",
                if (alerts) 9 else 91, low = alerts),
            OverviewAI(HIGGSFIELD, "Higgsfield", "574 cr", "Renews Jan 6")
        ),
        devices = listOf(
            OverviewDevice(null, "S24 Ultra", "phone", "", space(4.0, 12), space(84.0, 256)),
            OverviewDevice("one", "ThinkPad", "laptop", "blue",
                space(if (alerts) 2.5 else 12.5, 32), space(127.0, 512), lowRam = alerts, cpu = 71),
            OverviewDevice("two", "Omarchy", "drive", "violet", space(7.0, 16), space(96.0, 256), cpu = 12)
        ),
        stamp = "AI · 09:41"
    )

    private fun summary(alerts: Boolean = true) = Glance(
        if (alerts) Verdict("Use Grok first", "Refills tomorrow, partly unused.", "Grok", Tone.GOOD, "grok")
        else Verdict("Plenty of room", "Nothing needs you."),
        ready = if (alerts) 4 else 5, total = 5, first = if (alerts) "grok" else null,
        today = if (!alerts) emptyList() else listOf(
            Moment(now + 48 * MINUTE, "codex", "Codex Personal is back"),
            Moment(now + 154 * MINUTE, "claude", "Claude 5-hour refills"),
            Moment(now + 204 * MINUTE, "codex", "1 Codex Personal reset credit expires", true),
            Moment(now + 540 * MINUTE, "antigravity", "Antigravity Gemini · 5h refills")),
        week = (0L..7L).map { day ->
            Day(today.plusDays(day), when (day) {
                1L -> listOf(DayMark("grok", "Grok refills"))
                3L -> listOf(DayMark("claude", "Claude refills"), DayMark("codex-work", "Codex Work refills"))
                4L -> listOf(DayMark("antigravity", "Antigravity refills"))
                5L -> listOf(DayMark("codex", "Codex Personal ends", true))
                7L -> listOf(DayMark(HIGGSFIELD, "Higgsfield renews"))
                else -> emptyList()
            })
        }
    )
    private val quietWeek get() = summary(false).week.map { it.copy(marks = emptyList()) }

    private fun sizes(data: Overview = example(), glance: Glance = summary()) =
        OverviewWidgetLayout(app, data, glance, now).layouts()
    private fun layout(data: Overview = example(), glance: Glance = summary(), width: Int = 320, height: Int = 360) =
        RoomWidget.forSize(sizes(data, glance), width, height)
    private fun View.children(id: Int) = findViewById<ViewGroup>(id).let { group ->
        (0 until group.childCount).map { group.getChildAt(it) }
    }
    private fun View.rows() = children(R.id.overview_rows)
    private fun View.entries() = rows().filter { it.id == R.id.overview_row }
    private fun View.text(id: Int) = findViewById<TextView>(id).text.toString()
    private fun View.color(id: Int) = findViewById<TextView>(id).currentTextColor
    private fun View.shown(id: Int) = findViewById<View>(id).visibility == View.VISIBLE
    /** The row to use first is lit inside its panel. Every row has a piece of the panel behind it. */
    private fun View.lit() = shadowOf(background).createdFromResId.let {
        it == R.drawable.overview_first_mid || it == R.drawable.overview_first_bottom
    }
    private fun View.tap(): Intent {
        assertTrue(performClick())
        return shadowOf(app).nextStartedActivity
    }

    private fun View.render(width: Int, height: Int, name: String) {
        val w = app.dp(width)
        val h = app.dp(height)
        measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY))
        layout(0, 0, w, h)
        val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        draw(Canvas(bitmap))
        val output = File("build/reports/phone/widget-overview-$name-$width-$height.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        bitmap.recycle()
        val section = findViewById<ViewGroup>(R.id.overview_rows)
        assertTrue(section.bottom <= h)
        for (child in rows()) {
            assertTrue(child.bottom <= section.height)
            // The gap between two panels is the one child that is not a line of text.
            if (child.id != View.NO_ID) assertTrue("Clipped a row at $width × $height", child.height >= app.dp(18))
        }
        // Whatever shows below the rows is whole.
        for (band in listOf(R.id.overview_today, R.id.overview_week)) {
            if (shown(band)) assertTrue("Clipped a band at $width × $height",
                findViewById<View>(band).bottom <= h - app.dp(6))
        }
    }

    /** Draws one size of a design and checks that nothing in it is cut off. */
    private fun View.draw(width: Int, height: Int, name: String) {
        val w = app.dp(width)
        val h = app.dp(height)
        measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY))
        layout(0, 0, w, h)
        val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        draw(Canvas(bitmap))
        val output = File("build/reports/phone/widget-design-$name-$width-$height.png")
        output.parentFile?.mkdirs()
        output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        bitmap.recycle()
        fun check(view: View, path: String) {
            if (view.visibility != View.VISIBLE) return
            val at = "$path/${runCatching { resources.getResourceEntryName(view.id) }.getOrDefault(view.javaClass.simpleName)}"
            if (view is TextView && view.text.isNotEmpty()) {
                assertTrue("No room for \"${view.text}\" at $at in $name $width × $height", view.width > 0 &&
                    view.layout.height <= view.height - view.paddingTop - view.paddingBottom + app.dp(1))
            }
            if (view is ViewGroup) for (index in 0 until view.childCount) {
                val child = view.getChildAt(index)
                if (child.visibility == View.VISIBLE) assertTrue("$at cuts off a child in $name $width × $height",
                    child.top >= 0 && child.left >= 0 && child.bottom <= view.height && child.right <= view.width)
                check(child, at)
            }
        }
        check(this, "")
    }

    private fun use(design: WidgetDesign, mode: WidgetMode = WidgetMode.DARK) =
        Store.setWidgetAppearance(app, WidgetAppearance(mode, design = design))
    private fun View.all(): List<View> =
        if (this is ViewGroup) listOf(this) + (0 until childCount).flatMap { getChildAt(it).all() } else listOf(this)
    private fun View.cells() = all().filter { it.id == R.id.overview_cell }
    private fun View.said() = all().mapNotNull { it.contentDescription?.toString() }
    private fun View.level(id: Int) = findViewById<ImageView>(id).let { if (it.visibility == View.VISIBLE) it.drawable.level else null }
    private fun at(width: Int, height: Int, data: Overview = example(), glance: Glance = summary()) =
        RoomWidget.forSize(sizes(data, glance), width, height).apply(app, FrameLayout(app))

    /** Android 8 to 11 picks one layout itself and has no colours that follow the system theme. */
    @Test @Config(sdk = [30]) fun everyDesignDrawsBeforeAndroid12() {
        for (design in WidgetDesign.entries) for (mode in WidgetMode.entries) {
            use(design, mode)
            for ((w, h) in listOf(240 to 180, 360 to 330, 360 to 560)) {
                val root = at(w, h)
                assertTrue("$design $mode $w×$h", root.children(R.id.overview_rows).isNotEmpty())
                // The smallest Tiles size is the account itself, under the words "Use first".
                val hero = root.findViewById<View>(R.id.overview_hero) != null
                assertEquals("$design $mode $w×$h", design == WidgetDesign.TILES && h == 180, hero)
                assertEquals("$design $mode $w×$h", if (hero) "Grok" else "Use Grok first", root.text(R.id.overview_verdict))
            }
        }
    }

    @Test fun everyDesignFitsItsReadingsAtEverySizeInBothThemes() {
        for (design in WidgetDesign.entries) for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            use(design, mode)
            for (alerts in listOf(true, false)) {
                val data = example(alerts)
                val sizes = sizes(data, summary(alerts))
                val heights = sizes.keys.map { it.height.toInt() }
                assertEquals(heights.sorted(), heights)
                assertEquals(180, heights.first())
                assertTrue("$design has ${sizes.size} sizes", sizes.size <= 12)
                val name = "${design.name.lowercase()}-$mode-${if (alerts) "alerts" else "quiet"}"
                for ((w, h) in listOf(240 to 180, 360 to 210, 360 to 330, 360 to 440, 360 to 560)) {
                    val root = RoomWidget.forSize(sizes, w, h).apply(app, FrameLayout(app))
                    root.draw(w, h, name)
                    // Every size says the sentence, whatever else it has room for.
                    val sentence = if (alerts) "Use Grok first" else "Plenty of room"
                    assertTrue("$name $w × $h", root.text(R.id.overview_verdict) == sentence ||
                        root.findViewById<View>(R.id.overview_hero).contentDescription.startsWith(sentence))
                    if (h < 560) continue
                    // With the most room every account and machine is there, above both bands.
                    val said = root.said()
                    for (item in data.ai) assertTrue("$name lost ${item.name}", said.any { it.startsWith(item.name) })
                    for (item in data.devices) assertTrue("$name lost ${item.name}", said.any { it.startsWith(item.name) })
                    assertEquals(alerts, root.shown(R.id.overview_today))
                    assertTrue(root.shown(R.id.overview_week))
                }
            }
        }
    }

    @Test fun everyDesignOpensWhatItShowsAndOnlyRefreshStaysOnTheHomeScreen() {
        val ids = example().ai.map { it.id }
        for (design in WidgetDesign.entries.drop(1)) {
            use(design)
            val root = at(360, 560)
            assertEquals(MainActivity::class.java.name, root.tap().component?.className)
            assertEquals("grok", root.findViewById<View>(R.id.overview_verdict).tap().getStringExtra(RoomWidget.ACCOUNT))
            val cells = root.cells()
            assertEquals(ids, cells.take(6).map { it.tap().getStringExtra(RoomWidget.ACCOUNT) })
            val machines = if (design == WidgetDesign.TILES) cells.drop(6) else root.entries()
            assertEquals(3, machines.size)
            for (machine in machines) assertEquals(DevicesActivity::class.java.name, machine.tap().component?.className)
            // Headline spells out the next three things today under its list.
            if (design == WidgetDesign.HEADLINE) {
                assertEquals(listOf("codex", "claude", "codex"), cells.drop(6).map { it.tap().getStringExtra(RoomWidget.ACCOUNT) })
                assertEquals("13:05, 1 Codex Personal reset credit expires", cells.last().contentDescription)
            }
            assertEquals(4, root.children(R.id.overview_pins).count { it.isClickable })
            val button = root.findViewById<View>(R.id.overview_refresh)
            assertEquals("Refresh", button.contentDescription)
            assertTrue(button.performClick())
            assertNull(shadowOf(app).nextStartedActivity)
            assertEquals(OverviewWidget::class.java.name,
                shadowOf(app).broadcastIntents.last { it.action == WidgetRefresh.OVERVIEW }.component?.className)
        }
    }

    @Test fun dialsShowWhatIsLeftAsARingAndTheSmallestSizeLinesThemUp() {
        use(WidgetDesign.DIALS)
        val strip = at(240, 180)
        val small = strip.cells()
        // Under a Codex logo, the two Codex accounts only need their second word.
        assertEquals(listOf("Personal", "Work", "Claude", "Grok", "Antigravity", "Higgsfield"), small.map { it.text(R.id.overview_name) })
        assertEquals(listOf("Out", "72%", "43%", "62%", "9%", "574 cr"), small.map { it.text(R.id.overview_first) })
        // An account that is out shows how much of its wait has passed. Credits have no share to draw.
        assertEquals(listOf(8400, 7200, 4300, 6200, 900, null), small.map { it.level(R.id.overview_fill) })
        assertEquals(listOf(3), small.indices.filter { small[it].shown(R.id.overview_back) })
        // The last line is what happens next and the machine that needs a look.
        val foot = strip.findViewById<View>(R.id.overview_foot)
        assertEquals("10:29 Codex Personal is back", foot.text(R.id.overview_name))
        assertEquals("ThinkPad RAM low", foot.text(R.id.overview_second))
        assertNotEquals(foot.color(R.id.overview_name), foot.color(R.id.overview_second))
        assertEquals("codex", foot.findViewById<View>(R.id.overview_name).tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals(DevicesActivity::class.java.name, foot.findViewById<View>(R.id.overview_second).tap().component?.className)
        val calm = at(240, 180, example(false), summary(false)).findViewById<View>(R.id.overview_foot)
        assertEquals("3 devices", calm.text(R.id.overview_name))
        assertEquals("", calm.text(R.id.overview_second))

        // With room, three to a line and each with its date. The one to use first says so.
        val full = at(360, 560).cells()
        assertEquals("Codex Personal", full[0].text(R.id.overview_name))
        assertEquals(listOf("Back 10:29", "Resets Jan 4", "Resets Jan 3", "", "Resets Jan 7", "Renews Jan 6"),
            full.map { it.text(R.id.overview_second) })
        assertEquals(listOf(3), full.indices.filter { full[it].shown(R.id.overview_tag) })
        assertEquals("Grok, 62% left. Resets Thu 14:20. Use first", full[3].contentDescription)
        assertEquals(full[0].color(R.id.overview_first), full[4].color(R.id.overview_first))
        assertNotEquals(full[0].color(R.id.overview_first), full[1].color(R.id.overview_first))
    }

    @Test fun fuelDrawsEachAccountAsABarAndAnEmptyOneWhileItIsOut() {
        use(WidgetDesign.FUEL)
        val mini = at(240, 180).cells()
        assertEquals(listOf("Personal", "Work", "Claude", "Grok", "Antigravity", "Higgsfield"), mini.map { it.text(R.id.overview_name) })
        assertEquals(listOf(null, 7200, 4300, 6200, 900, null), mini.map { it.level(R.id.overview_fill) })
        assertEquals(listOf(8400, null, null, null, null, null), mini.map { it.level(R.id.overview_wait) })
        val root = at(360, 560)
        val bars = root.cells()
        assertEquals(6, bars.size)
        assertEquals(listOf(null, 7200, 4300, 6200, 900, null), bars.map { it.level(R.id.overview_fill) })
        assertEquals(listOf("Back 10:29", "Resets Jan 4", "Resets Jan 3", "Resets Thu 14:20", "Resets Jan 7", "Renews Jan 6"),
            bars.map { it.text(R.id.overview_second) })
        assertEquals(listOf(3), bars.indices.filter { bars[it].shown(R.id.overview_tag) })
        // Machines keep their columns. Free memory and disk are short bars behind the numbers.
        val machines = root.entries()
        assertEquals(listOf("—", "71%", "12%"), machines.map { it.text(R.id.overview_extra) })
        assertEquals("2.5 / 32", machines[1].text(R.id.overview_first))
        assertEquals(listOf(3300, 800, 4400), machines.map { it.level(R.id.overview_fill) })
        assertEquals(listOf(3300, 2500, 3800), machines.map { it.level(R.id.overview_fill_second) })
        assertNotEquals(machines[0].color(R.id.overview_first), machines[1].color(R.id.overview_first))
    }

    @Test fun tilesMakeTheAccountToUseFirstTheOneSolidTile() {
        use(WidgetDesign.TILES)
        val hero = at(240, 180)
        assertEquals("Use first", hero.text(R.id.overview_caption))
        assertEquals(listOf("Grok", "62%", "Resets Thu 14:20", "AI · 09:41"), listOf(R.id.overview_verdict,
            R.id.overview_figure, R.id.overview_detail, R.id.overview_stamp).map { hero.text(it) })
        assertEquals("Use Grok first. Refills tomorrow, partly unused.", hero.findViewById<View>(R.id.overview_hero).contentDescription)
        assertEquals("grok", hero.findViewById<View>(R.id.overview_hero).tap().getStringExtra(RoomWidget.ACCOUNT))
        // The other accounts are small tiles, and the last one is the machine that is low.
        val minis = hero.cells()
        assertEquals(listOf("Personal", "Work", "Claude", "Antigravity", "Higgsfield", "ThinkPad"),
            minis.map { it.text(R.id.overview_name) })
        assertEquals("2.5 GiB RAM", minis.last().text(R.id.overview_first))
        assertEquals(DevicesActivity::class.java.name, minis.last().tap().component?.className)
        // A sentence with no news names no account, so the tile carries the sentence itself.
        val calm = at(240, 180, example(false), summary(false))
        assertEquals("Room Left", calm.text(R.id.overview_caption))
        assertEquals("Plenty of room", calm.text(R.id.overview_verdict))
        assertFalse(calm.shown(R.id.overview_figure))
        assertEquals("Nothing needs you.", calm.text(R.id.overview_detail))
        assertEquals("S24 Ultra", calm.cells().last().text(R.id.overview_name))

        val tiles = at(360, 560).cells()
        assertEquals(9, tiles.size)
        assertEquals(listOf("Back 10:29", "Jan 4", "Jan 3", "Use first", "Jan 7", "Renews Jan 6"),
            tiles.take(6).map { it.text(R.id.overview_second) })
        // Dark text on the solid tile, light text on the others.
        assertTrue(android.graphics.Color.red(tiles[3].color(R.id.overview_name)) < 60)
        assertTrue(android.graphics.Color.red(tiles[1].color(R.id.overview_name)) > 200)
        assertEquals(listOf(8400, 7200, 4300, 6200, 900, null), tiles.take(6).map { it.level(R.id.overview_fill) })
        assertEquals(listOf("—", "71%", "12%"), tiles.drop(6).map { it.text(R.id.overview_extra) })
        assertEquals(listOf("4", "2.5", "7"), tiles.drop(6).map { it.text(R.id.overview_first) })
        assertEquals(listOf(3300, 800, 4400), tiles.drop(6).map { it.level(R.id.overview_fill) })
        assertEquals("ThinkPad. CPU 71% busy. RAM free 2.5 / 32 GiB. Disk free 127 / 512 GiB", tiles[7].contentDescription)
    }

    @Test fun headlineSaysTheSentenceLargeAndTheRestAsSmallPrint() {
        use(WidgetDesign.HEADLINE)
        val small = at(240, 180)
        assertEquals("Use Grok first", small.text(R.id.overview_verdict))
        assertEquals("AI · 09:41", small.text(R.id.overview_stamp))
        // The sentence already names Grok, so the chips are the other five.
        assertEquals(listOf("Out", "72%", "43%", "9%", "574 cr"), small.cells().map { it.text(R.id.overview_first) })
        assertEquals("ThinkPad RAM low", small.findViewById<View>(R.id.overview_foot).text(R.id.overview_second))
        // No account to use first: all six, three to a line.
        val calm = at(240, 180, example(false), summary(false))
        assertEquals(6, calm.cells().size)
        assertEquals(listOf(3, 3), calm.rows().filter { it.id == R.id.overview_line }.map { (it as ViewGroup).childCount })
        val list = at(360, 330).cells()
        assertEquals(example().ai.map { it.name }, list.map { it.text(R.id.overview_name) })
        assertEquals(listOf("Out", "72%", "43%", "62%", "9%", "574 cr"), list.map { it.text(R.id.overview_first) })
        // The figure to use first is the sentence's color. One that is out or low is the warning's.
        assertEquals(small.color(R.id.overview_verdict), list[3].color(R.id.overview_first))
        assertEquals(list[0].color(R.id.overview_first), list[4].color(R.id.overview_first))
        assertNotEquals(list[0].color(R.id.overview_first), list[1].color(R.id.overview_first))
    }

    @Test fun aFewAccountsOnATallWidgetLeaveRoomRatherThanGrowWithoutEnd() {
        val one = example().let { it.copy(ai = it.ai.drop(1).take(1), devices = emptyList()) }
        val quiet = summary(false).copy(week = quietWeek)
        for (design in listOf(WidgetDesign.FUEL, WidgetDesign.TILES)) {
            use(design)
            val small = at(240, 180, one, quiet)
            small.draw(240, 180, "${design.name.lowercase()}-one")
            // One account needs no short form, even at the smallest size.
            assertEquals("Codex Work", small.cells().single().text(R.id.overview_name))
            val tall = at(360, 560, one, quiet)
            tall.draw(360, 560, "${design.name.lowercase()}-one")
            val cell = tall.cells().single()
            assertTrue("${cell.height}", cell.height <= small.cells().single().height * 2)
        }
    }

    @Test fun chosenDesignIsSavedAndRedrawsThePlacedWidget() {
        val launcher = shadowOf(AppWidgetManager.getInstance(app))
        val id = launcher.createWidgets(OverviewWidget::class.java, R.layout.overview_widget, 1).single()
        assertEquals(WidgetDesign.BOARD, Store.widgetAppearance(app).design)
        assertNotNull(launcher.getViewFor(id).findViewById(R.id.overview_card))
        Store.setWidgetAppearance(app, WidgetAppearance(WidgetMode.DARK, false, design = WidgetDesign.HEADLINE))
        assertEquals(WidgetAppearance(WidgetMode.DARK, false, design = WidgetDesign.HEADLINE), Store.widgetAppearance(app))
        assertNotNull(launcher.getViewFor(id).findViewById(R.id.overview_brand))
        assertNull(launcher.getViewFor(id).findViewById(R.id.overview_card))
        // A name this version does not know, such as one from a newer backup, is the default.
        app.getSharedPreferences("appearance", 0).edit().putString("widgetDesign", "CARDS").apply()
        assertEquals(WidgetDesign.BOARD, Store.widgetAppearance(app).design)
    }

    @Test fun bothThemesFitSixSubscriptionsAndThreeDevicesAndCompactViewKeepsBothSections() {
        for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            Store.setWidgetAppearance(app, WidgetAppearance(mode))
            for (alerts in listOf(true, false)) {
                val state = if (alerts) "alerts" else "quiet"
                val data = example(alerts)
                val sizes = sizes(data, summary(alerts))
                for ((w, h) in listOf(240 to 180, 320 to 360, 360 to 460)) {
                    val root = RoomWidget.forSize(sizes, w, h).apply(app, FrameLayout(app))
                    root.render(w, h, "$mode-$state")
                    val headers = root.rows().filter { it.id == R.id.overview_columns }
                    val rows = root.entries()
                    assertEquals(2, headers.size)
                    assertEquals(data.stamp, root.text(R.id.overview_stamp))
                    assertEquals(if (alerts) "Use Grok first" else "Plenty of room", root.text(R.id.overview_verdict))
                    if (w == 240) {
                        assertTrue(headers.all { it.text(R.id.overview_section).contains("+") })
                        assertEquals(3, rows.size)
                        assertEquals("S24 Ultra", rows.last().text(R.id.overview_name))
                        // The one machine shown is the phone, which reports no CPU. No column for it.
                        assertFalse(headers.last().shown(R.id.overview_extra_title))
                        assertFalse(rows.last().shown(R.id.overview_extra))
                        assertFalse(root.shown(R.id.overview_today))
                        assertFalse(root.shown(R.id.overview_week))
                    } else {
                        assertEquals(9, rows.size)
                        assertEquals(5, rows.count { it.findViewById<View>(R.id.overview_bar).visibility == View.VISIBLE })
                        assertEquals("574 cr", rows[5].text(R.id.overview_first))
                        assertEquals("Renews Jan 6", rows[5].text(R.id.overview_second))
                        assertEquals("84 / 256", rows[6].text(R.id.overview_second))
                        // Today needs something to happen. The week comes once there is room for it.
                        assertEquals(alerts, root.shown(R.id.overview_today))
                        assertEquals(h == 460, root.shown(R.id.overview_week))
                    }
                }
            }
        }
    }

    @Test fun sentenceRowsPinsAndDaysOpenWhatTheyNameAndOnlyRefreshStaysOnTheHomeScreen() {
        val root = layout(height = 460).apply(app, FrameLayout(app))
        assertEquals(MainActivity::class.java.name, root.tap().component?.className)
        assertEquals("grok", root.findViewById<View>(R.id.overview_verdict).tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals("grok", root.findViewById<View>(R.id.overview_note).tap().getStringExtra(RoomWidget.ACCOUNT))
        val entries = root.entries()
        assertEquals("codex", entries[0].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals("codex-work", entries[1].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals(HIGGSFIELD, entries[5].tap().getStringExtra(RoomWidget.ACCOUNT))
        assertEquals(DevicesActivity::class.java.name, entries.last().tap().component?.className)
        val pins = root.children(R.id.overview_pins).filter { it.isClickable }
        assertEquals(listOf("codex", "claude", "codex", "antigravity"), pins.map { it.tap().getStringExtra(RoomWidget.ACCOUNT) })
        val days = root.children(R.id.overview_days)
        assertEquals(8, days.size)
        assertEquals(listOf("grok", "claude", "antigravity", "codex", HIGGSFIELD),
            days.filter { it.isClickable }.map { it.tap().getStringExtra(RoomWidget.ACCOUNT) })
        val button = root.findViewById<View>(R.id.overview_refresh)
        assertEquals("Refresh", button.contentDescription)
        assertTrue(button.performClick())
        assertNull(shadowOf(app).nextStartedActivity)
        val check = shadowOf(app).broadcastIntents.last { it.action == WidgetRefresh.OVERVIEW }
        assertEquals(OverviewWidget::class.java.name, check.component?.className)
        assertFalse(app.packageManager.getReceiverInfo(check.component!!, 0).exported)
        // A sentence about a machine leads to Devices.
        val machine = summary().copy(verdict = Verdict("ThinkPad is low on memory", "The rest has room.",
            "low on memory", Tone.WARN, "one", true))
        val low = layout(glance = machine).apply(app, FrameLayout(app))
        assertEquals(DevicesActivity::class.java.name,
            low.findViewById<View>(R.id.overview_verdict).tap().component?.className)
    }

    @Test fun sentenceTakesTheColorOfItsNewsAndTheRowItNamesStandsOut() {
        Store.setWidgetAppearance(app, WidgetAppearance(WidgetMode.DARK))
        val root = layout().apply(app, FrameLayout(app))
        val rows = root.entries()
        val mint = rows[0].color(R.id.overview_second)
        assertEquals(mint, root.color(R.id.overview_verdict))
        assertEquals("Refills tomorrow, partly unused.", root.text(R.id.overview_detail))
        // Out, and back within the hour: the wait is the one green thing in the row.
        assertEquals("Out", rows[0].text(R.id.overview_first))
        assertEquals("10:29", rows[0].text(R.id.overview_second))
        assertEquals("Codex Personal, out. Back 10:29", rows[0].contentDescription)
        assertNotEquals(mint, rows[1].color(R.id.overview_second))
        assertEquals(rows[0].color(R.id.overview_first), rows[4].color(R.id.overview_first))
        assertNotEquals(rows[0].color(R.id.overview_first), rows[1].color(R.id.overview_first))
        assertEquals("Grok, 62% left. Resets Thu 14:20. Use first", rows[3].contentDescription)
        assertEquals(listOf(3), rows.indices.filter { rows[it].lit() })
        // The sentence sits on a card with the logo of the account it names.
        assertEquals(R.drawable.logo_grok, shadowOf(root.findViewById<ImageView>(R.id.overview_mark).drawable).createdFromResId)
        val critical = rows[0].color(R.id.overview_first)
        fun title(verdict: Verdict) = layout(glance = summary().copy(verdict = verdict)).apply(app, FrameLayout(app))
            .color(R.id.overview_verdict)
        assertEquals(critical, title(Verdict("Codex Personal is back at 10:29", "", "10:29", Tone.BAD, "codex")))
        assertEquals(rows[7].color(R.id.overview_first),
            title(Verdict("ThinkPad is low on memory", "", "low on memory", Tone.WARN, "one", true)))
        assertEquals(rows[1].color(R.id.overview_name), title(Verdict("Plenty of room", "Nothing needs you.")))
    }

    @Test fun cpuGetsAColumnOnlyWhenAMachineReportsIt() {
        val root = layout().apply(app, FrameLayout(app))
        val header = root.rows().last { it.id == R.id.overview_columns }
        assertEquals(listOf("Devices · GiB free", "CPU", "RAM", "Disk"), listOf(R.id.overview_section,
            R.id.overview_extra_title, R.id.overview_first_title, R.id.overview_second_title).map { header.text(it) })
        val rows = root.entries()
        assertEquals(listOf("—", "71%", "12%"), rows.takeLast(3).map { it.text(R.id.overview_extra) })
        assertTrue(rows.takeLast(3).all { it.shown(R.id.overview_extra) })
        assertTrue(rows.take(6).none { it.shown(R.id.overview_extra) })
        assertEquals("ThinkPad. CPU 71% busy. RAM free 2.5 / 32 GiB. Disk free 127 / 512 GiB", rows[7].contentDescription)
        val busy = example().let { it.copy(devices = it.devices.map { d -> d.copy(cpu = d.cpu?.let { 96 }) }) }
        val hot = layout(busy).apply(app, FrameLayout(app)).entries()
        assertEquals(hot[7].color(R.id.overview_first), hot[7].color(R.id.overview_extra))
        assertNotEquals(hot[6].color(R.id.overview_first), hot[7].color(R.id.overview_extra))
        // Phones and older servers send none. The two columns keep their full names.
        val plain = example().let { it.copy(devices = it.devices.map { d -> d.copy(cpu = null) }) }
        val old = layout(plain).apply(app, FrameLayout(app))
        val columns = old.rows().last { it.id == R.id.overview_columns }
        assertFalse(columns.shown(R.id.overview_extra_title))
        assertEquals(listOf("Devices · GiB", "RAM free", "Disk free"), listOf(R.id.overview_section,
            R.id.overview_first_title, R.id.overview_second_title).map { columns.text(it) })
        assertTrue(old.entries().none { it.shown(R.id.overview_extra) })
    }

    @Test fun rowsComeFirstThenTodayThenTheWeek() {
        val heights = sizes().keys.map { it.height.toInt() }
        assertEquals(heights.sorted(), heights)
        fun at(height: Int) = layout(height = height).apply(app, FrameLayout(app))
        val all = heights[heights.size - 3]
        assertEquals(9, at(all).entries().size)
        assertFalse(at(all).shown(R.id.overview_today))
        assertTrue(at(heights[heights.size - 2]).shown(R.id.overview_today))
        assertFalse(at(heights[heights.size - 2]).shown(R.id.overview_week))
        val full = at(heights.last())
        assertTrue(full.shown(R.id.overview_today) && full.shown(R.id.overview_week))
        assertEquals(9, full.entries().size)
        assertTrue(full.text(R.id.overview_today_next).startsWith("10:29 Codex Personal is back  ·  12:15 Claude 5-hour refills  ·  "))
        assertEquals("Tomorrow  ·  Grok refills", full.text(R.id.overview_week_next))
        // Twelve places, soonest on the left. Two events in one hour sit side by side.
        val pins = full.children(R.id.overview_pins)
        assertEquals(12, pins.size)
        assertEquals(listOf(1, 3, 4, 7), pins.indices.filter { pins[it].isClickable })
        assertEquals("13:05, 1 Codex Personal reset credit expires", pins[4].contentDescription)
        val days = full.children(R.id.overview_days)
        assertEquals("Today", days[0].text(R.id.overview_day_name))
        assertEquals(today.dayOfMonth.toString(), days[0].text(R.id.overview_day_number))
        assertTrue(days[0].shown(R.id.overview_day_none))
        assertTrue(days[3].shown(R.id.overview_day_first) && days[3].shown(R.id.overview_day_second))
        assertFalse(days[1].shown(R.id.overview_day_second))
        // The day a plan ends is the one that stands out.
        assertNotEquals(days[4].color(R.id.overview_day_number), days[5].color(R.id.overview_day_number))
        assertEquals("Fri 1, Antigravity refills".substringAfter(", "), days[4].contentDescription.toString().substringAfter(", "))
        // Few rows leave room for both at the smallest size.
        val small = example().let { it.copy(ai = it.ai.take(1), devices = emptyList()) }
        val least = layout(small, summary(), 240, 180).apply(app, FrameLayout(app))
        assertEquals(1, least.entries().size)
        assertTrue(least.shown(R.id.overview_today))
        least.render(240, 180, "one-account")
    }

    @Test fun reapplyRemovesWhatPassedAndReclaimsSpaceWithoutLosingSavedStatus() {
        val root = layout(height = 460).apply(app, FrameLayout(app))
        assertEquals(9, root.entries().size)
        assertTrue(root.shown(R.id.overview_today) && root.shown(R.id.overview_week))
        assertEquals(1, root.entries().count { it.lit() })
        val saved = example(false).devices[1].copy(state = "Saved", cpu = null)
        val quiet = example(false).copy(devices = listOf(saved))
        val calm = summary(false).copy(week = quietWeek)
        layout(quiet, calm, 240, 180).reapply(app, root)
        assertFalse(root.shown(R.id.overview_today))
        assertFalse(root.shown(R.id.overview_week))
        assertEquals("Plenty of room", root.text(R.id.overview_verdict))
        assertEquals(3, root.entries().size)
        assertTrue(root.entries().none { it.lit() })
        val row = root.entries().last()
        assertEquals("Saved", row.text(R.id.overview_state))
        assertFalse(row.shown(R.id.overview_extra))
        assertEquals(row.color(R.id.overview_state), row.color(R.id.overview_first))
        val nothing = Glance(Verdict("Refresh to see your room", "Subscriptions and devices, in one look."),
            null, 0, null, emptyList(), quietWeek)
        layout(Overview(emptyList(), emptyList()), nothing).reapply(app, root)
        assertTrue(root.rows().isEmpty())
        assertTrue(root.shown(R.id.overview_empty))
        assertEquals("Refresh to see your room", root.text(R.id.overview_verdict))
    }

    @Test fun launcherAlternativesStayBoundedWithManyAccountsAndDevices() {
        val data = example()
        val many = data.copy(
            ai = List(20) { data.ai.first().copy(id = "codex-$it") },
            devices = List(20) { data.devices[1].copy(id = "peer-$it") }
        )
        val crowded = summary().copy(today = List(20) { summary().today[it % 4].copy(at = now + (it + 1) * 20 * MINUTE) })
        for (design in WidgetDesign.entries) for (mode in listOf(WidgetMode.SYSTEM, WidgetMode.DARK)) {
            use(design, mode)
            for (snapshot in listOf(many, Overview(emptyList(), many.devices))) {
                val sizes = sizes(snapshot, crowded)
                assertTrue(sizes.size <= 16)
                val parcel = Parcel.obtain()
                try {
                    RemoteViews(sizes).writeToParcel(parcel, 0)
                    assertTrue("$design parcel is ${parcel.dataSize()} bytes", parcel.dataSize() < 512 * 1024)
                } finally {
                    parcel.recycle()
                }
                // More events than places still draws twelve, and the text names them in order.
                val tallest = sizes.maxByOrNull { it.key.height }!!.value.apply(app, FrameLayout(app))
                assertEquals(12, tallest.children(R.id.overview_pins).count { it.isClickable })
                val kind = if (snapshot.ai.isEmpty()) "devices" else "crowded"
                tallest.draw(360, sizes.keys.maxOf { it.height.toInt() }, "${design.name.lowercase()}-$kind")
                // With no accounts the devices move up under the sentence. Spare room never comes first.
                if (snapshot.ai.isEmpty() && design != WidgetDesign.BOARD) assertTrue("$design", tallest.rows().first().id != View.NO_ID)
                // What a design has no place for is counted, never dropped without a word.
                if (snapshot.ai.isNotEmpty()) assertTrue("$design", tallest.all().filterIsInstance<TextView>()
                    .any { it.visibility == View.VISIBLE && Regex("(AI )?\\+\\d+").matches(it.text) })
            }
        }
    }

    @Test fun providerDrawsTheSameSentenceAsTheAppInClockTimes() {
        val host = syntheticHost()
        Store.connect(app, host)
        val current = System.currentTimeMillis()
        val reset = current + 40 * MINUTE
        Store.finish(app, host, mapOf("codex" to org.json.JSONObject("""{"checkedAt":$current,"availability":"ready",
            "limits":[{"id":"session","label":"5-hour","left":62,"scope":"account","resetAt":$reset,"startAt":${reset - 300 * MINUTE}}]}""")), null)
        val readings = Store.load(app)
        val data = app.overview(current, readings, widget = true)
        val widget = app.glance(current, readings, data, widget = true)
        val phone = app.glance(current, readings, app.overview(current, readings))
        // A widget may be redrawn late, so it names the time. The app counts down.
        assertEquals("Codex resets at ${app.clock(reset, true)}, 62% unused", widget.verdict.title)
        assertEquals("Codex resets in 40m, 62% unused", phone.verdict.title)
        val root = RoomWidget.forSize(OverviewWidgetLayout(app, data, widget, current).layouts(), 320, 360)
            .apply(app, FrameLayout(app))
        assertEquals(widget.verdict.title, root.text(R.id.overview_verdict))
        assertEquals(1, root.children(R.id.overview_pins).count { it.isClickable })
        // Twenty minutes on, the reading is a saved one and the sentence stops speaking for the present.
        val later = current + 20 * MINUTE
        val old = app.overview(later, readings, widget = true)
        val aged = app.glance(later, readings, old, widget = true)
        assertEquals("Saved readings", aged.verdict.title)
        assertEquals("Refresh for a current look. Next: Codex 5-hour refills, ${app.clock(reset, true)}.", aged.verdict.detail)
        assertNull(aged.ready)
    }
}
