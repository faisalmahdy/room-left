package io.github.faisalmahdy.roomleft

import android.app.Application
import android.text.format.DateFormat
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class OverviewPolicyTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val now = System.currentTimeMillis()
    private val hour = 60 * MINUTE
    private val twentyPercent = Capacity(1_000, 200)
    private val phone = DeviceSample(now, twentyPercent, listOf(disk(twentyPercent)))

    @Before fun connect() = Store.connect(app, syntheticHost())

    private fun disk(space: Capacity) = Disk("Internal", "Storage", space, false)
    private fun reading(left: Int, reset: Long? = now + 2 * hour, id: String = "codex") =
        Reading(id, providers.getValue(providerOf(id)), now, listOf(Quota("Session", left, reset, account = true)),
            null, null, null, availability = "ready")

    private fun Overview.assertQuiet() {
        assertNull(lowAI)
        assertNull(lowDevice)
        assertNull(reminder)
        assertFalse(ai.any { it.low })
        assertFalse(devices.any { it.lowRam || it.lowDisk })
    }

    @Test fun thresholdsAreStrictInAppAndWidget() {
        val laptop = WidgetPeer("pc", "Laptop", true, now, twentyPercent, disk(twentyPercent))
        for (widget in listOf(false, true)) {
            val normal = app.overview(now, listOf(reading(10), reading(87, id = "grok")),
                phone = phone, peers = listOf(laptop), widget = widget)
            normal.assertQuiet()
            assertEquals(2, normal.ai.size)
            assertEquals(2, normal.devices.size)

            val work = reading(9, now + MINUTE, "codex-work")
            val low = app.overview(now, listOf(work), widget = widget)
            assertEquals(work.id, low.lowAI?.id)
            assertTrue(low.ai.single().low)
            assertNull(low.reminder)

            val spent = reading(0, now + MINUTE)
            val empty = app.overview(now, listOf(work, spent), widget = widget)
            assertEquals(spent.id, empty.lowAI?.id)
            assertEquals(work.id, empty.reminder?.id)
            val blocked = app.overview(now, listOf(spent.copy(availability = "blocked")), widget = widget)
            assertEquals(spent.id, blocked.lowAI?.id)
            assertNull(blocked.reminder)
        }
    }

    @Test fun reminderWindowOpensAtOneHourAndClosesAtReset() {
        val row = reading(78, now + hour + 1)
        val before = app.overview(now, listOf(row))
        before.assertQuiet()
        assertEquals(now + 1, before.nextChange)
        assertEquals(row.id, app.overview(now + 1, listOf(row)).reminder?.id)
        val expiring = reading(78, now + 1)
        val last = app.overview(now, listOf(expiring))
        assertNotNull(last.reminder)
        assertEquals(now + 1, last.nextChange)
        app.overview(now + 1, listOf(expiring)).assertQuiet()
        app.overview(now, listOf(reading(0, now - 1), reading(85, null, "grok"))).assertQuiet()
    }

    @Test fun nearestUsableAccountWindowShowsRemainingAndTime() {
        val reset = now + 23 * MINUTE
        val work = reading(64, reset, "codex-work")
        val model = Quota("Model", 48, now + MINUTE)
        val choices = listOf(reading(32, now + 45 * MINUTE), work.copy(limits = listOf(model) + work.limits))
        for (widget in listOf(false, true)) {
            val result = app.overview(now, choices, widget = widget)
            val hint = requireNotNull(result.reminder)
            assertEquals(work.id, hint.id)
            val text = hint.value + " " + hint.label
            assertTrue(text, text.contains("64%"))
            val time = if (widget) DateFormat.format("HH:mm", reset) else remaining(reset, now)
            assertTrue(text, text.contains(time))
            assertNull(result.lowAI)
        }
    }

    @Test fun upcomingPoolNamesTheAllowanceAndPartialReportsDoNotPromiseUsableQuota() {
        val pool = Quota("Gemini", 55, now + MINUTE, pool = true)
        val row = reading(55, id = "antigravity").copy(limits = listOf(pool))
        val hint = requireNotNull(app.overview(now, listOf(row)).reminder)
        assertTrue(hint.label.contains("Gemini"))
        app.overview(now, listOf(row.copy(availability = "partial"))).assertQuiet()
        val exhausted = reading(0, now + MINUTE).copy(availability = "blocked")
        assertNull(app.overview(now, listOf(exhausted)).reminder)
    }

    @Test fun claudeRespectsTheSelectedWeeklyViewAcrossAccounts() {
        val model = Quota("Weekly · Fable", 3, now + MINUTE)
        val week = Quota("Weekly · All models", 61, now + 2 * hour, accountWeek = true)
        val work = reading(61, id = "claude-work").copy(limits = listOf(model, week))
        Store.setClaudeWeekly(app, true)
        app.overview(now, listOf(work)).assertQuiet()
        app.overview(now, listOf(work.copy(limits = listOf(model)))).assertQuiet()
        Store.setClaudeWeekly(app, false)
        assertEquals(work.id, app.overview(now, listOf(work)).lowAI?.id)
    }

    @Test fun unusableReadingsAndCreditAmountsNeverPrompt() {
        for (percent in listOf(4, 55)) {
            val row = reading(percent, now + MINUTE)
            for (unavailable in listOf(row.copy(checkedAt = now - FRESH - 1),
                row.copy(issue = "timeout"), row.copy(availability = "unknown"),
                row.copy(issue = "unsupported"))) {
                app.overview(now, listOf(unavailable)).assertQuiet()
            }
        }
        val credit = reading(70).copy(balance = "3", credits = 1, expiries = listOf(now + MINUTE))
        app.overview(now, listOf(credit), balance = Higgsfield(2.0, "Plan", now, null)).assertQuiet()
    }

    @Test fun endedSubscriptionsDoNotPrompt() {
        val row = reading(4, now + MINUTE)
        Store.prefs(app).edit().putString(row.id, "{}").apply()
        assertTrue(Subscriptions.save(app, row.id, PlanDate("ends", Subscriptions.today(now).minusDays(1))))
        app.overview(now, listOf(row)).assertQuiet()
        app.overview(now, listOf(reading(50, now + MINUTE))).assertQuiet()
    }

    @Test fun lowCapacityUsesUnroundedAvailableSpaceAndTheTightestResource() {
        val justBelow = Capacity(1_000, 199, free = 300)
        assertEquals(20, justBelow.availablePercent)
        val laptop = WidgetPeer("pc", "Laptop", true, now, twentyPercent, disk(justBelow))
        val lowDisk = app.overview(now, phone = phone, peers = listOf(laptop))
        assertEquals(laptop.id, lowDisk.lowDevice?.id)
        assertTrue(lowDisk.devices.single { it.id == laptop.id }.lowDisk)
        val lowPhone = phone.copy(memory = justBelow)
        val lowRam = app.overview(now, phone = lowPhone)
        assertTrue(lowRam.devices.single().lowRam)
        assertNull(requireNotNull(lowRam.lowDevice).id)
        val tighter = laptop.copy(disk = disk(Capacity(10_000, 900)))
        assertEquals(laptop.id, app.overview(now, phone = lowPhone, peers = listOf(tighter)).lowDevice?.id)
    }

    @Test fun staleOrUnconfirmedSamplesCannotTriggerAttention() {
        val old = now - LIVE_FOR - 1
        val full = Capacity(1_000, 0)
        val peer = WidgetPeer("pc", "Laptop", true, old, full, disk(full))
        val peers = listOf(peer, peer.copy(id = "offline", online = false, at = now),
            peer.copy(id = "unknown", online = null, at = now))
        app.overview(now, phone = phone.copy(at = old, memory = full), peers = peers).assertQuiet()
    }

    @Test fun freshnessDeadlinesRemoveAlertsWithoutNewReadings() {
        val row = reading(6).copy(checkedAt = now - FRESH + 1)
        val sample = phone.copy(at = now - LIVE_FOR, memory = Capacity(100, 4))
        val active = app.overview(now, listOf(row), phone = sample)
        assertNotNull(active.lowAI)
        assertNotNull(active.lowDevice)
        assertEquals(now + 1, active.nextChange)
        val afterDevice = app.overview(now + 1, listOf(row), phone = sample)
        assertNull(afterDevice.lowDevice)
        assertNotNull(afterDevice.lowAI)
        assertEquals(now + 2, afterDevice.nextChange)
        app.overview(now + 2, listOf(row), phone = sample).assertQuiet()
    }
}
