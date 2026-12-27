package io.github.faisalmahdy.roomleft

import android.app.Activity
import android.app.AlertDialog
import android.app.DatePickerDialog
import android.view.Gravity
import android.view.View
import android.widget.ScrollView
import android.widget.Toast
import java.time.LocalDate
import java.time.ZoneId

/** The overview and individual cards share a single local date editor. */
internal class SubscriptionControls(
    private val activity: Activity,
    private val observe: (AlertDialog) -> Unit,
    private val render: () -> Unit
) {
    private data class Slot(val id: String, val name: String, val event: PlanEvent?)
    private val dialogStyle get() = if (activity.palette.dark) android.R.style.Theme_Material_Dialog_Alert
        else android.R.style.Theme_Material_Light_Dialog_Alert

    fun overview(accounts: Map<String, String>, now: Long): View = with(activity) {
        val upcoming = accounts.mapNotNull { (id, name) ->
            Subscriptions.next(this, id, now)?.takeIf { it.days >= 0 }?.let { name to it }
        }.minByOrNull { it.second.date }
        val caption = upcoming?.let { (name, event) -> "$name  ·  ${event.caption}" }
            ?: "Manage renewals and end dates"
        row().apply {
            background = shape(palette.soft, 15)
            pad(13, 10)
            val detail = put(column(), 0, weight = 1f)
            detail.put(text("Subscription dates", 14, ink, true))
            detail.put(text(caption, 13, dim), top = 3)
            upcoming?.second?.let { put(text(it.relative, 13, if (it.days <= 3) low else mint, true), WRAP, start = 6) }
            put(text("›", 22, mint), WRAP, start = 10)
            tap { timeline() }
        }
    }

    fun link(id: String, name: String, now: Long): View = with(activity) {
        val event = Subscriptions.next(this, id, now)
        val title = event?.label ?: "Set date"
        text("$title  ›", 13, if (event != null && event.days <= 3) low else mint, true).apply {
            contentDescription = "$name, ${event?.label ?: "Set subscription date"}"
            minimumHeight = dp(48)
            tap { edit(id, name) }
        }
    }

    private fun timeline(): Unit = with(activity) {
        val now = System.currentTimeMillis()
        val slots = Store.load(this).map { Slot(it.id, it.name, Subscriptions.next(this, it.id, now)) }.toMutableList()
        if (Store.higgsfield(this) != null) slots.add(Slot(HIGGSFIELD, "Higgsfield", Subscriptions.next(this, HIGGSFIELD, now)))
        val list = column().apply { pad(20, 16); setBackgroundColor(night) }
        list.put(text("Subscription dates", 20, ink, true))
        list.put(text("Tap a plan to set its date on this phone.", 14, dim), top = 6)
        lateinit var dialog: AlertDialog
        fun group(title: String, rows: List<Slot>) {
            if (rows.isEmpty()) return
            list.put(text(title, 13, mint, true), top = 18)
            for (slot in rows) {
                val item = list.put(row(), top = 7).apply {
                    background = shape(panel, 14, border)
                    minimumHeight = dp(58)
                    pad(11, 10)
                    tap {
                        dialog.dismiss()
                        edit(slot.id, slot.name, fromList = true)
                    }
                }
                item.put(logo(slot.id), dp(26), dp(26))
                val label = item.put(column(), 0, weight = 1f, start = 10)
                label.put(text(slot.name, 15, ink, true))
                val e = slot.event
                if (e == null) item.put(text("Set date", 13, mint, true), WRAP, start = 6)
                else label.put(text(e.label, 13, if (e.days <= 3) low else dim), top = 4)
                item.put(text("›", 20, dim).apply { gravity = Gravity.CENTER }, dp(16), start = 6)
            }
        }
        val dated = slots.filter { it.event != null }.sortedBy { it.event?.date }
        group("Upcoming", dated.filter { it.event!!.days >= 0 })
        group("Ended", dated.filter { it.event!!.days < 0 }.reversed())
        group("No date set", slots.filter { it.event == null })
        dialog = AlertDialog.Builder(this, dialogStyle).setView(ScrollView(this).apply { addView(list) })
            .setNegativeButton("Close", null).show()
        observe(dialog)
    }

    private fun edit(id: String, name: String, fromList: Boolean = false): Unit = with(activity) {
        val host = Store.host(this)
        val local = Subscriptions.local(this, id)
        val remote = Subscriptions.server(this, id)
        val current = local ?: remote
        val today = LocalDate.now()
        val form = column().apply { pad(20, 18); setBackgroundColor(night) }
        val header = form.put(row())
        header.put(logo(id), dp(30), dp(30))
        header.put(text(name, 18, ink, true), 0, weight = 1f, start = 10)
        if (current != null) {
            val source = if (local != null) "On this phone" else "From server"
            form.put(text("$source  ·  ${current.next(today).title}", 14, mint, true), top = 12)
        }
        form.put(text("Choose your billing date. Changes stay on this phone.", 14, dim), top = 10)
        lateinit var dialog: AlertDialog
        fun back() {
            if (fromList && !isFinishing && !isDestroyed && Store.host(this) == host) timeline()
        }
        fun save(plan: PlanDate?) {
            if (Store.host(this) != host || !Subscriptions.save(this, id, plan))
                Toast.makeText(this, "This account is no longer connected.", Toast.LENGTH_SHORT).show()
            render()
            back()
        }
        fun pick(kind: String) {
            dialog.dismiss()
            val initial = current?.date ?: today
            val picker = DatePickerDialog(this, dialogStyle, { _, year, month, day ->
                save(PlanDate(kind, LocalDate.of(year, month + 1, day)))
            }, initial.year, initial.monthValue - 1, initial.dayOfMonth)
            fun millis(date: LocalDate) = date.atStartOfDay(ZoneId.systemDefault()).toInstant().toEpochMilli()
            picker.datePicker.minDate = millis(LocalDate.of(2000, 1, 1))
            picker.datePicker.maxDate = millis(LocalDate.of(2199, 12, 31))
            picker.setTitle(if (kind == "monthly") "Monthly renewal" else "Subscription end")
            picker.setOnCancelListener { back() }
            picker.show()
            picker.getButton(AlertDialog.BUTTON_POSITIVE).setText(R.string.save_subscription_date)
            observe(picker)
        }
        form.put(button("Renews monthly", current?.kind != "ends") { pick("monthly") }, top = 18)
        form.put(button("Ends on a date", current?.kind == "ends") { pick("ends") }, top = 8)
        if (local != null) {
            val reset = if (remote == null) "Clear date" else "Use server date"
            form.put(button(reset) { dialog.dismiss(); save(null) }, top = 8)
        }
        dialog = AlertDialog.Builder(this, dialogStyle).setView(ScrollView(this).apply { addView(form) })
            .setNegativeButton("Cancel") { _, _ -> back() }.setOnCancelListener { back() }.show()
        observe(dialog)
    }
}
