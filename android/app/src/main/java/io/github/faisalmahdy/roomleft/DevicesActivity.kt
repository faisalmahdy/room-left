package io.github.faisalmahdy.roomleft

import android.app.Activity
import android.app.AlertDialog
import android.content.res.ColorStateList
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.ListView
import android.widget.ScrollView
import android.widget.Switch

class DevicesActivity : Activity() {
    private lateinit var screen: DevicesScreen
    private var dialog: AlertDialog? = null
    private val sync by lazy {
        CapacitySync(this, local = { screen.local(it) }, updated = { screen.update(it) })
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        screen = DevicesScreen(this, ::connect, ::check) {
            sync.stop()
            screen.busy(false)
            if (Store.devicesAutomatic(this)) check()
        }
        dashboardContent(screen.root)
    }

    override fun onResume() {
        super.onResume()
        dashboardBars()
        screen.connection()
        if (Store.devicesAutomatic(this)) check()
    }

    private fun check() {
        screen.busy(true)
        sync.refresh()
    }

    override fun onPause() {
        sync.stop()
        screen.pause()
        super.onPause()
    }

    override fun onDestroy() {
        dialog?.dismiss()
        super.onDestroy()
    }

    private fun connect() {
        val form = column().apply { pad(22, 14) }
        form.put(text("Tailscale server", 18, ink, true))
        form.put(text("Enter the private HTTPS address from your Room Left server. Sharing starts off.", 14, dim), top = 8)
        val field = form.put(serverField(""), top = 10)
        form.put(button("Connect", true) {
            field.checkedHost()?.let { host ->
                sync.stop()
                Store.connect(this, host)
                dialog?.dismiss()
                screen.connection()
                if (Store.devicesAutomatic(this)) check()
            }
        }, top = 16)
        dialog = AlertDialog.Builder(this, if (palette.dark) android.R.style.Theme_Material_Dialog_Alert
            else android.R.style.Theme_Material_Light_Dialog_Alert)
            .setView(ScrollView(this).apply { setBackgroundColor(night); addView(form) })
            .setNegativeButton("Cancel", null).show()
    }
}

/** The phone and controls stay in place. ListView creates peer cards only as needed. */
internal class DevicesScreen(private val activity: Activity, private val connect: () -> Unit,
                             private val check: () -> Unit,
                             private val sharingChanged: () -> Unit) : BaseAdapter() {
    val root = activity.column()
    private val phone = activity.column()
    private val connection = activity.column()
    private val status = activity.text("", 14, activity.dim)
    private val checkButton = activity.button("Check now", true, check)
    private val cadence = activity.text("", 13, activity.dim)
    private val connectButton = activity.button("Connect server", true, connect)
    private var activeHost: String? = null
    private var sharing: Switch? = null
    private var feed: Devices? = null
    private var lastPhone: DeviceSample? = null
    private var phoneAt = 0L
    private var expandedPhone = false
    private var expandedPeer: String? = null
    private var showSummary = false
    private var receivedAt = 0L
    private val serverTime get() = (feed?.generatedAt ?: 0L) + SystemClock.elapsedRealtime() - receivedAt
    private val main = Handler(Looper.getMainLooper())
    private val expire = Runnable { refreshCards() }

    init {
        with(activity) {
            val toolbar = root.put(row()).apply { pad(16, 6) }
            toolbar.put(text("‹  Back", 15, mint, true).apply {
                minimumHeight = dp(48)
                pad(6, 4)
                tap { finish() }
            }, WRAP)
            toolbar.put(text("Devices", 20, ink, true).apply { gravity = Gravity.CENTER }, 0, WRAP, 1f)
            toolbar.put(logo("tide"), dp(30), dp(30), start = 24)
            val actions = root.put(row()).apply { pad(16, 5) }
            actions.put(cadence, 0, WRAP, 1f)
            actions.put(checkButton, WRAP, start = 8)
            val list = root.put(ListView(this), FULL, 0, 1f).apply {
                divider = null
                isVerticalScrollBarEnabled = false
                setItemsCanFocus(true)
                clipToPadding = false
                pad(16, 6)
            }
            val header = column()
            header.put(phone)
            phone.put(text("Check this phone’s RAM and storage, even offline.", 15, dim))
            header.put(connection, top = 12)
            header.put(text("Other devices", 19, ink, true), top = 20)
            header.put(status, top = 6)
            header.put(connectButton, top = 14)
            list.addHeaderView(header, null, false)
            list.adapter = this@DevicesScreen
        }
    }

    fun local(sample: DeviceSample) {
        lastPhone = sample
        phoneAt = SystemClock.elapsedRealtime()
        refreshCards()
    }

    fun busy(checking: Boolean) {
        checkButton.isEnabled = !checking
        checkButton.text = if (checking) "Checking…" else "Check now"
    }

    fun pause() {
        main.removeCallbacks(expire)
        busy(false)
    }

    fun connection() = with(activity) {
        busy(false)
        val host = Store.capacityHost(this)
        if (activeHost != host) clear()
        activeHost = host
        val automatic = Store.devicesAutomatic(this)
        cadence.text = if (automatic) "Every $CAPACITY_INTERVAL_SECONDS seconds" else "Manual refresh"
        PhoneWidget.saved(this)?.takeIf { it.at > (lastPhone?.at ?: 0L) }?.let {
            lastPhone = it
            val age = (System.currentTimeMillis() - it.at).takeIf { ms -> ms >= 0 } ?: (LIVE_FOR + 1)
            phoneAt = SystemClock.elapsedRealtime() - age
        }
        connection.removeAllViews()
        sharing = null
        status.setTextColor(dim)
        connectButton.visibility = if (host == null) View.VISIBLE else View.GONE
        if (host == null) {
            connection.visibility = View.GONE
            status.setText(R.string.capacity_connect)
        } else {
            connection.visibility = View.VISIBLE
            connection.background = shape(palette.soft, 16)
            connection.pad(15, 10)
            val toggle = connection.put(Switch(this).apply {
                setText(R.string.capacity_share)
                textSize = 15f
                setTextColor(ink)
                minimumHeight = dp(48)
                switchPadding = dp(8)
                isChecked = Store.sharing(this@with, host)
                isEnabled = isChecked || feed != null
                trackTintList = ColorStateList.valueOf(palette.track)
                thumbTintList = ColorStateList.valueOf(if (isChecked) mint else dim)
            })
            sharing = toggle
            toggle.setOnCheckedChangeListener { _, checked ->
                Store.setSharing(this, host, checked)
                toggle.isEnabled = checked || feed != null
                toggle.thumbTintList = ColorStateList.valueOf(if (checked) mint else dim)
                sharingChanged()
            }
            val whenSent = if (automatic) "while open and during automatic sync" else "when checking Devices"
            connection.put(text("Send RAM and storage totals and free space to $host $whenSent.", 13, dim))
            if (feed == null) status.text = if (automatic) getString(R.string.capacity_checking)
                else "Tap Check now to see your other devices."
        }
        refreshCards()
    }

    fun clear() {
        main.removeCallbacks(expire)
        feed = null
        showSummary = false
        expandedPeer = null
        notifyDataSetChanged()
    }

    fun update(result: CapacityUpdate) = with(activity) {
        busy(false)
        if (Store.capacityHost(this) == null) return@with
        feed = result.feed
        if (feed?.devices?.any { it.id == expandedPeer } != true) expandedPeer = null
        receivedAt = result.receivedAt
        val toggle = sharing
        if (toggle != null) toggle.isEnabled = toggle.isChecked || feed != null
        showSummary = count > 0 && result.issue == null && result.uploaded != false
        status.text = when (result.issue) {
            CapacityIssue.UNAVAILABLE -> "Server unavailable. Check Tailscale and the server address."
            CapacityIssue.DENIED -> "Use the same Tailscale account as the server owner."
            CapacityIssue.OLD_SERVER -> "Update your Room Left server to see device readings."
            CapacityIssue.CERTIFICATE -> "Couldn’t verify the server’s HTTPS certificate."
            CapacityIssue.INVALID -> "Couldn’t read device data. Check the server version."
            null -> when {
                result.uploaded == false -> "Couldn’t share this phone’s reading. Tap Check now to retry."
                count == 0 -> "No other devices found on your Tailscale account."
                else -> ""
            }
        }
        status.setTextColor(if (result.issue != null || result.uploaded == false) low else dim)
        refreshCards()
    }

    private fun refreshCards() {
        main.removeCallbacks(expire)
        val phoneAge = SystemClock.elapsedRealtime() - phoneAt
        lastPhone?.let {
            phone.removeAllViews()
            phone.put(activity.phoneCard(it, phoneAge in 0..LIVE_FOR, expandedPhone) {
                expandedPhone = !expandedPhone
                refreshCards()
            })
        }
        notifyDataSetChanged()
        // Only expire visible readings. This callback never samples or makes a request.
        val now = serverTime
        val live = feed?.devices?.filter { it.status(now) == DeviceStatus.LIVE }.orEmpty()
        if (showSummary) {
            val low = live.count { it.sample!!.lowCapacity() }
            val offline = feed!!.devices.count { !it.online }
            status.text = activity.getString(R.string.capacity_summary, live.size, count, low, offline)
        }
        val peerDelay = live.minOfOrNull { it.sample!!.at + LIVE_FOR + 1 - now }
        val phoneDelay = (LIVE_FOR + 1 - phoneAge).takeIf { lastPhone != null && it > 0 }
        listOfNotNull(peerDelay, phoneDelay).minOrNull()?.let { main.postDelayed(expire, it) }
    }

    override fun getCount() = feed?.devices?.size ?: 0
    override fun getItem(position: Int) = feed!!.devices[position]
    override fun getItemId(position: Int) = position.toLong()
    override fun areAllItemsEnabled() = false
    override fun isEnabled(position: Int) = false
    override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
        val device = getItem(position)
        return activity.column().apply {
            put(activity.remoteCard(device, serverTime, device.id == feed?.selfId,
                expandedPeer == device.id) {
                expandedPeer = if (expandedPeer == device.id) null else device.id
                notifyDataSetChanged()
            }, top = 10)
        }
    }
}
