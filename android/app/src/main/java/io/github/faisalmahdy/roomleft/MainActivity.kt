package io.github.faisalmahdy.roomleft

import android.app.Activity
import android.app.AlertDialog
import android.appwidget.AppWidgetManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.widget.*

class MainActivity : Activity() {
    private val handler = Handler(Looper.getMainLooper())
    private var lastPhone: DeviceSample? = null
    private val capacity by lazy {
        CapacitySync(this, local = { lastPhone = it; render() }, updated = { result ->
            Store.capacityHost(this)?.let { host ->
                if (WidgetDevices.selected(this).isNotEmpty()) {
                    WidgetDevices.record(this, host, result.feed, result.receivedAt)
                    PhoneWidget.redraw(this)
                    render()
                }
            }
        }, overview = true)
    }
    private var checkOnResume = false
    private var foreground = false
    private val redraw = Runnable { if (foreground) render() }
    private lateinit var scroll: ScrollView
    private var demoAt = 0L
    private var syncingHost: String? = null
    private val busy get() = syncingHost != null && syncingHost == Store.host(this)
    private var widgetView = false
    private var clock = false
    private var expanded: String? = null
    private var limitId: String? = null
    private var dialog: AlertDialog? = null
    private val dates by lazy { SubscriptionControls(this, { dialog = it }, ::render) }
    private var pendingAccount: String? = null
    private val demo get() = demoAt > 0

    private val tick = object : Runnable {
        override fun run() {
            if (dialog?.isShowing != true) {
                if (!demo && Store.automatic(this@MainActivity) && Store.host(this@MainActivity).isNotEmpty()
                    && System.currentTimeMillis() - lastAttempt >= 5 * MINUTE) sync() else render()
            }
            handler.postDelayed(this, MINUTE)
        }
    }
    private var lastAttempt = 0L

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        scroll = ScrollView(this).apply {
            isVerticalScrollBarEnabled = false
            isFillViewport = true
        }
        dashboardContent(scroll)
        val ui = getSharedPreferences("appearance", MODE_PRIVATE)
        widgetView = ui.getBoolean("lowest", false) // Preserve the condensed view across updates.
        clock = ui.getBoolean("clock", false)
        demoAt = state?.getLong("preview") ?: 0
        expanded = state?.getString("expanded")
        limitId = state?.getString("limit")
        if (state == null) openIntent(intent)
        SyncJob.schedule(this)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        openIntent(intent)
        render()
    }

    private fun openIntent(intent: Intent) {
        // Only an explicit tap through our private launcher alias may start a check.
        checkOnResume = OverviewWidget.requestsCheck(this, intent)
        if (checkOnResume) demoAt = 0
        pendingAccount = null
        scroll.scrollTo(0, 0)
        val id = intent.getStringExtra(RoomWidget.ACCOUNT) ?: return
        if (id != HIGGSFIELD && providerOf(id) !in providers) return
        demoAt = 0
        widgetView = false
        expanded = null
        pendingAccount = id
    }

    override fun onSaveInstanceState(state: Bundle) {
        state.putLong("preview", demoAt)
        state.putString("expanded", expanded)
        state.putString("limit", limitId)
        super.onSaveInstanceState(state)
    }

    override fun onResume() {
        super.onResume()
        foreground = true
        scroll.setBackgroundColor(night)
        dashboardBars()
        if (checkOnResume && Store.host(this).isNotEmpty()) {
            refreshAll()
        } else {
            if (!demo && Store.host(this).isNotEmpty() && Store.automatic(this) &&
                System.currentTimeMillis() - lastAttempt > MINUTE) sync() else render()
            if (!demo && Store.devicesAutomatic(this)) capacity.refresh()
        }
        checkOnResume = false
        handler.postDelayed(tick, MINUTE)
    }

    override fun onPause() {
        foreground = false
        handler.removeCallbacks(redraw)
        capacity.stop()
        handler.removeCallbacks(tick)
        super.onPause()
    }

    override fun onDestroy() {
        dialog?.dismiss()
        super.onDestroy()
    }

    private fun refreshAll() {
        capacity.refresh()
        sync()
    }

    private fun sync() {
        if (busy || demo || Store.host(this).isEmpty()) return
        val host = Store.host(this)
        syncingHost = host
        lastAttempt = System.currentTimeMillis()
        render()
        Sync.request(this) {
            if (host == syncingHost) syncingHost = null
            if (!isDestroyed && !isFinishing) render()
        }
    }

    private fun preview(): List<Reading> {
        fun at(minutes: Int) = demoAt + minutes * MINUTE
        fun q(label: String, left: Int, minutes: Int): Quota {
            val week = minutes > 300
            val duration = if (week) 10080 else 300
            val start = at(minutes - duration)
            val samples = listOf(0, 6, 18, 20, 39, 57, 74, 83, 91, 94, 100).mapIndexed { i, used ->
                Sample(start + (demoAt - start) * i / 10, 100 - used * (100 - left) / 100)
            }
            return Quota(label, left, at(minutes), startAt = start, tick = minutes * 100.0 / duration,
                history = samples, account = !label.contains("Fable") && !label.contains("Gemini") &&
                    !label.contains("GPT"))
        }
        return listOf(
            Reading("claude", "Claude", demoAt, listOf(q("5-hour", 68, 112),
                q("Weekly · All models", 43, 3900).copy(accountWeek = true, pace = "7h 26m to spare", budget = "About 15% a day until reset"),
                q("Weekly · Fable", 9, 3780)), null, null, null, "Max", "ready"),
            Reading("codex", "Codex", demoAt, listOf(q("5-hour", 0, 48), q("Weekly", 74, 5040)),
                "218 credits", 2, at(195), "Plus", "blocked", listOf(at(195), at(4300)), blockedUntil = at(48)),
            Reading("grok", "Grok Build", demoAt, listOf(q("Weekly", 9, 1760)),
                "$12.50 prepaid", null, null, "SuperGrok", "ready",
                spend = listOf(Spend("Additional usage", "$2.50 spent", listOf("$7.50 remaining on a $10 cap"), true))),
            Reading("antigravity", "Antigravity", demoAt, listOf(q("Gemini · 5h", 87, 230),
                q("Claude + GPT · 7d", 61, 6360)), null, null, null, null, "ready")
        )
    }

    private fun render() {
        val y = scroll.scrollY
        val now = if (demo) demoAt else System.currentTimeMillis()
        val host = Store.host(this)
        val connected = host.isNotEmpty() || demo
        val list = if (demo) preview() else Store.load(this)
        val subscription = if (demo) Higgsfield(325.5, "Pro", demoAt, null) else Store.higgsfield(this)
        val error = if (demo) null else Store.error(this)
        val content = column()
        handler.removeCallbacks(redraw)
        val devices = { startActivity(Intent(this, DevicesActivity::class.java)) }
        if (connected && !demo) {
            val phone = listOfNotNull(lastPhone, PhoneWidget.saved(this)).maxByOrNull { it.at }
            val data = overview(now, list, subscription, phone)
            content.put(overviewScreen(data, busy, ::refreshAll, ::go, devices, ::settings))
            // Expire attention between the normal minute ticks, without starting a sync.
            data.nextChange?.let { if (foreground && it - now < MINUTE) handler.postDelayed(redraw, it - now) }
        } else {
            val toolbar = content.put(row()).apply { pad(16, 5) }
            toolbar.put(logo("tide"), dp(30), dp(30))
            toolbar.put(text("Room Left", 19, ink, true), 0, WRAP, 1f, start = 8)
            toolbar.put(action("Style") { style() }, WRAP)
            content.put(hero(connected, list, now, subscription))
        }
        val body = content.put(column()).apply { pad(16, 6) }
        if (!connected) body.put(devicesLink(devices))
        if (!connected) {
            body.put(text("Your quotas, anywhere", 23, ink, true), top = 18)
            body.put(text("Connect your always-on server through Tailscale. Your phone can keep checking when your laptop is off.", 15, dim)
                .apply { setLineSpacing(dp(4).toFloat(), 1f) }, top = 10)
            val box = body.put(column(), top = 20).apply { background = shape(panel, 20, border); pad(18) }
            val logos = box.put(row())
            (providers.keys + HIGGSFIELD).forEachIndexed { i, id ->
                logos.put(logo(id), dp(34), dp(34), start = if (i == 0) 0 else 12)
            }
            box.put(text("Claude, Codex, Grok Build, Antigravity and Higgsfield", 17, ink, true), top = 16)
            box.put(text("Sign in to the tools on your server. Account credentials stay there.", 14, dim), top = 8)
            body.put(button("Connect server", true) { settings() }, top = 20)
            body.put(button("Explore sample readings") { capacity.stop(); demoAt = now; render() }, top = 10)
        } else {
            if (demo) {
                body.put(button("Sample readings   ·   Exit preview") { demoAt = 0; expanded = null; render() })
            } else {
                val tools = body.put(row())
                tools.put(text(if (list.isEmpty() && error == null && Store.synced(this) > 0) "Connected"
                    else "Details", 19, ink, true), 0, WRAP, 1f)
                tools.put(action("Devices", devices), WRAP)
                tools.put(action("Style", ::style), WRAP)
                val status = body.put(row())
                val stamp = Store.synced(this)
                val hostName = host.substringBefore(".")
                val caption = when {
                    busy -> "Checking $hostName…"
                    error != null -> "Saved readings  ·  $hostName"
                    stamp == 0L -> "Waiting for $hostName"
                    else -> "$hostName  ·  Synced ${shortTime(stamp)}"
                }
                status.put(text(caption, 13, dim), 0, WRAP, 1f)
                status.put(button(if (busy) "Syncing…" else "Sync now") { sync() }, WRAP, start = 8)
                if (error != null) {
                    body.put(text(explanation(error), 14, low).apply {
                        background = shape(palette.soft, 14); pad(14)
                    }, top = 12)
                } else if (list.isEmpty() && subscription == null) {
                    val empty = if (stamp == 0L) "Waiting for the first reading…" else
                        "No AI accounts configured. Open Devices to check RAM and storage."
                    body.put(text(empty, 15, dim), top = 18)
                }
            }
            if (!demo && (list.isNotEmpty() || subscription != null)) {
                val accounts = list.associateTo(linkedMapOf()) { it.id to it.name }
                if (subscription != null) accounts[HIGGSFIELD] = "Higgsfield"
                body.put(dates.overview(accounts, now), top = 12)
            }
            if (list.isNotEmpty()) {
                val controls = body.put(row())
                controls.put(selector(if (widgetView) "Widget view" else "All quotas") {
                    widgetView = !widgetView
                    expanded = null
                }, 0, WRAP, 1f)
                controls.put(selector(if (clock) "Resets at" else "Resets in") { clock = !clock }, WRAP)
                controls.put(action("Next 24h") { schedule(list, now) }, WRAP, start = 5)
                for (reading in list) body.put(card(reading, list, now), top = 9).tag = reading.id
            }
            if (subscription != null) {
                val card = body.put(subscriptionCard(subscription, now), top = 9)
                card.tag = HIGGSFIELD
                if (!demo) card.put(dates.link(HIGGSFIELD, "Higgsfield", now))
            }
            if (!demo) body.put(button("Add widget") { addWidget() }, top = 18)
            val version = if (demo) "" else Store.serverVersion(this)?.let { "  ·  Server  $it" }.orEmpty()
            body.put(text("Room Left  ${BuildConfig.VERSION_NAME}$version", 12, dim).apply {
                gravity = Gravity.CENTER
                pad(0, 12)
            }, top = 8)
        }
        scroll.removeAllViews()
        scroll.addView(content, FULL, WRAP)
        // A launcher tap opens the specific subscription. Resolve the saved slot ID
        // after layout in case a quick sync rebuilt the list before the first frame.
        scroll.post {
            if (scroll.getChildAt(0) !== content) return@post
            val target = pendingAccount?.let { body.findViewWithTag<View>(it) }
            pendingAccount = null
            scroll.scrollTo(0, if (target == null) y else body.top + target.top - dp(8))
        }
    }

    private fun go(id: String) {
        pendingAccount = id
        render()
    }

    private fun style() = startActivity(Intent(this, WidgetStyleActivity::class.java))

    private fun action(title: String, click: () -> Unit) = text(title, 14, mint, true).apply {
        minimumHeight = dp(48)
        pad(8, 5)
        gravity = Gravity.CENTER
        tap(click)
    }

    private fun hero(connected: Boolean, list: List<Reading>, now: Long, subscription: Higgsfield?): View {
        val hero = FrameLayout(this)
        hero.addView(Harbor(this, list, now), FULL, FULL)
        val overlay = column().apply {
            setPadding(dp(20), dp(10), dp(8), dp(12))
            minimumHeight = dp(146)
            gravity = Gravity.CENTER_VERTICAL
        }
        val live = list.count { it.fresh(now) }
        val count = list.count { it.ready(now) }
        val noQuotas = connected && !demo && list.isEmpty() && Store.synced(this) > 0 && Store.error(this) == null
        val title = when {
            !connected -> "On your phone"
            noQuotas -> "Connected"
            list.isEmpty() && !busy && Store.error(this) != null -> "Offline"
            list.isEmpty() -> "Connecting"
            live == 0 -> if (subscription?.fresh(now) == true) "No live quotas" else "No live data"
            else -> "$count of ${list.size} ready"
        }
        val width = (resources.configuration.screenWidthDp * .62).toInt()
        overlay.put(text(title, 27, ink, true).apply { maxWidth = dp(width) }, WRAP)
        val tips = notices(list, now, Store.claudeWeekly(this))
        if (connected && live > 0 && tips.isNotEmpty()) {
            for (tip in tips.take(2)) {
                val color = when (tip.priority) {
                    0 -> coral
                    1, 2 -> low
                    else -> dim
                }
                overlay.put(text("${tip.caption}  ›", 14, color, true).apply {
                    minimumHeight = dp(48)
                    maxWidth = dp(width)
                    tap { go(tip.row.id) }
                }, WRAP)
            }
        } else {
            val caption = when {
                !connected -> "Private sync via Tailscale"
                noQuotas -> if (subscription != null) "Subscription credits" else "RAM and storage"
                live == 0 -> "Waiting for updates"
                else -> "$live recently checked"
            }
            overlay.put(text(caption, 14, mint, true).apply { maxWidth = dp(width) }, WRAP, top = 9)
        }
        hero.addView(overlay, FULL, WRAP)
        return hero
    }

    private fun selector(title: String, action: () -> Unit) = text("$title  ▾", 13, dim, true).apply {
        minimumHeight = dp(48)
        pad(5, 4)
        tap {
            action()
            getSharedPreferences("appearance", MODE_PRIVATE).edit().putBoolean("clock", clock)
                .putBoolean("lowest", widgetView).apply()
            render()
        }
    }

    private fun alert() = AlertDialog.Builder(this, if (palette.dark) android.R.style.Theme_Material_Dialog_Alert
        else android.R.style.Theme_Material_Light_Dialog_Alert)

    private fun schedule(list: List<Reading>, now: Long) {
        val day = column().apply { pad(20, 12); setBackgroundColor(night) }
        day.put(text("Next 24 hours", 21, ink, true))
        day.put(text("Local time  ·  Fresh readings only", 13, dim), top = 5)
        val events = agenda(list, now)
        if (events.isEmpty()) day.put(text("No confirmed resets or expiries in the next 24 hours.", 15, dim), top = 18)
        for (e in events) {
            val event = day.put(row(), top = 12).apply {
                minimumHeight = dp(56)
                tap { dialog?.dismiss(); go(e.row.id) }
            }
            event.put(logo(e.row.id), dp(26), dp(26))
            val detail = event.put(column(), 0, WRAP, 1f, start = 10)
            detail.put(text("${shortTime(e.at)}  ·  ${e.row.shortName()}", 14, if (e.expiry) low else mint, true))
            detail.put(text(e.action, 13, ink), top = 3)
        }
        val status = statusLine(list, now, Store.claudeWeekly(this))
        day.put(text(status, 13, dim), top = 20)
        day.put(button("Copy status") {
            getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Room Left", status))
            if (Build.VERSION.SDK_INT < 33) Toast.makeText(this, "Status copied", Toast.LENGTH_SHORT).show()
        }, top = 10)
        dialog = alert().setView(ScrollView(this).apply { addView(day) }).setNegativeButton("Close", null).show()
    }

    private fun card(reading: Reading, list: List<Reading>, now: Long): View {
        val box = column().apply { background = shape(panel, 19, border); pad(15, 11) }
        val header = box.put(row()).apply { minimumHeight = dp(48) }
        val weekly = Store.claudeWeekly(this)
        val fresh = reading.fresh(now)
        val status = reading.condition(now, weekly)
        val statusColor = when (status) {
            "Ready" -> mint
            "At limit", "Nearly out" -> coral
            "Saved", "Unknown" -> dim
            else -> low
        }
        header.put(logo(reading.id), dp(30), dp(30))
        val name = header.put(column(), 0, WRAP, 1f, start = 10)
        name.put(text(reading.name, 17, ink, true))
        val subtitle = listOfNotNull(reading.plan, reading.checkedAt.takeIf { it > 0 }
            ?.let { "Checked ${shortTime(it)}" }).joinToString("  ·  ")
        if (subtitle.isNotEmpty()) name.put(text(subtitle, 12, dim), top = 3)
        header.put(text(status, 12, statusColor, true).apply {
            pad(8, 5)
            background = shape((statusColor and 0xffffff) or 0x18000000, 12)
        }, WRAP, start = 6)
        val credits = reading.resets(now)
        val expiry = reading.expiries.firstOrNull { it > now }
        val extra = listOfNotNull(reading.balance, credits?.let {
            "$it reset" + if (it == 1) "" else "s"
        }).joinToString("  ·  ")
        if (extra.isNotEmpty()) box.put(text(extra, 14, if (fresh) mint else dim, true), top = 7)
        if (expiry != null) box.put(text("Next credit expires ${shortTime(expiry)}", 13, dim), top = 4)
        for (item in reading.spend.filter { it.notable }) {
            box.put(text("${item.label}  ·  ${item.value}", 14, if (fresh) low else dim, true), top = 7)
        }

        val open = expanded == reading.id
        val featured = reading.featured(now, weekly)
        val quotas = when {
            widgetView -> listOfNotNull(featured)
            reading.usesWeekly(weekly) -> reading.limits.sortedByDescending { it.accountWeek }
            else -> reading.limits
        }
        val selected = quotas.firstOrNull { open && it.id == limitId } ?: featured ?: quotas.firstOrNull()
        fun expand(q: Quota?) {
            expanded = if (open && selected == q) null else reading.id
            limitId = q?.id
            go(reading.id)
        }
        if (widgetView && quotas.isEmpty() && reading.usesWeekly(weekly) && reading.checkedAt > 0)
            box.put(text(getString(R.string.widget_no_week), 14, dim), top = 12)
        val hidden = if (widgetView || open) emptyList() else
            quotas.filter { it.left == 100 && it.resetAt == null && it != selected }
        for (q in quotas) {
            if (q !in hidden) box.put(quotaRow(q, now, fresh, clock) { expand(q) }, top = 3)
        }
        if (reading.issue != null && reading.issue != Store.error(this))
            box.put(text(explanation(reading.issue), 14, low), top = 10)
        if (!demo) Places.controls(this, reading, now, { dialog = it }) { render() }?.let { box.put(it, top = 10) }
        if (status == "At limit") {
            val alternative = list.filter { it.ready(now) }
                .maxByOrNull { it.featured(now, weekly)?.left ?: 0 }
            if (alternative != null) box.put(action("Try ${alternative.shortName()}  ›") { go(alternative.id) })
        }
        val dateLink = if (demo) null else dates.link(reading.id, reading.name, now)
        if (quotas.isNotEmpty() || reading.spend.isNotEmpty()) {
            header.tap { expand(selected) }
            if (open) showDetails(box, reading, selected, now)
            val label = when {
                open -> "Close details  ⌃"
                hidden.isNotEmpty() -> "${hidden.size} full  ·  History  ›"
                else -> "History  ›"
            }
            val pace = selected?.pace?.takeIf { fresh && !open && selected.active(now) }
            if (pace != null && dateLink != null) box.put(text(pace, 12, dim), top = 6)
            val foot = box.put(row())
            foot.put(dateLink ?: text(pace ?: "", 12, dim), 0, WRAP, 1f)
            foot.put(action(label) { expand(selected) }, WRAP)
        } else if (dateLink != null) box.put(dateLink)
        return box
    }

    private fun settings() {
        val form = column().apply { pad(22, 12) }
        form.put(text("Tailscale server", 16, ink, true))
        form.put(text("Use the private HTTPS address printed by the Room Left server. Keep Tailscale connected.", 14, dim), top = 8)
        val original = Store.host(this)
        val field = form.put(serverField(original), top = 10)
        form.put(text("Refresh", 16, ink, true), top = 18)
        val serverMode = when (Store.serverAutomatic(this)) {
            true -> "This server checks subscriptions every 5 minutes. Sync now fetches its latest readings."
            false -> "This server checks subscriptions on request. Tap Sync now or enable phone updates."
            null -> null
        }
        if (serverMode != null) form.put(text(serverMode, 13, dim), top = 6)
        val automatic = form.put(Switch(this).apply {
            setText(R.string.automatic_sync)
            setTextColor(ink)
            isChecked = Store.automatic(this@MainActivity)
            minimumHeight = dp(48)
        })
        form.put(text("Check on open, every 5 minutes while visible and about every 15 minutes in the background. Leave off to use Sync now.", 13, dim))
        val devices = form.put(Switch(this).apply {
            setText(R.string.automatic_devices)
            setTextColor(ink)
            isChecked = Store.devicesAutomatic(this@MainActivity)
            minimumHeight = dp(48)
        }, top = 8)
        form.put(text("Update Devices while open. If you share this phone, also send RAM and storage while Room Left is open and during Android’s background updates.", 13, dim))
        val weekly = form.put(Switch(this).apply {
            setText(R.string.claude_weekly)
            setTextColor(ink)
            isChecked = Store.claudeWeekly(this@MainActivity)
            minimumHeight = dp(48)
        }, top = 8)
        form.put(text(getString(R.string.claude_weekly_hint), 13, dim))
        form.put(text("Multiple subscriptions", 16, ink, true), top = 18)
        form.put(text("Sign in to each Claude, Codex, Grok Build or Antigravity account on your Room Left server. Tap Sync now to see them here. Widget numbers match each app’s account cards.", 13, dim), top = 6)
        form.put(text("For Higgsfield credits, sign in to the official CLI and enable Higgsfield on your server.", 13, dim), top = 6)
        form.put(button(if (original.isEmpty()) "Connect and sync" else "Save", true) {
            field.checkedHost()?.let { host ->
                val startSync = host != original || automatic.isChecked && !Store.automatic(this)
                if (host != original) expanded = null
                capacity.stop()
                Store.connect(this, host)
                Store.setAutomatic(this, automatic.isChecked)
                Store.setDevicesAutomatic(this, devices.isChecked)
                Store.setClaudeWeekly(this, weekly.isChecked)
                dialog?.dismiss()
                if (devices.isChecked) capacity.refresh()
                if (startSync) sync() else render()
            }
        }, top = 20)
        if (original.isNotEmpty()) form.put(button("Disconnect and clear readings") {
            alert().setTitle("Disconnect this phone?")
                .setMessage("This clears saved quotas and subscription dates on this phone and stops sync and capacity sharing. Your server keeps running.")
                .setNegativeButton("Cancel", null).setPositiveButton("Disconnect") { _, _ ->
                    expanded = null
                    capacity.stop()
                    Store.connect(this, "")
                    dialog?.dismiss()
                    render()
                }.show()
        }, top = 8)
        dialog = alert().setView(ScrollView(this).apply { setBackgroundColor(night); addView(form) })
            .setNegativeButton("Cancel", null).show()
    }

    private fun addWidget() {
        dialog = alert().setTitle("Add a home screen widget")
            .setItems(arrayOf("Overview · AI and Devices", "AI subscriptions", "Phone memory and storage")) { _, choice ->
                pinWidget(when (choice) {
                    0 -> OverviewWidget::class.java
                    1 -> RoomWidget::class.java
                    else -> PhoneWidget::class.java
                })
            }.show()
    }

    private fun pinWidget(provider: Class<*>) {
        val manager = AppWidgetManager.getInstance(this)
        if (!manager.isRequestPinAppWidgetSupported ||
            !manager.requestPinAppWidget(ComponentName(this, provider), null, null))
            Toast.makeText(this, "Long-press the home screen, open Widgets and select Room Left.", Toast.LENGTH_LONG).show()
    }
}

internal fun Activity.serverField(original: String) = EditText(this).apply {
    setText(original.ifEmpty { BuildConfig.DEFAULT_HOST })
    hint = "Private .ts.net address and port"
    inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
    setTextSize(15f)
    setTextColor(ink)
    setHintTextColor(dim)
    minimumHeight = dp(52)
}

internal fun EditText.checkedHost() = Store.normalize(text.toString()).also {
    if (it == null) error = "Enter a full .ts.net hostname with an optional port."
}

internal fun explanation(key: String) = when (key) {
    "checking" -> "The server is still checking subscriptions. Your saved readings are here. Try Sync now again shortly."
    "offline" -> "Server unavailable. Check Tailscale and the server address."
    "denied" -> "Use the same Tailscale account as the server owner."
    "certificate" -> "Couldn’t verify the HTTPS certificate. Check the server name."
    "unsupported" -> "This phone needs a compatible 64-bit build."
    "invalid" -> "The server response was unexpected. Check its address and version."
    "signed_out" -> "Sign in to this tool on the server."
    "spent" -> "Paused on the server because the tool reported model use."
    "missing" -> "Install this tool on the server and sign in."
    "pending" -> "The server is checking this account."
    "timeout" -> "The provider took too long. A later check will retry."
    else -> "Couldn’t read this quota. Check the signed-in tool on the server."
}
