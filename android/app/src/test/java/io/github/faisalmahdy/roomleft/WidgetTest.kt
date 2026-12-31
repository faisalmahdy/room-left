package io.github.faisalmahdy.roomleft

import android.app.Activity
import android.app.Application
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Rect
import android.util.SizeF
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.RadioButton
import android.widget.RemoteViews
import android.widget.Switch
import android.widget.TextView
import java.io.File
import java.util.Calendar
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w360dp-h780dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class WidgetTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val now = Calendar.getInstance().apply {
        set(Calendar.HOUR_OF_DAY, 9)
        set(Calendar.MINUTE, 41)
    }.timeInMillis

    private val readings = providers.entries.mapIndexed { i, (id, name) ->
        val quota = Quota(listOf("Weekly · All models", "5-hour", "Billing period", "Gemini Pro")[i],
            listOf(72, 46, 18, 91)[i], now + listOf(89, 192, 3 * 24 * 60, 240)[i] * MINUTE,
            accountWeek = id == "claude")
        Reading(id, name, now, listOf(quota), "PRIVATE", 4, null, availability = "ready")
    }

    private fun render(sizes: Map<SizeF, RemoteViews>, width: Int, height: Int, name: String? = null): View {
        val root = RoomWidget.forSize(sizes, width, height).apply(app, FrameLayout(app))
        return measureAndDraw(root, width, height, name)
    }

    private fun measureAndDraw(root: View, width: Int, height: Int, name: String?): View {
        val w = app.dp(width)
        val h = app.dp(height)
        root.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY))
        root.layout(0, 0, w, h)
        if (name != null) {
            val output = File("build/reports/phone/widget-$name.png")
            output.parentFile?.mkdirs()
            val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            root.draw(Canvas(bitmap))
            output.outputStream().use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
            bitmap.recycle()
        }
        return root
    }

    private fun View.children(): List<View> = when {
        visibility != View.VISIBLE -> emptyList()
        this is ViewGroup -> (0 until childCount).flatMap { getChildAt(it).children() }
        else -> listOf(this)
    }

    @Test fun aiWidgetRefreshStaysOnTheLauncherAndLeavesAccountsTappable() {
        val actions = setOf(R.id.widget_refresh, R.id.widget_side_refresh)
        val offline = render(RoomWidget.layouts(app, emptyList(), now), 180, 56)
        assertFalse(offline.children().any { it.id in actions })
        Store.connect(app, syntheticHost())
        fun refresh(view: View) {
            val broadcasts = shadowOf(app).broadcastIntents.size
            assertTrue(view.performClick())
            assertNull(shadowOf(app).nextStartedActivity)
            val sent = shadowOf(app).broadcastIntents.drop(broadcasts).single { it.action == WidgetRefresh.QUOTAS }
            assertEquals(RoomWidget::class.java.name, sent.component?.className)
        }
        val empty = render(RoomWidget.layouts(app, emptyList(), now), 320, 120)
        refresh(empty.findViewById(R.id.widget_empty))
        val preview = RoomWidget.stylePreview(app)(WidgetAppearance()).apply(app, FrameLayout(app))
        assertFalse(preview.children().single { it.id in actions }.performClick())
        saveCredits()
        val accounts = readings.flatMap { listOf(it, it.copy(id = "${it.id}-work", accountNumber = 2)) }
        val layouts = RoomWidget.layouts(app, accounts, now)
        for ((size, views) in layouts) {
            val root = measureAndDraw(views.apply(app, FrameLayout(app)), size.width.toInt(), size.height.toInt(),
                "quota-refresh-${size.width.toInt()}-${size.height.toInt()}") as ViewGroup
            val children = root.children()
            val action = children.single { it.id in actions }
            assertEquals("Refresh AI subscriptions", action.contentDescription)
            assertTrue(action.width >= app.dp(38) && action.height >= app.dp(38))
            assertNotNull((action as ImageView).drawable)
            refresh(action)
            fun bounds(view: View) = Rect(0, 0, view.width, view.height).also {
                root.offsetDescendantRectToMyCoords(view, it)
            }
            val button = bounds(action)
            assertTrue(Rect(0, 0, root.width, root.height).contains(button))
            val logos = children.filter { it.id == R.id.widget_logo }
            assertEquals(9, logos.size)
            for ((index, logo) in logos.withIndex()) {
                val entry = logo.parent as View
                assertFalse("Refresh overlaps account #$index at $size", Rect.intersects(button, bounds(entry)))
                assertTrue(entry.performClick())
                assertEquals(accounts.getOrNull(index)?.id ?: HIGGSFIELD,
                    shadowOf(app).nextStartedActivity.getStringExtra(RoomWidget.ACCOUNT))
            }
        }
    }

    @Test fun overviewAloneKeepsTheLastCheckAndRespondsToAppearanceAndDisconnect() {
        val host = syntheticHost()
        Store.connect(app, host)
        val manager = AppWidgetManager.getInstance(app)
        val launcher = shadowOf(manager)
        val id = launcher.createWidgets(OverviewWidget::class.java, R.layout.overview_widget, 1).single()
        assertFalse(PhoneWidget.pinned(app))
        val sample = syntheticPhone().copy(at = System.currentTimeMillis())
        PhoneWidget.record(app, sample)
        PhoneWidget().onDisabled(app)
        assertEquals(sample, PhoneWidget.saved(app))
        assertTrue(launcher.getViewFor(id).findViewById<TextView>(R.id.overview_verdict).text.isNotEmpty())
        WidgetDevices.select(app, host, decodeDevices(FEED), android.os.SystemClock.elapsedRealtime(), listOf("pc"))
        Store.setWidgetAppearance(app, Store.widgetAppearance(app))
        fun names() = launcher.getViewFor(id).children().filterIsInstance<TextView>().map { it.text.toString() }
        assertTrue("studio" in names())
        Store.connect(app, "")
        assertFalse("studio" in names())
        assertEquals(0L, Store.synced(app))
        OverviewWidget().onDisabled(app)
        assertNull(PhoneWidget.saved(app))
    }

    @Test fun phoneWidgetStaysLocalAndOnlyReplaysTheLastCheck() {
        val sample = DeviceSample(now, Capacity(12L shl 30, 3L shl 30),
            listOf(Disk("Internal", "Storage", Capacity(256L shl 30, 32L shl 30, 36L shl 30), false)))
        PhoneWidget.record(app, sample)
        assertNull(PhoneWidget.saved(app))
        val manager = AppWidgetManager.getInstance(app)
        val launcher = shadowOf(manager)
        val ids = launcher.createWidgets(PhoneWidget::class.java, R.layout.phone_widget, 2)
        assertNull(PhoneWidget.saved(app))
        val empty = launcher.getViewFor(ids.first())
        assertEquals("Check now", empty.findViewById<TextView>(R.id.phone_check).text)
        assertEquals(View.GONE, empty.findViewById<View>(R.id.widget_subtitle).visibility)
        empty.performClick()
        assertEquals(DevicesActivity::class.java.name, shadowOf(app).nextStartedActivity.component?.className)
        empty.findViewById<View>(R.id.phone_check).performClick()
        val check = shadowOf(app).broadcastIntents.last { it.component?.className == PhoneWidget::class.java.name }
        PhoneWidget().onReceive(app, check)
        assertNotNull(PhoneWidget.saved(app))
        assertEquals(0L, Store.synced(app))
        PhoneWidget.record(app, sample)
        PhoneWidget().onUpdate(app, manager, ids)
        assertEquals(sample, PhoneWidget.saved(app))
        for (id in ids) {
            val root = launcher.getViewFor(id)
            assertEquals("RAM free · 25%", root.findViewById<TextView>(R.id.phone_ram_label).text)
            assertEquals("3.0 / 12 GiB", root.findViewById<TextView>(R.id.phone_ram_value).text.toString())
            assertEquals("32.0 / 256 GiB", root.findViewById<TextView>(R.id.phone_disk_value).text.toString())
            assertTrue(root.findViewById<TextView>(R.id.widget_subtitle).text.toString().contains("9:41"))
        }
        for (mode in listOf(WidgetMode.LIGHT, WidgetMode.DARK)) {
            Store.setWidgetAppearance(app, WidgetAppearance(mode))
            assertEquals(sample, PhoneWidget.saved(app))
            val root = launcher.getViewFor(ids.first())
            assertEquals(mode == WidgetMode.DARK, Color.red(backgroundColor(root)) < 100)
            for (w in listOf(180, 300)) {
                measureAndDraw(root, w, 110, "phone-${mode.name}-$w")
                assertTrue(root.children().filterIsInstance<TextView>().all { it.layout.getEllipsisCount(0) == 0 })
            }
        }
        PhoneWidget().onDisabled(app)
        assertNull(PhoneWidget.saved(app))
    }

    @Test fun devicesWidgetFitsTheSmallestAndTallLaunchersInBothThemes() {
        val gib = 1L shl 30
        val at = Calendar.getInstance().apply {
            clear()
            set(2026, Calendar.JULY, 12, 9, 41)
        }.timeInMillis
        val phone = DeviceSample(at, Capacity(12*gib, 4*gib),
            listOf(Disk("Internal", "Storage", Capacity(256*gib, 84*gib), false)))
        val peers = listOf(
            WidgetPeer("pc", "studio-laptop", true, at, Capacity(32*gib, 12*gib),
                Disk("C:", "NTFS", Capacity(512*gib, 127*gib), false)),
            WidgetPeer("server", "workshop", true, at, Capacity(16*gib, 7*gib),
                Disk("/", "ext4", Capacity(256*gib, 25*gib), false)),
            WidgetPeer("backup", "travel-mac", false, at - MINUTE, Capacity(24*gib, 16*gib), null),
            WidgetPeer("tablet", "drawing-tablet"))
        val host = syntheticHost()
        Store.connect(app, host)
        assertTrue(DeviceStyles.save(app, "pc", host, DeviceStyle("Studio", "laptop", "blue")))
        assertTrue(DeviceStyles.save(app, "server", host, DeviceStyle("Vault", "server", "violet")))
        assertTrue(DeviceStyles.save(app, "backup", host, DeviceStyle("Travel", "work", "graphite")))
        for (mode in listOf(WidgetMode.DARK, WidgetMode.LIGHT)) {
            Store.setWidgetAppearance(app, WidgetAppearance(mode))
            val views = DeviceWidgetLayout(app, phone, peers, -512L shl 20, gib, now = at).layouts(42)
            assertTrue(views.size <= 16)
            for ((dimensions, view) in views) {
                val w = if (dimensions.width < 258) 180 else 300
                val h = dimensions.height.toInt()
                val root = measureAndDraw(view.apply(app, FrameLayout(app)), w, h, "devices-$mode-$w-$h")
                val rows = root.findViewById<ViewGroup>(R.id.phone_peers)
                assertTrue("$w x $h clips its last row", rows.bottom <= root.height)
                assertEquals(when { h >= 226 -> 3; h >= 182 -> 2; else -> 1 }, rows.childCount)
                val name = rows.getChildAt(0).findViewById<TextView>(R.id.peer_name)
                assertEquals("Studio", name.text)
                assertEquals("Studio, studio-laptop", name.contentDescription)
                assertEquals(0, name.layout.getEllipsisCount(0))
                assertNotNull(rows.getChildAt(0).findViewById<ImageView>(R.id.peer_icon).drawable)
                assertEquals(View.VISIBLE, root.findViewById<View>(R.id.phone_next).visibility)
                if (h > 110) {
                    for (id in listOf(R.id.peer_ram_label, R.id.peer_disk_label)) {
                        val label = rows.getChildAt(0).findViewById<TextView>(id)
                        assertTrue(label.text.endsWith("%"))
                        assertEquals("$w x $h clips ${label.text}", label.text.length, label.layout.getLineEnd(0))
                    }
                }
                assertEquals("This phone", root.findViewById<TextView>(R.id.widget_title).text)
                if (h == 246) {
                    assertEquals("512 MiB less", root.findViewById<TextView>(R.id.phone_ram_detail).text)
                    assertEquals("1.0 GiB more", root.findViewById<TextView>(R.id.phone_disk_detail).text)
                    assertEquals("Offline", rows.getChildAt(2).findViewById<TextView>(R.id.peer_stamp).text)
                }
            }
        }
    }

    @Test fun widgetReappliesAndResetsStylesWithoutChangingTheSelectedDevice() {
        val host = syntheticHost()
        Store.connect(app, host)
        Store.setWidgetAppearance(app, WidgetAppearance(WidgetMode.LIGHT))
        WidgetDevices.select(app, host, decodeDevices(FEED), android.os.SystemClock.elapsedRealtime(), listOf("server"))
        val original = WidgetDevices.selected(app)
        assertEquals("server", original.single().id)
        assertEquals("home", original.single().name)
        fun layout() = RoomWidget.forSize(DeviceWidgetLayout(app, syntheticPhone(),
            WidgetDevices.selected(app)).layouts(42), 300, 158)
        val root = measureAndDraw(layout().apply(app, FrameLayout(app)), 300, 158, null)
        fun icon(id: Int): Bitmap {
            val view = root.findViewById<ImageView>(id)
            val bitmap = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
            view.draw(Canvas(bitmap))
            return bitmap
        }
        fun refresh() {
            layout().reapply(app, root)
            measureAndDraw(root, 300, 158, null)
        }
        val tide = icon(R.id.phone_tide)
        val automatic = icon(R.id.peer_icon)
        val alias = "Studio workstation in the attic"
        assertTrue(DeviceStyles.save(app, null, null, DeviceStyle("Pocket", "phone", "green")))
        assertTrue(DeviceStyles.save(app, "server", host, DeviceStyle(alias, "tower", "rose")))
        refresh()
        assertEquals("Pocket", root.findViewById<TextView>(R.id.widget_title).text)
        assertEquals("Pocket, This phone", root.findViewById<TextView>(R.id.widget_title).contentDescription)
        val name = root.findViewById<TextView>(R.id.peer_name)
        assertEquals(alias, name.text)
        assertEquals("$alias, home", name.contentDescription)
        assertTrue(name.layout.getEllipsisCount(0) > 0)
        assertFalse(tide.sameAs(icon(R.id.phone_tide)))
        assertFalse(automatic.sameAs(icon(R.id.peer_icon)))
        assertEquals(original, WidgetDevices.selected(app))
        assertTrue(DeviceStyles.save(app, null, null, DeviceStyle()))
        assertTrue(DeviceStyles.save(app, "server", host, DeviceStyle()))
        refresh()
        assertEquals("This phone", root.findViewById<TextView>(R.id.widget_title).text)
        assertEquals("home", root.findViewById<TextView>(R.id.peer_name).text)
        assertEquals("home", root.findViewById<TextView>(R.id.peer_name).contentDescription)
        assertTrue(tide.sameAs(icon(R.id.phone_tide)))
        assertTrue(automatic.sameAs(icon(R.id.peer_icon)))
        assertEquals(original, WidgetDevices.selected(app))
    }

    @Test fun devicePagingIsLocalToEachWidgetAndPhoneDoesNotMove() {
        val manager = AppWidgetManager.getInstance(app)
        val ids = shadowOf(manager).createWidgets(PhoneWidget::class.java, R.layout.phone_widget, 2)
        val host = syntheticHost()
        Store.connect(app, host)
        val choices = listOf("server", "pc", "mac", "offline")
        WidgetDevices.select(app, host, decodeDevices(FEED), android.os.SystemClock.elapsedRealtime(), choices)
        val phone = syntheticPhone()
        PhoneWidget.record(app, phone)
        fun page(index: Int) = render(DeviceWidgetLayout(app, phone, WidgetDevices.selected(app))
            .layouts(ids[index]), 300, 202)
        val first = page(0)
        first.findViewById<View>(R.id.phone_next).performClick()
        val turn = shadowOf(app).broadcastIntents.last { it.action == PhoneWidget.NEXT }
        PhoneWidget().onReceive(app, turn)
        assertEquals("laptop", page(0).findViewById<TextView>(R.id.peer_name).text)
        assertEquals("home", page(1).findViewById<TextView>(R.id.peer_name).text)
        assertEquals(phone, PhoneWidget.saved(app))
        assertEquals(0L, Store.synced(app))
        PhoneWidget().onReceive(app, turn)
        assertEquals("home", page(0).findViewById<TextView>(R.id.peer_name).text)
        PhoneWidget().onDisabled(app)
        assertTrue(WidgetDevices.selected(app).all { it.at == null })
    }

    @Test fun responsiveLayoutsFitAndKeepOrder() {
        val views = RoomWidget.layouts(app, readings, now)
        val square = render(views, 180, 168, "square")
        assertEquals(2, square.findViewById<ViewGroup>(R.id.widget_rows).childCount)
        assertEquals(4, square.children().count { it.id == R.id.widget_logo })
        val profiles = listOf(Triple(320, 64, "strip"), Triple(320, 120, "compact"),
            Triple(320, 162, "named"), Triple(320, 256, "details"))
        for ((w, h, name) in profiles) {
            val root = render(views, w, h, name)
            val children = root.children()
            assertEquals(4, children.count { it.id == R.id.widget_logo })
            val labels = children.filterIsInstance<TextView>()
            assertEquals(listOf("72%", "46%", "18%", "91%"),
                labels.filter { it.id == R.id.widget_value }.map { it.text.toString() })
            assertFalse(labels.any { it.text.contains("PRIVATE") })
            assertEquals(if (h >= 144) providers.values.toList() else emptyList(),
                labels.filter { it.id == R.id.widget_provider }.map { it.text.toString() })
            assertEquals(if (h > 200) 4 else 0, labels.count { it.id == R.id.widget_reset })
            assertEquals(if (h < 100) 0 else 1, labels.count { it.id == R.id.widget_subtitle })
            if (h >= 100) assertTrue(labels.single { it.id == R.id.widget_subtitle }.text.contains("9:41"))
            assertTrue(labels.none { it.layout.getEllipsisCount(0) > 0 })
        }
    }

    private fun backgroundColor(view: View): Int {
        val bitmap = Bitmap.createBitmap(100, 100, Bitmap.Config.ARGB_8888)
        view.background.setBounds(0, 0, 100, 100)
        view.background.draw(Canvas(bitmap))
        return bitmap.getPixel(50, 50).also { bitmap.recycle() }
    }

    @Test fun glassAndSolidUseTheChosenThemeEvenAfterPhoneChangesMode() {
        Store.connect(app, syntheticHost())
        val system = RoomWidget.layouts(app, readings, now)
        assertEquals(WidgetAppearance(), Store.widgetAppearance(app))
        try {
            for (dark in listOf(false, true)) {
                RuntimeEnvironment.setQualifiers(if (dark) "+night" else "+notnight")
                val following = render(system, 320, 120)
                assertEquals(dark, Color.red(backgroundColor(following)) < 100)
                assertEquals(dark, Color.red(following.findViewById<TextView>(R.id.widget_value).currentTextColor) > 150)
                val opposite = if (dark) WidgetMode.LIGHT else WidgetMode.DARK
                val name = opposite.name.lowercase()
                for (glass in listOf(true, false)) {
                    val style = WidgetAppearance(opposite, glass)
                    Store.setWidgetAppearance(app, style)
                    assertEquals(style, Store.widgetAppearance(app))
                    val sizes = RoomWidget.layouts(app, readings, now)
                    val view = render(sizes, 320, 120, if (glass) name else "$name-solid")
                    assertNotNull(view.findViewById<ImageView>(R.id.widget_refresh).drawable)
                    val bg = backgroundColor(view)
                    assertEquals(!dark, Color.red(bg) < 100)
                    if (glass) assertTrue(Color.alpha(bg) in 160..235) else assertEquals(255, Color.alpha(bg))
                    val details = render(sizes, 320, 256, if (glass) "$name-details" else null)
                    for (label in details.children().filterIsInstance<TextView>()) {
                        assertEquals(label.text.toString(), !dark, Color.red(label.currentTextColor) > 160)
                    }
                }
                assertTrue(Store.claudeWeekly(app))
            }
        } finally {
            RuntimeEnvironment.setQualifiers("+notnight")
        }
    }

    @Test fun widgetEditorPreviewsWithoutWritingUntilApply() {
        val data = app.getSharedPreferences("roomleft", 0).edit()
        val nowMs = System.currentTimeMillis()
        data.putString("host", "sample.example.ts.net")
        for (reading in readings) {
            val value = reading.limits.single().left
            data.putString(reading.id, """{"checkedAt":$nowMs,"limits":[
                {"label":"Weekly","scope":"account","kind":"weekly","left":$value}]}""")
        }
        data.apply()
        val controller = Robolectric.buildActivity(WidgetStyleActivity::class.java).setup()
        fun form() = controller.get().findViewById<ViewGroup>(android.R.id.content).getChildAt(0)
        fun select(label: String) = form().children().filterIsInstance<TextView>()
            .single { it.text == label }.performClick()
        fun snapshot(name: String) = measureAndDraw(form(), 328, 500, name)
        assertTrue(form().children().filterIsInstance<RadioButton>().single { it.isChecked }.text == "System")
        select("Dark")
        snapshot("editor-dark")
        // Opened from the app, the sample is the Overview widget with the saved readings.
        assertTrue(Color.red(form().findViewById<TextView>(R.id.overview_name).currentTextColor) > 200)
        select("Light")
        snapshot("editor-light")
        assertTrue(Color.red(form().findViewById<TextView>(R.id.overview_name).currentTextColor) < 100)
        form().children().filterIsInstance<Switch>().single().performClick()
        assertEquals(WidgetAppearance(), Store.widgetAppearance(app))
        controller.recreate()
        assertFalse(form().children().filterIsInstance<Switch>().single().isChecked)
        select("Apply to all widgets")
        assertEquals(WidgetAppearance(WidgetMode.LIGHT, false), Store.widgetAppearance(app))
        assertEquals("sample.example.ts.net", Store.host(app))
        assertEquals(4, Store.load(app).size)
        controller.pause().stop().destroy()
    }

    @Test fun widgetEditorPreviewsADesignAndSavesItOnApply() {
        val controller = Robolectric.buildActivity(WidgetStyleActivity::class.java).setup()
        fun form() = controller.get().findViewById<ViewGroup>(android.R.id.content).getChildAt(0)
        fun select(label: String) = form().children().filterIsInstance<TextView>()
            .single { it.text == label }.performClick()
        val names = WidgetDesign.entries.map { app.getString(it.label) }
        fun chosen() = form().children().filterIsInstance<TextView>()
            .filter { it.isSelected && it.text.toString() in names }.map { it.text.toString() }
        assertEquals(listOf("Board", "Dials", "Fuel", "Tiles", "Headline"), names)
        assertEquals(listOf("Board"), chosen())
        // A phone with no readings yet shows an example, so every design has something to draw.
        assertEquals("Use Grok first", form().findViewById<TextView>(R.id.overview_verdict).text.toString())
        assertNotNull(form().findViewById(R.id.overview_card))
        for (name in names.drop(1)) {
            select(name)
            assertEquals(listOf(name), chosen())
            measureAndDraw(form(), 328, 620, "editor-${name.lowercase()}")
            assertNull(form().findViewById(R.id.overview_card))
        }
        select("Fuel")
        assertNotNull(form().findViewById(R.id.overview_fill))
        assertEquals(WidgetAppearance(), Store.widgetAppearance(app))
        controller.recreate()
        assertEquals(listOf("Fuel"), chosen())
        select("Apply to all widgets")
        assertEquals(WidgetAppearance(design = WidgetDesign.FUEL), Store.widgetAppearance(app))
        controller.pause().stop().destroy()
    }

    @Test fun overviewWidgetOpensTheEditorFromItsOwnSettingsAndAStrangerCannot() {
        val launcher = shadowOf(AppWidgetManager.getInstance(app))
        val id = launcher.createWidgets(OverviewWidget::class.java, R.layout.overview_widget, 1).single()
        fun launch(widget: Int) = Robolectric.buildActivity(WidgetStyleActivity::class.java,
            Intent(app, WidgetStyleActivity::class.java).setAction(AppWidgetManager.ACTION_APPWIDGET_CONFIGURE)
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widget)).setup()
        val stranger = launch(id + 40)
        assertTrue(stranger.get().isFinishing)
        val editor = launch(id)
        assertFalse(editor.get().isFinishing)
        val labels = editor.get().window.decorView.children().filterIsInstance<TextView>()
        labels.single { it.text == "Tiles" }.performClick()
        labels.single { it.text == "Apply to all widgets" }.performClick()
        assertEquals(Activity.RESULT_OK, shadowOf(editor.get() as Activity).resultCode)
        assertEquals(WidgetDesign.TILES, Store.widgetAppearance(app).design)
        // The placed widget is already the new design: the phone is a tile, not a row on the board.
        assertNull(launcher.getViewFor(id).findViewById(R.id.overview_card))
        assertEquals("This phone", launcher.getViewFor(id).findViewById<View>(R.id.overview_cell)
            .findViewById<TextView>(R.id.overview_name).text.toString())
        editor.pause().stop().destroy()
    }

    @Test fun launcherCanRestyleExistingWidgetsAndCancelWithoutSaving() {
        val launcher = shadowOf(AppWidgetManager.getInstance(app))
        val ids = launcher.createWidgets(RoomWidget::class.java, R.layout.widget, 2)
        val settings = Intent(app, WidgetStyleActivity::class.java)
            .setAction(AppWidgetManager.ACTION_APPWIDGET_CONFIGURE)
            .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, ids.first())
        fun launch() = Robolectric.buildActivity(WidgetStyleActivity::class.java, settings).setup()
        fun tap(editor: Activity, label: String) {
            assertFalse(editor.isFinishing)
            editor.window.decorView.children().filterIsInstance<TextView>()
                .single { it.text == label }.performClick()
        }
        val cancel = launch()
        tap(cancel.get(), "Dark")
        tap(cancel.get(), "Cancel")
        assertEquals(Activity.RESULT_CANCELED, shadowOf(cancel.get() as Activity).resultCode)
        assertEquals(WidgetAppearance(), Store.widgetAppearance(app))
        cancel.pause().stop().destroy()
        val editor = launch()
        tap(editor.get(), "Dark")
        tap(editor.get(), "Apply to all widgets")
        val result = shadowOf(editor.get() as Activity)
        assertEquals(Activity.RESULT_OK, result.resultCode)
        assertEquals(ids.first(), result.resultIntent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, -1))
        for (id in ids) {
            val view = launcher.getViewFor(id)
            assertTrue(Color.red(backgroundColor(view)) < 100)
            assertTrue(Color.green(view.findViewById<TextView>(R.id.widget_empty).currentTextColor) > 180)
        }
        editor.pause().stop().destroy()
    }

    @Test fun cachedExpiredAndZeroLookDifferent() {
        val old = readings[0].copy(checkedAt = now - 22 * MINUTE)
        val expired = readings[1].copy(limits = listOf(Quota("Session", 75, now)))
        val zero = readings[2].copy(limits = listOf(Quota("Weekly", 0, now + MINUTE)))
        val views = RoomWidget.layouts(app, listOf(old, expired, zero, readings[3]), now)
        val root = render(views, 320, 120, "saved")
        val values = root.children().filterIsInstance<TextView>().filter { it.id == R.id.widget_value }
        assertEquals(listOf("72%", "—", "0%", "91%"), values.map { it.text.toString() })
        assertEquals(app.getColor(R.color.widget_muted), values[0].currentTextColor)
        assertEquals(app.getColor(R.color.widget_critical), values[2].currentTextColor)
        assertTrue(root.findViewById<TextView>(R.id.widget_subtitle).text.startsWith("Saved "))
        val columns = root.findViewById<ViewGroup>(R.id.widget_columns)
        assertTrue(columns.getChildAt(1).contentDescription.contains("Awaiting reset update"))
        assertFalse(columns.getChildAt(1).contentDescription.contains("75%"))
        assertTrue(columns.getChildAt(2).contentDescription.contains("0% left"))
    }

    @Test fun codexAccountsStayVisibleAcrossSizesWithoutCrowdingOutOtherApps() {
        val personal = readings[1].copy(name = "Codex 1 · Personal", accountNumber = 1, nickname = "Personal")
        val studio = personal.copy(id = "codex-work", name = "Codex 2 · Studio", accountNumber = 2,
            nickname = "Studio", limits = listOf(Quota("Weekly", 81, null)))
        val all = listOf(readings[0], personal, studio, readings[2], readings[3])
        val sizes = RoomWidget.layouts(app, all, now)
        for ((w, h) in listOf(180 to 56, 180 to 100, 180 to 144, 320 to 64, 320 to 120, 320 to 162, 320 to 300)) {
            val root = render(sizes, w, h, "accounts-$w-$h")
            val labels = root.children().filterIsInstance<TextView>()
            assertEquals(listOf("72%", "46%", "81%", "18%", "91%"),
                labels.filter { it.id == R.id.widget_value }.map { it.text.toString() })
            if (w == 320 && h == 162) {
                val names = labels.filter { it.id == R.id.widget_provider }.map { it.text.toString() }
                assertTrue(names.containsAll(listOf("Personal", "Studio")))
            }
            if (w == 320 && h == 300) {
                val names = labels.filter { it.id == R.id.widget_provider }.map { it.text.toString() }
                assertEquals(all.map { it.name }, names)
            }
            assertFalse(labels.any { it.text.contains("PRIVATE") })
        }
        val strip = render(sizes, 320, 64).findViewById<ViewGroup>(R.id.widget_columns)
        assertTrue(strip.getChildAt(1).contentDescription.contains(personal.name))
        assertTrue(strip.getChildAt(2).contentDescription.contains(studio.name))
        for ((index, entry) in listOf(1 to personal, 2 to studio)) {
            assertTrue(strip.getChildAt(index).performClick())
            assertEquals(entry.id, shadowOf(app).nextStartedActivity.getStringExtra(RoomWidget.ACCOUNT))
        }
        val unavailable = studio.copy(limits = emptyList(), checkedAt = 0, issue = "signed_out")
        val pair = RoomWidget.layouts(app, listOf(personal, unavailable), now)
        val labels = render(pair, 320, 162).children().filterIsInstance<TextView>()
        assertTrue(labels.any { it.text == "Check setup" })
        assertTrue(labels.any { it.text == "—" })
    }

    @Test fun allEightReadingsFitTheMinimumWidget() {
        val all = readings.flatMap { provider ->
            listOf(provider.copy(name = "${provider.name} 1 · Home", accountNumber = 1, nickname = "Home"),
                provider.copy(id = "${provider.id}-work", name = "${provider.name} 2 · Studio",
                    accountNumber = 2, nickname = "Studio"))
        }
        val full = all.map { it.copy(limits = listOf(Quota("Weekly", 100, null, true))) }
        val sizes = RoomWidget.layouts(app, full, now)
        for ((w, h) in listOf(180 to 56, 180 to 100, 264 to 56, 320 to 120, 320 to 144)) {
            val visible = render(sizes, w, h, "eight-$w-$h").children()
            val labels = visible.filterIsInstance<TextView>().filter { it.id == R.id.widget_value }
            assertEquals(8, labels.size)
            assertTrue(labels.all { it.text == "100%" && it.paint.measureText("100%") <= it.width + 1f })
            val logos = visible.filterIsInstance<ImageView>().filter { it.id == R.id.widget_logo }
            assertEquals(8, logos.size)
            assertTrue(logos.all { it.measuredHeight >= app.dp(16) })
        }
        val strip = render(sizes, 320, 120).findViewById<ViewGroup>(R.id.widget_columns)
        all.forEachIndexed { index, account ->
            val entry = strip.getChildAt(index)
            assertTrue(entry.contentDescription.contains(account.name))
            assertTrue(entry.performClick())
            assertEquals(account.id, shadowOf(app).nextStartedActivity.getStringExtra(RoomWidget.ACCOUNT))
        }

        saveCredits()
        val nine = RoomWidget.layouts(app, full, now)
        for ((w, h) in listOf(180 to 56, 180 to 100, 264 to 56, 320 to 120, 320 to 144, 320 to 200)) {
            val visible = render(nine, w, h, "nine-$w-$h").children()
            val values = visible.filterIsInstance<TextView>().filter { it.id == R.id.widget_value }
            assertEquals(9, values.size)
            assertTrue(values.take(8).all { it.text == "100%" })
            assertTrue(values.last().text.endsWith("cr"))
            assertEquals(9, visible.count { it.id == R.id.widget_logo })
            for (value in values) assertTrue("$w × $h  ${value.text}",
                value.paint.measureText(value.text.toString()) <= value.width + 1f)
        }
    }

    private fun saveCredits(json: String = """{"credits":325.56,"checkedAt":$now}""") {
        Store.prefs(app).edit().putString("host", "sample.example.ts.net:8443")
            .putString(HIGGSFIELD, json).apply()
    }

    @Test fun subscriptionDatesAndCreditsStaySeparateFromQuotaAndResetTimes() {
        saveCredits()
        val personal = readings[1].copy(name = "Codex 1 · Personal", accountNumber = 1, nickname = "Personal")
        val work = personal.copy(id = "codex-work", name = "Codex 2 · Work", accountNumber = 2, nickname = "Work")
        val all = listOf(readings[0], personal, work, readings[2], readings[3])
        Store.prefs(app).edit().putString(work.id, "{}").apply()
        val today = Subscriptions.today(now)
        val renewal = PlanDate("monthly", today.plusDays(4))
        val end = PlanDate("ends", today.plusDays(7))
        assertTrue(Subscriptions.save(app, HIGGSFIELD, renewal))
        assertTrue(Subscriptions.save(app, work.id, end))
        val views = RoomWidget.layouts(app, all, now)
        val amount = creditAmount(325.56)
        for (h in listOf(64, 120, 162, 210, 400)) {
            val root = render(views, 320, h, "dates-$h")
            val labels = root.children().filterIsInstance<TextView>()
            val values = labels.filter { it.id == R.id.widget_value }
            assertEquals(6, values.size)
            assertEquals("$amount cr", values.last().text.toString())
            val higgs = values.last().parent as ViewGroup
            val entry = if (h == 400) higgs.parent as View else higgs
            val description = entry.contentDescription.toString()
            assertTrue(description.contains("Higgsfield. $amount credits left"))
            assertTrue(description.contains(renewal.next(today).label))
            assertFalse(description.contains("%") || description.contains("Resets"))
            assertTrue(entry.performClick())
            assertEquals(HIGGSFIELD, shadowOf(app).nextStartedActivity.getStringExtra(RoomWidget.ACCOUNT))
            val dates = labels.filter { it.id == R.id.widget_date }.map { it.text.toString() }
            val expected = listOf(end.next(today), renewal.next(today))
            assertEquals(when {
                h < 144 -> emptyList()
                h == 400 -> expected.map { it.title }
                else -> expected.map { it.shortLabel }
            }, dates)
            if (h == 400) assertEquals(5, labels.count { it.id == R.id.widget_reset })
            assertFalse(labels.any { it.text.contains("PRIVATE") })
        }
    }

    @Test fun creditOnlyWidgetDistinguishesZeroSavedAndUnavailableWithoutPercentages() {
        fun details(at: Long = now) = render(RoomWidget.layouts(app, emptyList(), at), 320, 150)
        saveCredits("""{"credits":0,"checkedAt":$now}""")
        val zero = details()
        assertEquals("0 cr", zero.findViewById<TextView>(R.id.widget_value).text.toString())
        assertEquals("Credits left", zero.findViewById<TextView>(R.id.widget_saved).text.toString())
        assertEquals(View.GONE, zero.findViewById<View>(R.id.widget_date).visibility)
        assertEquals(View.GONE, zero.findViewById<View>(R.id.widget_reset).visibility)
        val stale = details(now + FRESH + 1)
        assertTrue(stale.findViewById<TextView>(R.id.widget_saved).text.startsWith("Saved "))
        saveCredits("""{"error":"signed_out"}""")
        val unavailable = details()
        assertEquals("—", unavailable.findViewById<TextView>(R.id.widget_value).text.toString())
        assertTrue(unavailable.findViewById<View>(R.id.widget_entry).contentDescription.contains("Credits unavailable"))
    }

    @Test fun everyClaudeSubscriptionUsesItsOwnWeekAndReset() {
        val main = readings.first().copy(name = "Claude 1 · Home", accountNumber = 1)
        val work = main.copy(id = "claude-work", name = "Claude 2 · Studio", accountNumber = 2,
            limits = listOf(Quota("Weekly · Fable", 4, now + MINUTE),
                Quota("Weekly · All models", 36, now + 15 * MINUTE, accountWeek = true)))
        val pair = listOf(main, work)
        val weekly = render(RoomWidget.layouts(app, pair, now), 320, 180, "claude-accounts")
            .findViewById<ViewGroup>(R.id.widget_rows)
        assertTrue(weekly.getChildAt(0).contentDescription.contains("72% left"))
        assertTrue(weekly.getChildAt(0).contentDescription.contains("11:10"))
        assertTrue(weekly.getChildAt(1).contentDescription.contains("36% left"))
        assertTrue(weekly.getChildAt(1).contentDescription.contains("9:56"))
        Store.setClaudeWeekly(app, false)
        val lowest = render(RoomWidget.layouts(app, pair, now), 320, 180)
            .findViewById<ViewGroup>(R.id.widget_rows)
        assertTrue(lowest.getChildAt(1).contentDescription.contains("4% left"))
        assertTrue(lowest.getChildAt(1).contentDescription.contains("9:42"))
    }

    @Test fun allModelWeekControlsWidgetValueAndResetAcrossSizes() {
        val fable = Quota("Weekly · Fable", 2, now + MINUTE)
        val session = Quota("5-hour session", 6, now + 15 * MINUTE)
        val week = readings.first().limits.single()
        val claude = readings.first().copy(limits = listOf(fable, session, week))
        val data = listOf(claude) + readings.drop(1)
        val sizes = RoomWidget.layouts(app, data, now)
        for ((w, h) in listOf(320 to 64, 180 to 160, 320 to 120, 320 to 162, 320 to 256)) {
            val root = render(sizes, w, h)
            assertEquals("72%", root.findViewById<TextView>(R.id.widget_value).text)
            val desc = root.findViewById<View>(R.id.widget_entry).contentDescription.toString()
            assertTrue(desc.contains("Weekly · All models"))
            assertTrue(desc.contains("11:10"))
            assertFalse(desc.contains("Fable"))
        }
        Store.setClaudeWeekly(app, false)
        val unpinned = render(RoomWidget.layouts(app, data, now), 320, 256)
        assertEquals("2%", unpinned.findViewById<TextView>(R.id.widget_value).text)
        Store.setClaudeWeekly(app, true)
        val missing = claude.copy(limits = listOf(fable, session, week.copy(resetAt = now)))
        val blank = render(RoomWidget.layouts(app, listOf(missing), now), 320, 120)
        assertEquals("—", blank.findViewById<TextView>(R.id.widget_value).text)
        assertEquals("Weekly unavailable", blank.findViewById<TextView>(R.id.widget_saved).text)
    }

    @Test fun smallProviderSetsAndEmptyState() {
        val empty = render(RoomWidget.layouts(app, emptyList(), now), 320, 120)
        assertTrue(empty.children().filterIsInstance<TextView>().any { it.text == "Connect your server" })
        assertFalse(empty.children().any { it.id == R.id.widget_value })
        for (count in 1..3) {
            val layouts = RoomWidget.layouts(app, readings.take(count), now)
            val root = render(layouts, 320, 250)
            assertEquals(count, root.children().count { it.id == R.id.widget_reset })
            assertEquals(count, render(layouts, 180, 160).children().count { it.id == R.id.widget_value })
        }
    }

    @Test fun smallestSizesAllowLargerFontsAndFullPercentages() {
        RuntimeEnvironment.setFontScale(1.3f)
        try {
            val full = readings.map { it.copy(limits = listOf(Quota("Weekly", 100, null, true))) }
            val sizes = RoomWidget.layouts(app, full, now)
            for (height in listOf(56, 100, 144, 238)) {
                val visible = render(sizes, 180, height, "minimum-$height").children()
                for (label in visible.filterIsInstance<TextView>()) {
                    assertEquals(label.text.toString(), 0, label.layout.getEllipsisCount(0))
                    assertEquals(label.text.length, label.layout.getLineEnd(0))
                }
                val values = visible.filterIsInstance<TextView>().filter { it.id == R.id.widget_value }
                assertEquals(4, values.size)
                assertEquals(4, visible.filterIsInstance<ImageView>().count {
                    it.id == R.id.widget_logo && minOf(it.measuredWidth, it.measuredHeight) >= app.dp(24)
                })
                for (value in values) {
                    assertEquals("100%", value.text)
                    assertEquals(0, value.layout.getEllipsisCount(0))
                    assertTrue(value.paint.measureText("100%") <= value.width + 1f)
                    assertTrue(value.layout.height <= value.height + 1)
                }
            }
        } finally {
            RuntimeEnvironment.setFontScale(1f)
        }
    }
}
