package io.github.faisalmahdy.roomleft

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.text.SpannableString
import android.text.Spanned
import android.text.format.DateFormat
import android.text.style.RelativeSizeSpan
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import java.util.Locale
import kotlin.math.abs

/** All sizes render the same captured data. Resizing or paging never wakes a reader. */
internal class DeviceWidgetLayout(
    private val context: Context, private val sample: DeviceSample?,
    private val peers: List<WidgetPeer>, private val ramDelta: Long? = null,
    private val diskDelta: Long? = null, private val checking: Boolean = false,
    private val now: Long = System.currentTimeMillis()
) {
    private val palette = WidgetPalette(context, Store.widgetAppearance(context))
    private val pattern = DateFormat.getBestDateTimePattern(Locale.getDefault(), "MdHm")
    private val storage = sample?.disks?.singleOrNull()?.space
    private val open = PendingIntent.getActivity(context, 0,
        Intent(context, DevicesActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
        PendingIntent.FLAG_IMMUTABLE)
    private val refresh = PendingIntent.getBroadcast(context, 0,
        Intent(context, PhoneWidget::class.java).setAction(PhoneWidget.CHECK), PendingIntent.FLAG_IMMUTABLE)

    // Reuse bitmaps between the launcher's size alternatives.
    private val ramBar = palette.image(R.id.phone_ram_bar) { meter(sample?.memory, false, it) }
    private val diskBar = palette.image(R.id.phone_disk_bar) { meter(storage, true, it) }
    private val phone = DeviceStyles.get(context, null)
    private val phoneIcon = if (phone.icon.isEmpty() && phone.color.isEmpty()) null else
        symbol(R.id.phone_tide, phone, "android", 54)
    private val visiblePeers = mutableMapOf<String, PeerImages>()

    private fun symbol(id: Int, style: DeviceStyle, os: String, pixels: Int) = palette.image(id) {
        val icon = style.icon.ifEmpty { DeviceSymbols.automatic(os) }
        DeviceSymbols.bitmap(icon, DeviceSymbols.tint(style.color, it), pixels)
    }

    private inner class PeerImages(peer: WidgetPeer) {
        val style = DeviceStyles.get(context, peer.id)
        val recent = peer.online == true && peer.at != null && now - peer.at in 0..LIVE_FOR
        val icon = symbol(R.id.peer_icon, style, peer.os, 45)
        val ram = palette.image(R.id.peer_ram_bar) { meter(peer.memory, false, it, !recent) }
        val disk = palette.image(R.id.peer_disk_bar) { meter(peer.disk?.space, true, it, !recent) }
    }

    private fun RemoteViews.identity(id: Int, style: DeviceStyle, original: String) {
        val name = style.alias.ifEmpty { original }
        setTextViewText(id, name)
        setContentDescription(id, if (name == original) name else "$name, $original")
        palette.text(this, id, R.color.widget_text)
    }

    fun layouts(id: Int): Map<SizeF, RemoteViews> = buildMap {
        fun add(height: Int, count: Int, detail: Boolean = false) {
            val start = PhoneWidget.start(context, id, count, peers.size)
            val visible = peers.drop(start).take(count)
            val pages = (peers.size + count - 1) / count
            val condensed = height == 110
            fun build(wide: Boolean) = RemoteViews(context.packageName, R.layout.phone_widget).apply {
                palette.surface(this)
                setOnClickPendingIntent(R.id.widget_root, open)
                setOnClickPendingIntent(R.id.phone_check, refresh)
                setTextViewText(R.id.phone_check, context.getString(
                    if (checking) R.string.phone_widget_checking else R.string.phone_widget_check))
                identity(R.id.widget_title, phone, context.getString(R.string.phone_widget_title))
                // Reapplying to an existing launcher view must also undo a previous icon.
                show(R.id.phone_tide, true)
                if (phoneIcon == null) setImageViewResource(R.id.phone_tide, R.drawable.tide)
                else phoneIcon(this)
                palette.text(this, R.id.widget_subtitle, R.color.widget_muted)
                palette.text(this, R.id.phone_check, R.color.widget_mint)
                palette.text(this, R.id.phone_next, R.color.widget_muted)
                palette.text(this, R.id.phone_choose, R.color.widget_mint)
                show(R.id.phone_next, pages > 1)
                show(R.id.widget_subtitle, sample != null)
                show(R.id.phone_choose, peers.isEmpty() && height >= 158)
                if (sample != null) setTextViewText(R.id.widget_subtitle, DateFormat.format(pattern, sample.at))
                if (pages > 1) {
                    val page = start / count + 1
                    setTextViewText(R.id.phone_next, "$page/$pages ›")
                    setContentDescription(R.id.phone_next, context.getString(R.string.phone_widget_pages, page, pages))
                    val next = Intent(context, PhoneWidget::class.java).setAction(PhoneWidget.NEXT)
                        .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id).putExtra(PhoneWidget.ROWS, count)
                    setOnClickPendingIntent(R.id.phone_next, PendingIntent.getBroadcast(
                        context, id * 4 + count, next, PendingIntent.FLAG_IMMUTABLE))
                }
                metric(sample?.memory, false, detail, ramDelta, R.string.phone_widget_memory,
                    R.id.phone_ram_label, R.id.phone_ram_value, R.id.phone_ram_detail)
                metric(storage, true, detail, diskDelta, R.string.phone_widget_disk,
                    R.id.phone_disk_label, R.id.phone_disk_value, R.id.phone_disk_detail)
                ramBar(this)
                diskBar(this)
                removeAllViews(R.id.phone_peers)
                for (peer in visible) addView(R.id.phone_peers, peerRow(peer, condensed, wide))
            }
            put(SizeF(180f, height.toFloat()), build(false))
            if (peers.isNotEmpty()) put(SizeF(258f, height.toFloat()), build(true))
        }
        add(110, 1)
        add(138, 1, peers.isEmpty())
        add(158, 1, true)
        if (peers.size >= 2) {
            add(182, 2)
            add(202, 2, true)
        }
        if (peers.size >= 3) {
            add(226, 3)
            add(246, 3, true)
        }
    }

    private fun RemoteViews.show(id: Int, visible: Boolean) =
        setViewVisibility(id, if (visible) View.VISIBLE else View.GONE)

    private fun RemoteViews.metric(
        value: Capacity?, disk: Boolean, detail: Boolean, delta: Long?,
        label: Int, title: Int, number: Int, change: Int
    ) {
        val heading = context.getString(label)
        setTextViewText(title, if (value == null) heading else
            context.getString(R.string.phone_widget_metric, heading, value.availablePercent))
        palette.text(this, title, R.color.widget_muted)
        palette.text(this, number, shade(value, disk))
        setTextViewText(number, value?.let { amount(it, true) } ?: context.getString(
            if (sample == null) R.string.widget_dash else R.string.phone_widget_missing))
        show(change, detail && value != null)
        if (detail && value != null) {
            palette.text(this, change, R.color.widget_muted)
            setTextViewText(change, when {
                delta == null -> gib(value.used) + " used"
                abs(delta) < (1L shl 20) -> "No change"
                else -> {
                    val difference = if (abs(delta) < (1L shl 30)) "${abs(delta) shr 20} MiB" else gib(abs(delta))
                    difference + if (delta > 0) " more" else " less"
                }
            })
        }
    }

    private fun amount(value: Capacity, large: Boolean): CharSequence {
        val available = gib(value.available).removeSuffix(" GiB")
        val total = if (value.total % (1L shl 30) == 0L) "${value.total shr 30} GiB" else gib(value.total)
        return SpannableString("$available / $total").apply {
            setSpan(RelativeSizeSpan(if (large) .62f else .85f), available.length, length,
                Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }

    private fun shade(value: Capacity?, disk: Boolean) = when {
        value == null -> R.color.widget_muted
        value.critical -> R.color.widget_critical
        value.low(disk) -> R.color.widget_low
        else -> R.color.widget_text
    }

    private fun peerRow(peer: WidgetPeer, compact: Boolean, wide: Boolean) =
        RemoteViews(context.packageName, R.layout.phone_peer).apply {
            val images = visiblePeers.getOrPut(peer.id) { PeerImages(peer) }
            val recent = images.recent
            val stamp = when {
                peer.online == false -> "Offline"
                peer.at == null -> if (peer.online == true) "No report" else "Unavailable"
                else -> (if (recent) "" else "Saved ") + DateFormat.format(pattern, peer.at)
            }
            val pad = if (compact) 0 else context.dp(4)
            setViewPadding(R.id.peer_row, 0, pad, 0, pad)
            identity(R.id.peer_name, images.style, peer.name)
            images.icon(this)
            show(R.id.peer_stamp, !compact)
            setTextViewText(R.id.peer_stamp, stamp)
            palette.text(this, R.id.peer_stamp, R.color.widget_muted)
            val diskName = when (val name = peer.disk?.name) {
                "/" -> "Root"
                null, "Internal" -> "Disk"
                else -> name
            }
            fun column(value: Capacity?, disk: Boolean, label: String, title: Int, number: Int, bar: Int) {
                show(title, !compact)
                show(bar, !compact)
                if (!compact) {
                    setTextViewText(title, when {
                        value == null -> label
                        wide -> "$label free · ${value.availablePercent}%"
                        else -> "$label ${value.availablePercent}%"
                    })
                    palette.text(this, title, R.color.widget_muted)
                    if (disk) images.disk(this) else images.ram(this)
                }
                val reading = when {
                    compact && !recent -> when {
                        disk -> peer.at?.let { DateFormat.format(pattern, it) } ?: "—"
                        peer.at != null && peer.online != false -> "Saved"
                        else -> stamp
                    }
                    value == null -> "—"
                    compact -> "$label ${value.availablePercent}%"
                    wide -> amount(value, false)
                    else -> gib(value.available)
                }
                setTextViewText(number, reading)
                palette.text(this, number, if (recent) shade(value, disk) else R.color.widget_muted)
            }
            column(peer.memory, false, "RAM", R.id.peer_ram_label, R.id.peer_ram_value, R.id.peer_ram_bar)
            column(peer.disk?.space, true, diskName, R.id.peer_disk_label, R.id.peer_disk_value, R.id.peer_disk_bar)
        }

    private fun meter(value: Capacity?, disk: Boolean, colors: RoomPalette, old: Boolean = false): Bitmap {
        // Keep dual day/night images small even when Android parcels all 14 sizes.
        val bitmap = Bitmap.createBitmap(120, 4, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.scale(.5f, .5f)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        val fill = when {
            value == null || old -> colors.dim
            value.critical -> colors.coral
            value.low(disk) -> colors.low
            disk -> colors.healthy
            colors.dark -> Color.rgb(119, 183, 255)
            else -> Color.rgb(46, 113, 194)
        }
        val end = if (value == null) 0f else 240f * value.available / value.total
        repeat(10) { index ->
            val x = index * 24f
            paint.color = colors.track
            canvas.drawRoundRect(x, 0f, x + 21f, 8f, 2f, 2f, paint)
            if (end > x) {
                paint.color = fill
                canvas.drawRoundRect(x, 0f, end.coerceIn(x + 1, x + 21), 8f, 2f, 2f, paint)
            }
        }
        return bitmap
    }
}
