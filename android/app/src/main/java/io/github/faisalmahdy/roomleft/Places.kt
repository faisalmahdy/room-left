package io.github.faisalmahdy.roomleft

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import org.json.JSONObject

/** Local only. A slot's display number can change when a sibling is added or removed. */
internal object Places {
    private const val PREFIX = "place:"
    private const val DAY = 24 * 60 * MINUTE
    private const val CHANNEL = "returns"
    private val whitespace = Regex("[\\p{Cc}\\p{Z}]+")
    const val MAX = 140

    internal data class Note(val text: String, val nickname: String?, val checkedAt: Long,
                             val alert: Boolean, val returnedAt: Long = 0)

    fun clean(input: String): String {
        val line = input.replace(whitespace, " ").trim()
        return line.take(line.offsetByCodePoints(0, minOf(MAX, line.codePointCount(0, line.length))))
    }

    // Keeping notes alongside readings makes disconnect's clear() atomic for both.
    private fun prefs(context: Context) = context.getSharedPreferences("roomleft", Context.MODE_PRIVATE)
    private fun ids(context: Context) = prefs(context).all.keys.filter { it.startsWith(PREFIX) }
        .map { it.removePrefix(PREFIX) }

    private fun save(context: Context, id: String, note: Note) {
        val data = JSONObject().put("text", note.text).put("label", note.nickname)
            .put("checkedAt", note.checkedAt).put("alert", note.alert).put("returnedAt", note.returnedAt)
        prefs(context).edit().putString(PREFIX + id, data.toString()).apply()
    }

    fun forget(context: Context, id: String) {
        prefs(context).edit().remove(PREFIX + id).apply()
        context.getSystemService(NotificationManager::class.java)?.cancel(PREFIX + id, 1)
    }

    fun clear(context: Context) = ids(context).forEach { forget(context, it) }

    fun get(context: Context, row: Reading, now: Long): Note? {
        val raw = prefs(context).getString(PREFIX + row.id, null) ?: return null
        val note = runCatching {
            val obj = JSONObject(raw)
            Note(obj.getString("text"), obj.opt("label") as? String, obj.getLong("checkedAt"),
                obj.getBoolean("alert"), obj.getLong("returnedAt"))
        }.getOrNull()
        if (note == null || note.nickname != row.nickname || row.issue in setOf("signed_out", "missing") ||
            note.returnedAt != 0L && now - note.returnedAt >= DAY) {
            forget(context, row.id)
            return null
        }
        return note
    }

    fun returned(context: Context, row: Reading, now: Long): String? =
        get(context, row, now)?.takeIf { it.returnedAt != 0L }?.text

    fun blocked(row: Reading, now: Long) = row.fresh(now) && row.availability == "blocked" &&
        row.limits.isNotEmpty() && (row.blockedUntil?.let { it > now } ?: row.limits.all { it.active(now) })

    fun hold(context: Context, row: Reading, input: String, alert: Boolean, now: Long): Boolean {
        val text = clean(input)
        if (text.isEmpty() || !blocked(row, now)) return false
        save(context, row.id, Note(text, row.nickname, row.checkedAt, alert))
        return true
    }

    /** Only called for an accepted server snapshot. Clocks and error fallbacks cannot trigger a return. */
    fun settle(context: Context, rows: List<Reading>, now: Long = System.currentTimeMillis()) {
        for (id in ids(context)) {
            val row = rows.find { it.id == id }
            if (row == null) {
                forget(context, id)
                continue
            }
            val note = get(context, row, now) ?: continue
            if (row.checkedAt <= note.checkedAt) continue
            val back = when {
                blocked(row, now) -> 0L
                row.ready(now) -> note.returnedAt.takeIf { it != 0L } ?: now
                else -> continue
            }
            save(context, id, note.copy(checkedAt = row.checkedAt, returnedAt = back))
            if (back == note.returnedAt) continue
            if (back == 0L) context.getSystemService(NotificationManager::class.java)?.cancel(PREFIX + id, 1)
            else if (note.alert) notifyReturn(context, id)
        }
    }

    fun needsPermission(context: Context) = Build.VERSION.SDK_INT >= 33 &&
        context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED

    private fun notifyReturn(context: Context, id: String) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (needsPermission(context) || !manager.areNotificationsEnabled()) return
        manager.createNotificationChannel(NotificationChannel(CHANNEL, "Ready again",
            NotificationManager.IMPORTANCE_DEFAULT))
        val intent = Intent(context, MainActivity::class.java).setAction("roomleft.return.$id")
            .putExtra(RoomWidget.ACCOUNT, id)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val tap = PendingIntent.getActivity(context, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        // No note or nickname in the notification, even when the screen is unlocked.
        val notification = Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_tide)
            .setContentTitle(providers.getValue(providerOf(id)) + " is back")
            .setContentText("Open Room Left to pick up where you left off.")
            .setVisibility(Notification.VISIBILITY_SECRET)
            .setTimeoutAfter(DAY).setAutoCancel(true).setContentIntent(tap).build()
        try {
            manager.notify(PREFIX + id, 1, notification)
        } catch (_: SecurityException) {
            // Permission changed during sync. The returned note is still available in the app.
        }
    }
}
