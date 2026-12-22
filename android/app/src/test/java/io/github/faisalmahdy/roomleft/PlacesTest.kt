package io.github.faisalmahdy.roomleft

import android.Manifest
import android.app.AlertDialog
import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import android.view.View
import android.view.ViewGroup
import android.widget.CheckBox
import android.widget.EditText
import android.widget.TextView
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class PlacesTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val manager get() = app.getSystemService(NotificationManager::class.java)!!
    private val now = System.currentTimeMillis()
    private val host = "demo.tail123.ts.net:8443"
    private val stopped = Reading("codex-work", "Codex 2", now, listOf(Quota("Session", 0, now + MINUTE)),
        null, null, null, availability = "blocked", nickname = "Paper")
    private val ready = stopped.copy(checkedAt = now + MINUTE, availability = "ready",
        limits = listOf(Quota("Session", 90, null)))

    @Test fun oneLineCountsUnicodeCodePoints() {
        assertEquals("fix flaky test", Places.clean(" fix\n\tflaky\u0000test  "))
        assertEquals("🚲".repeat(140), Places.clean("🚲".repeat(150)))
        assertFalse(Places.hold(app, stopped, "\t ", false, now))
        assertFalse(Places.hold(app, ready, "already ready", false, now))
        assertFalse(Places.hold(app, stopped, "due", false, now + MINUTE))
    }

    @Test fun noReturnOnClockErrorOldReadingOrAnotherAccount() {
        val main = ready.copy(id = "codex", nickname = null)
        assertTrue(Places.hold(app, stopped, "step 3", false, now))
        val later = now + 2 * MINUTE
        for (row in listOf(stopped, ready.copy(issue = "timeout"), ready.copy(checkedAt = now),
                ready.copy(availability = "unknown"), ready.copy(limits = listOf(Quota("Session", 90, later))))) {
            Places.settle(app, listOf(main, row), later)
            assertNull(Places.returned(app, row, later))
            assertNull(Places.get(app, main, later))
        }
        Places.settle(app, listOf(ready), later + FRESH)
        assertNull(Places.returned(app, ready, later + FRESH))
        val back = ready.copy(checkedAt = later + FRESH, availability = "partial", accountNumber = 1)
        Places.settle(app, listOf(back), back.checkedAt)
        assertEquals("step 3", Places.returned(app, back, back.checkedAt))
        assertEquals(0, manager.activeNotifications.size)
    }

    @Test fun reblockedNoteReturnsAgainAndExpiresOneDayAfterReturn() {
        Places.hold(app, stopped, "check", false, now)
        Places.settle(app, listOf(ready), ready.checkedAt)
        assertEquals("check", Places.returned(app, ready, ready.checkedAt))
        val again = stopped.copy(checkedAt = now + 2 * MINUTE, limits = listOf(Quota("Weekly", 0, null)))
        Places.settle(app, listOf(again), again.checkedAt)
        assertNull(Places.returned(app, again, again.checkedAt))
        Places.settle(app, listOf(ready), again.checkedAt)
        assertNull(Places.returned(app, again, again.checkedAt))
        val back = ready.copy(checkedAt = now + 3 * MINUTE)
        Places.settle(app, listOf(back), back.checkedAt)
        Places.settle(app, listOf(back.copy(checkedAt = now + 4 * MINUTE)), now + 4 * MINUTE)
        val expiry = back.checkedAt + 24 * 60 * MINUTE
        assertEquals("check", Places.returned(app, back, expiry - 1))
        assertNull(Places.get(app, back, expiry))
    }

    @Test fun removeSignOutAndRenameForgetButTransientFailuresKeep() {
        for (rows in listOf(emptyList(), listOf(ready.copy(issue = "signed_out")),
                listOf(ready.copy(issue = "missing")), listOf(ready.copy(nickname = "Other")))) {
            Places.hold(app, stopped, "work", false, now)
            Places.settle(app, listOf(stopped.copy(issue = "timeout")), now)
            assertEquals("work", Places.get(app, stopped, now)?.text)
            Places.settle(app, rows, ready.checkedAt)
            assertNull(Places.get(app, stopped, ready.checkedAt))
        }
    }

    @Test fun onlyAcceptedSnapshotSettlesAndDisconnectForgets() {
        Store.connect(app, host)
        Places.hold(app, stopped, "check result", false, now)
        val back = JSONObject("""{"label":"Paper","availability":"ready","limits":[{"label":"Weekly","left":80}]}""")
            .put("checkedAt", now + 1)
        Store.finish(app, "other.tail123.ts.net:8443", mapOf(stopped.id to back), null)
        assertNull(Places.returned(app, stopped, now))
        Store.finish(app, host, mapOf(stopped.id to back), null)
        assertEquals("check result", Places.returned(app, ready, now))
        Store.connect(app, "")
        assertNull(Places.get(app, stopped, now))
    }

    @Test fun optInAlertOpensExactAccountWithoutPublishingNoteOrNickname() {
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        Places.hold(app, stopped, "secret draft", true, now)
        Places.settle(app, listOf(ready), ready.checkedAt)
        val alert = manager.activeNotifications.single().notification
        assertEquals(Notification.VISIBILITY_SECRET, alert.visibility)
        assertFalse(alert.extras.toString().contains("secret draft"))
        assertFalse(alert.extras.toString().contains("Paper"))
        assertEquals(stopped.id, shadowOf(alert.contentIntent).savedIntent.getStringExtra(RoomWidget.ACCOUNT))
        manager.cancelAll()
        Places.settle(app, listOf(ready.copy(checkedAt = now + 2 * MINUTE)), now + 2 * MINUTE)
        assertEquals(0, manager.activeNotifications.size)
        Places.forget(app, stopped.id)
        assertNull(Places.get(app, ready, now + 2 * MINUTE))
    }

    @Test fun deniedPermissionStillReturnsNoteInApp() {
        shadowOf(app).denyPermissions(Manifest.permission.POST_NOTIFICATIONS)
        Places.hold(app, stopped, "work", true, now)
        Places.settle(app, listOf(ready), ready.checkedAt)
        assertEquals("work", Places.returned(app, ready, ready.checkedAt))
        assertEquals(0, manager.activeNotifications.size)
    }

    private fun View.labels(): List<TextView> = when (this) {
        is TextView -> listOf(this)
        is ViewGroup -> (0 until childCount).flatMap { getChildAt(it).labels() }
        else -> emptyList()
    }

    @Test fun cardSavesPrivatelyByDefaultAndRejectsAnAccountChangedDuringEditing() {
        Store.connect(app, host)
        Store.setAutomatic(app, false)
        val blocked = JSONObject("""{"label":"Paper","availability":"blocked","limits":[{"label":"Weekly","left":0}]}""")
            .put("checkedAt", now)
        Store.finish(app, host, mapOf(stopped.id to blocked), null)
        val controller = Robolectric.buildActivity(MainActivity::class.java).setup()
        lateinit var dialog: AlertDialog
        fun controls() = Places.controls(controller.get(), stopped, now, { dialog = it }) {}!!.labels()
        controls().first { it.text == "Hold my place" }.performClick()
        val inputs = dialog.window!!.decorView.labels()
        assertFalse(inputs.filterIsInstance<CheckBox>().single().isChecked)
        inputs.filterIsInstance<EditText>().single().setText("  fix    draft  ")
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).performClick()
        assertEquals("fix draft", Places.get(app, stopped, now)?.text)
        controls().first { it.text == "Edit" }.performClick()
        Store.finish(app, host, mapOf(stopped.id to blocked.put("label", "Next")), null)
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).performClick()
        assertNull(Places.get(app, stopped, now))
        controller.pause().stop().destroy()
    }
}
