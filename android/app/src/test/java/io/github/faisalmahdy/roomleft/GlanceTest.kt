package io.github.faisalmahdy.roomleft

import android.app.Application
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class GlanceTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val now = System.currentTimeMillis()
    private val hour = 60 * MINUTE
    private val day = 24 * hour
    private val roomy = Capacity(1_000, 600)
    private val phone = DeviceSample(now, roomy, listOf(Disk("Internal", "Storage", roomy, false)))

    @Before fun connect() = Store.connect(app, syntheticHost())

    private fun week(left: Int, resetIn: Long, label: String = "Weekly") =
        Quota(label, left, now + resetIn, accountWeek = true, startAt = now + resetIn - 7 * day)
    private fun session(left: Int, resetIn: Long) =
        Quota("5-hour", left, now + resetIn, startAt = now + resetIn - 5 * hour, account = true)
    private fun reading(id: String, vararg limits: Quota) =
        Reading(id, providers.getValue(providerOf(id)), now, limits.toList(), null, null, null, availability = "ready")

    private fun look(rows: List<Reading>, sample: DeviceSample? = phone, peers: List<WidgetPeer> = emptyList(),
                     busy: Boolean = false, plans: (String) -> PlanEvent? = { null }): Glance {
        val data = app.overview(now, rows, null, sample, peers, plans = plans)
        return app.glance(now, rows, data, busy, plans)
    }

    @Test fun useFirstNamesTheAccountAboutToLoseTheMostRoom() {
        // A week with a day to go and 80% left wastes far more than one that just began.
        val spare = reading("codex", session(90, hour), week(80, day))
        val fresh = reading("grok", week(95, 6 * day + 12 * hour))
        val result = look(listOf(fresh, spare))
        assertEquals("codex", result.first)
        assertEquals("Use Codex first", result.verdict.title)
        assertEquals("Codex", result.verdict.key)
        assertEquals(Tone.GOOD, result.verdict.tone)
        assertEquals("codex", result.verdict.id)
        assertEquals("Refills tomorrow, mostly unused.", result.verdict.detail)
        assertEquals(2, result.ready)
        assertEquals(2, result.total)

        val partly = look(listOf(reading("codex", week(60, day))))
        assertEquals("Refills tomorrow, partly unused.", partly.verdict.detail)
        // 25 points over an even pace is the line. A session never counts, however full.
        assertNull(look(listOf(reading("codex", week(38, day)))).first)
        assertEquals("codex", look(listOf(reading("codex", week(40, day)))).first)
        assertNull(look(listOf(reading("codex", session(100, hour)))).first)
        val model = Quota("Weekly · Fable", 90, now + day, startAt = now - 6 * day)
        assertNull(look(listOf(reading("claude", model))).first)
    }

    @Test fun useFirstNeedsAnAccountThatWorksNow() {
        val full = week(90, day)
        fun first(row: Reading, plans: (String) -> PlanEvent? = { null }) = look(listOf(row), plans = plans).first
        assertEquals("codex", first(reading("codex", full)))
        assertNull(first(reading("codex", full).copy(availability = "blocked", blockedUntil = now + hour)))
        assertNull(first(reading("codex", full).copy(availability = "unknown")))
        assertNull(first(reading("codex", full).copy(issue = "timeout")))
        assertNull(first(reading("codex", full).copy(checkedAt = now - day)))
        assertNull(first(reading("codex", full, session(4, hour))))
        assertNull(first(reading("codex", full)) { PlanEvent(Subscriptions.today(now).minusDays(1), -1, false) })
        // A saved reading still advises, and says that it is not current.
        val saved = look(listOf(reading("codex", full).copy(checkedAt = now - hour)))
        assertEquals("codex", saved.first)
        assertEquals("Refills tomorrow, was mostly unused.", saved.verdict.detail)
        assertNull(saved.ready)
    }

    @Test fun troubleComesInTheOrderItCanBeActedOn() {
        val back = now + 48 * MINUTE
        val out = reading("codex", session(0, 48 * MINUTE), week(50, 4 * day))
            .copy(availability = "blocked", blockedUntil = back)
        val low = reading("grok", week(6, 3 * day))
        val fine = reading("antigravity", week(50, 4 * day))
        val result = look(listOf(low, fine, out))
        assertEquals("Codex is back at ${app.clock(back)}", result.verdict.title)
        assertEquals(app.clock(back), result.verdict.key)
        assertEquals(Tone.BAD, result.verdict.tone)
        assertEquals("codex", result.verdict.id)
        assertEquals("Grok is down to 6%. The rest has room.", result.verdict.detail)
        assertEquals(2, result.ready)
        assertNull(result.first)

        val alone = look(listOf(low))
        assertEquals("Grok is down to 6%", alone.verdict.title)
        assertEquals("6%", alone.verdict.key)
        val failed = look(listOf(low, fine.copy(issue = "signed_out", limits = emptyList())))
        assertEquals("Antigravity needs a look", failed.verdict.title)
        assertEquals(Tone.WARN, failed.verdict.tone)
        val later = look(listOf(out.copy(blockedUntil = now + 3 * day,
            limits = listOf(week(0, 3 * day)))))
        assertTrue(later.verdict.title, later.verdict.title.startsWith("Codex is out until "))
    }

    @Test fun aSyncOutageIsNotAFaultOfAnyAccount() {
        val row = reading("codex", week(50, 4 * day))
        Store.finish(app, Store.host(app), null, "offline")
        val result = look(listOf(row.copy(issue = "offline")))
        // Nothing is blamed, and nothing old is passed off as how things are now.
        assertEquals("Saved readings", result.verdict.title)
        assertEquals("Refresh for a current look.", result.verdict.detail)
        assertNull(result.verdict.id)
        assertNull(result.ready)
    }

    @Test fun devicesSpeakWhenTheyAreTight() {
        val tight = Capacity(1_000, 80)
        val laptop = WidgetPeer("pc", "Laptop", true, now, tight, Disk("C:", "NTFS", roomy, false), "windows", 93.4)
        val result = look(listOf(reading("codex", week(50, 4 * day))), peers = listOf(laptop))
        assertEquals("Laptop is low on memory", result.verdict.title)
        assertEquals("low on memory", result.verdict.key)
        assertEquals(Tone.WARN, result.verdict.tone)
        assertTrue(result.verdict.device)
        assertEquals("The rest has room.", result.verdict.detail)
        val disk = laptop.copy(memory = roomy, disk = Disk("C:", "NTFS", tight, false))
        assertEquals("Laptop is low on disk", look(emptyList(), peers = listOf(disk)).verdict.title)

        // The widget and the phone read the same row. CPU says nothing once the reading is old.
        val data = app.overview(now, emptyList(), null, phone, listOf(laptop))
        assertEquals(listOf(null, 93), data.devices.map { it.cpu })
        val old = app.overview(now, emptyList(), null, phone, listOf(laptop.copy(at = now - LIVE_FOR - 1)))
        assertNull(old.devices.last().cpu)
    }

    @Test fun nothingKnownAsksForARefreshAndQuietSaysSo() {
        val unknown = look(emptyList(), sample = null)
        assertEquals("Refresh to see your room", unknown.verdict.title)
        assertEquals("Checking…", look(emptyList(), sample = null, busy = true).verdict.title)
        val quiet = look(emptyList())
        assertEquals("Plenty of room", quiet.verdict.title)
        assertEquals("Nothing needs you.", quiet.verdict.detail)
        assertNull(quiet.ready)
        val next = now + 2 * hour
        val calm = look(listOf(reading("codex", session(70, 2 * hour), week(50, 4 * day))))
        assertEquals("Next: Codex 5-hour refills, ${app.clock(next)}.", calm.verdict.detail)
    }

    @Test fun todayListsReturnsRefillsAndExpiringCreditsInOrder() {
        val back = now + 48 * MINUTE
        val codex = reading("codex", session(0, 48 * MINUTE), week(74, 3 * day))
            .copy(availability = "blocked", blockedUntil = back, credits = 2,
                expiries = listOf(now + 3 * hour, now + 3 * hour, now + 2 * day))
        val claude = reading("claude", session(68, 2 * hour), week(43, 23 * hour, "Weekly · All models"),
            Quota("Weekly · Fable", 9, now + 23 * hour))
        val result = look(listOf(claude, codex))
        assertEquals(listOf("Codex is back", "Claude 5-hour refills", "2 Codex reset credits expire",
            "Claude Weekly · All models, Weekly · Fable refill"), result.today.map { it.text })
        assertEquals(listOf(back, now + 2 * hour, now + 3 * hour, now + 23 * hour), result.today.map { it.at })
        assertEquals(listOf(false, false, true, false), result.today.map { it.warn })
        assertEquals(listOf("codex", "claude", "codex", "claude"), result.today.map { it.id })

        // A reset time stays true after the reading ages. A day later it is gone.
        val saved = claude.copy(checkedAt = now - 2 * hour)
        assertEquals(2, look(listOf(saved)).today.size)
        assertTrue(look(listOf(claude.copy(checkedAt = now - day))).today.isEmpty())
        assertTrue(look(listOf(reading("grok", week(50, 2 * day)))).today.isEmpty())
    }

    @Test fun weekMarksLongWindowsAndPlanDatesOnTheirDay() {
        val today = Subscriptions.today(now)
        val codex = reading("codex", session(50, hour), week(50, 3 * day))
        val claude = reading("claude", week(60, 5 * day, "Weekly · All models"),
            Quota("Weekly · Fable", 9, now + 2 * day, startAt = now - 5 * day))
        val undated = reading("grok", Quota("Weekly", 70, now + 2 * day, account = true))
        val plans = { id: String ->
            when (id) {
                "codex" -> PlanEvent(today.plusDays(4), 4, false)
                "claude" -> PlanEvent(today.plusDays(7), 7, true)
                "grok" -> PlanEvent(today.plusDays(9), 9, true)
                else -> null
            }
        }
        val result = look(listOf(claude, codex, undated), plans = plans)
        assertEquals((0L..7L).map { today.plusDays(it) }, result.week.map { it.date })
        fun marks(at: Long) = result.week.single { it.date == Subscriptions.today(at) }.marks
        assertEquals(listOf(DayMark("codex", "Codex refills")), marks(now + 3 * day).filterNot { it.text.endsWith("ends") })
        assertEquals(listOf(DayMark("claude", "Claude refills")), marks(now + 5 * day))
        // The model's own week and the session are not the account's refill.
        assertEquals(listOf(DayMark("grok", "Grok refills")), marks(now + 2 * day))
        assertTrue(result.week.first().marks.isEmpty())
        assertEquals(DayMark("codex", "Codex ends", true), result.week[4].marks.last())
        assertEquals(DayMark("claude", "Claude renews"), result.week[7].marks.last())
        assertFalse(result.week.flatMap { it.marks }.any { it.id == "grok" && it.text.endsWith("renews") })
        assertEquals("Codex ends ${today.plusDays(4).dayOfWeek.getDisplayName(java.time.format.TextStyle.FULL, java.util.Locale.getDefault())}",
            look(listOf(reading("codex", week(50, 3 * day))), plans = plans).verdict.title)
    }

    @Test fun blockedRowsCarryTheWaitForThePhone() {
        val back = now + 48 * MINUTE
        val out = reading("codex", session(0, 48 * MINUTE), week(50, 4 * day))
            .copy(availability = "blocked", blockedUntil = back)
        for (widget in listOf(false, true)) {
            val row = app.overview(now, listOf(out), null, phone, widget = widget).ai.single()
            assertTrue(row.out)
            assertTrue(row.soon)
            assertEquals(84, row.elapsed)
            assertEquals("0%", row.value)
            // The session that blocks is also the lowest limit, so both columns name the same moment.
            assertEquals(row.reset, row.back)
            if (!widget) assertEquals(remaining(back, now), row.back)
        }
        val fine = app.overview(now, listOf(reading("codex", session(70, 3 * hour))), null, phone).ai.single()
        assertFalse(fine.out)
        assertFalse(fine.soon)
        assertNull(fine.back)
        assertNull(fine.elapsed)
        assertEquals("Codex", fine.title)
        val weekly = reading("claude", week(43, 2 * day, "Weekly · All models"))
        val claude = app.overview(now, listOf(weekly), null, phone).ai.single()
        assertEquals("Claude · Weekly", claude.name)
        assertEquals("Claude", claude.title)
        assertTrue(app.overview(now, listOf(reading("codex", session(70, 30 * MINUTE))), null, phone).ai.single().soon)
    }
}
