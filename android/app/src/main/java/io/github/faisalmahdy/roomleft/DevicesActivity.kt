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
        screen = DevicesScreen(this, ::connect) {
            sync.stop()
            sync.refresh()
        }
        dashboardContent(screen.root)
    }

    override fun onResume() {
        super.onResume()
        dashboardBars()
        screen.connection()
        sync.refresh()
    }

    override fun onPause() {
        sync.stop()
        screen.clear()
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
                sync.refresh()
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
                             private val sharingChanged: () -> Unit) : BaseAdapter() {
    val root = activity.column()
    private val phone = activity.column()
    private val connection = activity.column()
    private val status = activity.text("", 14, activity.dim)
    private val connectButton = activity.button("Connect server", true, connect)
    private var sharing: Switch? = null
    private var feed: Devices? = null
    private var showSummary = false
    private var receivedAt = 0L
    private val serverTime get() = (feed?.generatedAt ?: 0L) + SystemClock.elapsedRealtime() - receivedAt
    private val main = Handler(Looper.getMainLooper())
    private val expire = Runnable { refreshCards() }

    init {
        with(activity) {
            val toolbar = root.put(row()).apply { pad(16, 5) }
            toolbar.put(text("‹  Back", 15, mint, true).apply {
                minimumHeight = dp(48)
                pad(6, 4)
                tap { finish() }
            }, WRAP)
            toolbar.put(text("Devices", 21, ink, true).apply { gravity = Gravity.CENTER }, 0, WRAP, 1f)
            toolbar.put(logo("tide"), dp(30), dp(30), start = 24)
            val list = root.put(ListView(this), FULL, 0, 1f).apply {
                divider = null
                isVerticalScrollBarEnabled = false
                setItemsCanFocus(true)
                clipToPadding = false
                pad(16, 6)
            }
            val header = column()
            header.put(phone)
            phone.put(text("Reading this phone…", 15, dim))
            header.put(connection, top = 12)
            header.put(text("On Tailscale", 19, ink, true), top = 20)
            header.put(status, top = 6)
            header.put(connectButton, top = 14)
            list.addHeaderView(header, null, false)
            list.adapter = this@DevicesScreen
        }
    }

    fun local(sample: DeviceSample) {
        phone.removeAllViews()
        phone.put(activity.phoneCard(sample))
    }

    fun connection() = with(activity) {
        clear()
        connection.removeAllViews()
        sharing = null
        status.setTextColor(dim)
        val host = Store.capacityHost(this)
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
                isEnabled = isChecked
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
            val whenSent = if (Store.automatic(this)) "while Room Left is open and during automatic sync"
                else "while Room Left is open"
            connection.put(text("Send RAM and storage totals and available space to $host $whenSent. Your other devices can see the readings.", 13, dim))
            status.setText(R.string.capacity_checking)
        }
    }

    fun clear() {
        main.removeCallbacks(expire)
        feed = null
        notifyDataSetChanged()
    }

    fun update(result: CapacityUpdate) = with(activity) {
        if (Store.capacityHost(this) == null) return@with
        feed = result.feed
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
                result.uploaded == false -> "Couldn’t share this phone’s reading. Room Left will retry."
                count == 0 -> "No other devices found on your Tailscale account."
                else -> ""
            }
        }
        status.setTextColor(if (result.issue != null || result.uploaded == false) low else dim)
        refreshCards()
    }

    private fun refreshCards() {
        main.removeCallbacks(expire)
        notifyDataSetChanged()
        // A report can cross the freshness threshold between two successful polls.
        val now = serverTime
        val live = feed?.devices?.filter { it.status(now) == DeviceStatus.LIVE }.orEmpty()
        if (showSummary) status.text = activity.resources.getQuantityString(R.plurals.capacity_summary,
            CAPACITY_INTERVAL_SECONDS, live.size, count, CAPACITY_INTERVAL_SECONDS)
        val delay = live.minOfOrNull { it.sample!!.at + LIVE_FOR + 1 - now } ?: return
        main.postDelayed(expire, delay)
    }

    override fun getCount() = feed?.devices?.size ?: 0
    override fun getItem(position: Int) = feed!!.devices[position]
    override fun getItemId(position: Int) = position.toLong()
    override fun areAllItemsEnabled() = false
    override fun isEnabled(position: Int) = false
    override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
        val device = getItem(position)
        return activity.column().apply {
            put(activity.remoteCard(device, serverTime, device.id == feed?.selfId), top = 12)
        }
    }
}
