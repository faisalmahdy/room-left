package io.github.faisalmahdy.roomleft

import android.app.ActivityManager
import android.app.Application
import android.app.job.JobScheduler
import android.os.Environment
import android.os.Looper
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.util.concurrent.PausedExecutorService
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowStatFs
import java.io.ByteArrayOutputStream
import java.net.URL
import java.security.cert.Certificate
import java.util.concurrent.TimeUnit
import javax.net.ssl.HttpsURLConnection

private const val GIB = 1L shl 30
internal const val FEED = """{"version":1,"selfId":"server","viewerId":"phone","generatedAt":100000,
    "devices":[
        {"id":"phone","os":"android","name":"my-phone","online":true,"sample":null},
        {"id":"pc","os":"windows","name":"studio","online":true,"sample":{"at":54999,
          "memory":null,"disks":[{"name":"C:","format":"NTFS","removable":false,"total":128849018880,"available":10737418240}]}},
        {"id":"offline","os":"iOS","name":"ipad","online":false,"lastSeen":40000,
          "sample":{"at":99999,"memory":{"total":4294967296,"available":2147483648},"disks":[]}},
        {"id":"server","os":"linux","name":"home","online":true,"lastSeen":null,
          "sample":{"at":55000,"memory":{"total":17179869184,"available":8589934592},
            "swap":{"total":4294967296,"available":3221225472},
            "disks":[{"name":"/","format":"ext4","removable":false,"total":107374182400,"free":32212254720,"available":21474836480}]}},
        {"id":"mac","os":"macOS","name":"laptop","online":true,"sample":null}
    ]}"""

internal fun syntheticHost(label: String = "test") = requireNotNull(Store.normalize("$label.example.ts.net"))

internal fun syntheticPhone() = DeviceSample(123456, Capacity(8 * GIB, 3 * GIB),
    listOf(Disk("Internal", "Storage", Capacity(128 * GIB, 9 * GIB), false)))

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class CapacityTest {
    private val app: Application get() = RuntimeEnvironment.getApplication()
    private val host = syntheticHost()
    private val main get() = shadowOf(Looper.getMainLooper())

    @Test fun readsDeviceCountersAndDistinguishesReservedFromUsed() {
        val info = ActivityManager.MemoryInfo().apply {
            totalMem = 8 * GIB
            availMem = 3 * GIB
        }
        shadowOf(app.getSystemService(ActivityManager::class.java)).setMemoryInfo(info)
        val blocks = (GIB / ShadowStatFs.BLOCK_SIZE).toInt()
        ShadowStatFs.registerStats(Environment.getDataDirectory(), 128 * blocks, 12 * blocks, 9 * blocks)
        val phone = phoneSample(app)
        assertEquals(Capacity(8 * GIB, 3 * GIB), phone.memory)
        val disk = phone.disks.single()
        assertEquals(Capacity(128 * GIB, 9 * GIB, 12 * GIB), disk.space)
        assertEquals(116 * GIB, disk.space.used)
        val report = JSONObject(requireNotNull(phoneReport(phone)).toString(Charsets.UTF_8))
        assertEquals(disk.space.free, report.getJSONArray("disks").getJSONObject(0).getLong("free"))
        assertTrue(disk.space.low(disk = true))
        assertFalse(phone.memory!!.low(disk = false))
        assertEquals(38, phone.memory.availablePercent)
        assertEquals("<0.1 GiB", gib(1))
        assertTrue(Capacity(10, 1).low(disk = false))
        assertFalse(Capacity(1000, 101).low(disk = false))
        assertTrue(Capacity(1000, 150).low(disk = true))
        assertFalse(Capacity(1000, 151).low(disk = true))
        assertTrue(Capacity(1000, 50).critical)
        assertFalse(Capacity(1000, 51).critical)
    }

    @Test fun viewerIsHiddenAndFreshnessUsesServerTimeWithOfflineTakingPriority() {
        val result = decodeDevices(FEED)
        val devices = result.devices.associateBy { it.id }
        assertEquals(4, devices.size)
        assertFalse("phone" in devices)
        assertEquals(result.selfId, result.devices.first().id)
        val server = devices.getValue("server")
        assertEquals(DeviceStatus.LIVE, server.status(result.generatedAt))
        assertEquals(DeviceStatus.STALE, server.status(result.generatedAt + 1))
        assertEquals(DeviceStatus.STALE, server.status(54_999))
        assertEquals(DeviceStatus.STALE, devices.getValue("pc").status(result.generatedAt))
        assertEquals(DeviceStatus.OFFLINE, devices.getValue("offline").status(result.generatedAt))
        assertEquals(DeviceStatus.AWAITING, devices.getValue("mac").status(result.generatedAt))
        assertEquals(70 * GIB, server.sample!!.disks.single().space.used)
        assertEquals(3 * GIB, server.sample.swap!!.available)
        assertNull(devices.getValue("pc").sample!!.memory)
    }

    @Test fun rejectsUnknownVersionsUnsafeNamesInvalidCountsAndOversizedArrays() {
        for ((field, bad) in listOf(
            "\"version\":1" to "\"version\":2", "\"version\":1" to "\"version\":\"1\"",
            "\"generatedAt\":100000" to "\"generatedAt\":-5",
            "\"viewerId\":\"phone\"" to "\"viewerId\":null", "\"id\":\"mac\"" to "\"id\":\"pc\"",
            "\"online\":true" to "\"online\":\"true\"",
            "\"studio\"" to "\"user@example.test\"", "\"studio\"" to "\"app\\u202ehost\"",
            "\"C:\"" to "\"/private/files\"", "\"NTFS\"" to "\"john@example\"",
            "17179869184" to "9007199254740992", "17179869184" to "0",
            "17179869184" to "17179869184.0", "8589934592" to "-1",
            "8589934592" to "17179869185", "32212254720" to "21474836479",
            "\"available\":8589934592" to "\"available\":1,\"available\":2"
        )) {
            val body = FEED.replace(field, bad)
            assertNotEquals(FEED, body)
            assertThrows(bad, Exception::class.java) { decodeDevices(body) }
        }
        assertThrows(Exception::class.java) { decodeDevices(FEED + "{}") }
        val single = """{"name":"Disk","format":"Storage","removable":false,"total":9,"available":1}"""
        assertThrows(Exception::class.java) {
            decodeDevices(FEED.replace("\"disks\":[]", "\"disks\":[" + List(33) { single }.joinToString() + "]"))
        }
        val many = List(129) { """{"id":"n$it","os":"linux","name":"node","online":true}""" }
        assertThrows(Exception::class.java) {
            decodeDevices(FEED.substringBefore("\"devices\"") + "\"devices\":[" + many.joinToString() + "]}")
        }
    }

    @Test fun processorLoadIsReadOnlyAsAShareAndNeverSentFromThisPhone() {
        fun load(value: String) = decodeDevices(FEED.replace("\"at\":55000,", "\"at\":55000,\"cpu\":$value,"))
            .devices.single { it.id == "server" }.sample!!.cpu
        // Older servers send none. That is a missing figure, not an idle machine.
        assertNull(decodeDevices(FEED).devices.single { it.id == "server" }.sample!!.cpu)
        assertNull(load("null"))
        assertEquals(37.5, load("37.5")!!, 0.0)
        assertEquals(0.0, load("0")!!, 0.0)
        assertEquals(100.0, load("100")!!, 0.0)
        for (bad in listOf("-0.1", "100.1", "\"50\"", "true", "[50]", "{}"))
            assertThrows(bad, Exception::class.java) { load(bad) }
        val report = requireNotNull(phoneReport(syntheticPhone().copy(cpu = 50.0))).toString(Charsets.UTF_8)
        assertFalse(JSONObject(report).has("cpu"))
    }

    @Test fun serverAndViewerMustBeDistinctUniqueMembersOfTheRoster() {
        for (invalid in listOf(
            FEED.replace("\"viewerId\":\"phone\"", "\"viewerId\":\"server\""),
            FEED.replace("\"selfId\":\"server\"", "\"selfId\":\"missing\""),
            FEED.replace("\"viewerId\":\"phone\"", "\"viewerId\":\"missing\""),
            FEED.replace("\"id\":\"mac\"", "\"id\":\"phone\""),
            FEED.replace("\"id\":\"mac\"", "\"id\":\"server\"")
        )) assertThrows(IllegalArgumentException::class.java) { decodeDevices(invalid) }
    }

    @Test fun acceptsLiveRamOnlyReportFromIos() {
        val packet = decodeDevices(FEED.replace("\"online\":false", "\"online\":true"))
        val tablet = packet.devices.single { it.os == "iOS" }
        assertEquals(DeviceStatus.LIVE, tablet.status(packet.generatedAt))
        assertEquals(Capacity(4 * GIB, 2 * GIB), tablet.sample!!.memory)
        assertTrue(tablet.sample.disks.isEmpty())
    }

    @Test fun uploadsOnlyWhitelistedCountersWithFixedContentLength() {
        val phone = syntheticPhone().copy(disks = listOf(Disk("/private/files", "local-model",
            Capacity(128 * GIB, 9 * GIB, 12 * GIB), true)), swap = Capacity(4096, 0))
        val requests = mutableListOf<Probe>()
        val client = CapacityClient { url -> Probe(url, 204).also { requests.add(it) } }
        client.put(host, phone) { true }
        val upload = requests.single()
        val bytes = upload.written.toByteArray()
        assertEquals("https://$host/v1/capacity", upload.url.toString())
        assertEquals("PUT", upload.requestMethod)
        assertEquals("application/json", upload.getRequestProperty("Content-Type"))
        assertEquals("RoomLeft", upload.getRequestProperty("User-Agent"))
        assertEquals(setOf("Content-Type", "User-Agent", "Accept"), upload.requestProperties.keys)
        assertTrue(upload.doOutput)
        assertFalse(upload.instanceFollowRedirects)
        assertFalse(upload.useCaches)
        assertTrue(upload.connectTimeout in 1..5000 && upload.readTimeout in 1..5000)
        assertTrue(upload.closed)
        assertEquals(bytes.size, upload.length)
        assertTrue(bytes.size < 16 * 1024)
        val data = JSONObject(bytes.toString(Charsets.UTF_8))
        assertEquals(setOf("version", "memory", "disks"), data.keys().asSequence().toSet())
        assertEquals(1, data.getInt("version"))
        val ram = data.getJSONObject("memory")
        assertEquals(2, ram.length())
        assertEquals(8 * GIB, ram.getLong("total"))
        assertEquals(3 * GIB, ram.getLong("available"))
        val disks = data.getJSONArray("disks")
        assertEquals(1, disks.length())
        val disk = disks.getJSONObject(0)
        assertEquals(6, disk.length())
        assertEquals("Internal", disk.getString("name"))
        assertEquals("Storage", disk.getString("format"))
        assertEquals(128 * GIB, disk.getLong("total"))
        assertEquals(9 * GIB, disk.getLong("available"))
        assertEquals(12 * GIB, disk.getLong("free"))
        val noReserve = JSONObject(requireNotNull(phoneReport(syntheticPhone())).toString(Charsets.UTF_8))
        assertFalse(noReserve.getJSONArray("disks").getJSONObject(0).has("free"))
        assertFalse(disk.getBoolean("removable"))
        assertNull(phoneReport(phone.copy(memory = null)))
        assertNull(phoneReport(phone.copy(disks = emptyList())))
        assertThrows(Exception::class.java) { client.put(host, phone) { false } }
        assertThrows(Exception::class.java) { client.get("$host/not-an-origin") { true } }
        assertEquals(1, requests.size)
    }

    @Test fun boundedGetRejectsRedirectsUnexpectedContentAndOversizedBodies() {
        fun get(status: Int, body: String, length: Long = -1, type: String = "application/json"): Devices {
            lateinit var connection: Probe
            val client = CapacityClient { url -> Probe(url, status, body, type, length).also { connection = it } }
            return try { client.get(host) { true } } finally {
                assertEquals("GET", connection.requestMethod)
                assertEquals("https://$host/v1/capacity", connection.url.toString())
                assertFalse(connection.instanceFollowRedirects)
                assertFalse(connection.doOutput)
                assertTrue(connection.closed)
            }
        }
        assertEquals(4, get(200, FEED, type = "application/json; charset=utf-8").devices.size)
        assertThrows(Exception::class.java) { get(302, FEED) }
        assertThrows(Exception::class.java) { get(200, FEED, type = "text/html") }
        val limit = 1024 * 1024
        assertThrows(Exception::class.java) { get(200, FEED, limit + 1L) }
        assertThrows(Exception::class.java) { get(200, FEED.padEnd(limit + 1)) }
        assertEquals(4, get(200, FEED.padEnd(limit)).devices.size)
    }

    @Test fun consentIsBoundToTheConnectedHostAndAnEmptyVersionedFeedWorksWithoutAi() {
        assertNull(Store.capacityHost(app))
        Store.setSharing(app, host, true)
        Store.connect(app, host)
        assertFalse(Store.sharing(app, host))
        Store.setSharing(app, host, true)
        Store.connect(app, host)
        assertTrue(Store.sharing(app, host))
        val other = syntheticHost("second")
        Store.connect(app, other)
        assertFalse(Store.sharing(app, other))
        Store.setSharing(app, host, true)
        assertFalse(Store.sharing(app, other))
        Store.setSharing(app, other, true)
        Store.connect(app, "")
        Store.connect(app, other)
        assertFalse(Store.sharing(app, other))
        fun decode(json: String) = Store.decode(json, 1000) { _, _, _, _ -> error("No provider") }
        val empty = decode("""{"version":1,"serverVersion":"0.3.0","providers":{}}""")
        assertTrue(empty.isEmpty())
        assertThrows(Exception::class.java) { decode("""{"version":1,"providers":{}}""") }
        assertThrows(Exception::class.java) {
            decode("""{"version":1,"serverVersion":"0.3.0","providers":{"unknown":{}}}""")
        }
    }

    @Test fun manualOverviewChecksOnlySelectedPeersAndDoesNotUploadOrRepeat() {
        Store.connect(app, host)
        Store.setSharing(app, host, true)
        val worker = PausedExecutorService()
        val calls = mutableListOf<Probe>()
        val client = CapacityClient { url -> Probe(url, 200).also { calls.add(it) } }
        var local = 0
        val sync = CapacitySync(app, { local++ }, {}, client, { syntheticPhone() }, worker, overview = true)
        sync.refresh()
        worker.runAll()
        main.idle()
        assertEquals(1, local)
        assertTrue(calls.isEmpty())
        WidgetDevices.select(app, host, decodeDevices(FEED), android.os.SystemClock.elapsedRealtime(), listOf("pc"))
        sync.refresh()
        worker.runAll()
        main.idleFor(1, TimeUnit.MINUTES)
        assertEquals(2, local)
        assertEquals("GET", calls.single().requestMethod)
        assertFalse(worker.hasQueuedTasks())
        sync.stop()
    }

    @Test fun refreshIsSerialStopsOnPauseAndRechecksConsentBeforeWriting() {
        Store.connect(app, host)
        Store.setDevicesAutomatic(app, true)
        val worker = PausedExecutorService()
        val calls = mutableListOf<Probe>()
        var revoke = false
        val client = CapacityClient { url ->
            Probe(url, 200, onOutput = { if (revoke) Store.setSharing(app, host, false) }).also { calls.add(it) }
        }
        val updates = mutableListOf<CapacityUpdate>()
        var local = 0
        val sync = CapacitySync(app, { local++ }, { updates.add(it) }, client, { syntheticPhone() }, worker)
        sync.refresh()
        sync.refresh()
        assertEquals(1, worker.runAll())
        main.idle()
        assertEquals(1, local)
        assertEquals(1, calls.size)
        assertNull(updates.single().uploaded)
        main.idleFor(11, TimeUnit.SECONDS)
        assertFalse(worker.hasQueuedTasks())
        Store.setSharing(app, host, true)
        main.idleFor(1, TimeUnit.SECONDS)
        revoke = true
        assertEquals(1, worker.runAll())
        main.idle()
        assertEquals(3, calls.size)
        assertEquals("PUT", calls.last().requestMethod)
        assertEquals(0, calls.last().written.size())
        assertEquals(false, updates.last().uploaded)
        sync.refresh()
        worker.runAll()
        sync.stop()
        main.idleFor(60, TimeUnit.SECONDS)
        assertEquals(2, local)
        assertEquals(2, updates.size)
        assertFalse(worker.hasQueuedTasks())
        worker.shutdown()
    }

    @Test fun checkNowTakesOneSnapshotAndNeverFollowsTheSubscriptionSchedule() {
        Store.connect(app, host)
        Store.setAutomatic(app, true)
        Store.setSharing(app, host, true)
        assertFalse(Store.devicesAutomatic(app))
        val worker = PausedExecutorService()
        val calls = mutableListOf<Probe>()
        val client = CapacityClient { url ->
            Probe(url, if (calls.size % 2 == 0) 200 else 204).also { calls.add(it) }
        }
        var local = 0
        val sync = CapacitySync(app, { local++ }, {}, client, { syntheticPhone() }, worker)
        fun once() {
            sync.refresh()
            assertEquals(1, worker.runAll())
            main.idle()
        }
        once()
        main.idleFor(5, TimeUnit.MINUTES)
        assertFalse(worker.hasQueuedTasks())
        Store.setDevicesAutomatic(app, true)
        once()
        // A callback that was queued in automatic mode must respect a later opt-out.
        Store.setDevicesAutomatic(app, false)
        main.idleFor(1, TimeUnit.MINUTES)
        assertFalse(worker.hasQueuedTasks())
        assertEquals(2, local)
        assertEquals(listOf("GET", "PUT", "GET", "PUT"), calls.map { it.requestMethod })
        sync.stop()
        worker.shutdown()
    }

    @Test fun devicesOnlyHostHidesQuotasWithoutDestroyingHistoryNotesOrConsent() {
        val now = System.currentTimeMillis()
        fun row(at: Long) = JSONObject("""{"id":"codex","checkedAt":$at,"availability":"blocked",
            "limits":[{"id":"session","label":"Session","left":0,"startAt":${now - MINUTE},"resetAt":${now + 5 * MINUTE}}]}""")
        Store.connect(app, host)
        Store.setAutomatic(app, false)
        Store.setSharing(app, host, true)
        Store.finish(app, host, mapOf("codex" to row(now)), null)
        val previous = Store.load(app).single()
        assertTrue(Places.hold(app, previous, "Resume later", false, now))
        Store.finish(app, host, null, "offline")
        var version: String? = null
        val empty = Store.decode("""{"version":1,"serverVersion":"0.3.0","providers":{}}""",
            now, { version = it }) { _, _, _, _ -> error("No provider") }
        Store.finish(app, host, empty, null, version)
        assertNull(Store.error(app))
        assertEquals("0.3.0", Store.serverVersion(app))
        assertTrue(Store.load(app).isEmpty())
        assertTrue(Store.sharing(app, host))
        assertFalse(Store.automatic(app))
        assertEquals("Resume later", Places.get(app, previous, now)?.text)
        Store.finish(app, host, mapOf("codex" to row(now + 30_000)), null)
        val restored = Store.load(app).single()
        assertEquals(listOf(now, now + 30_000), restored.limits.single().history.map { it.at })
        assertEquals("Resume later", Places.get(app, restored, now + 30_000)?.text)
    }

    @Test fun periodicSharingIsOptionalResamplesAndCannotChangeQuotaResults() {
        Store.connect(app, host)
        Store.finish(app, host, mapOf("codex" to JSONObject().put("error", "pending")), null)
        Store.finish(app, host, null, "offline")
        val before = Store.load(app)
        val worker = PausedExecutorService()
        var checks = 0
        val calls = mutableListOf<Probe>()
        val client = CapacityClient { url -> Probe(url, 404).also { calls.add(it) } }
        val sync = CapacitySync(app, client = client, worker = worker, sample = {
            checks++
            syntheticPhone().copy(memory = Capacity(99, checks.toLong()))
        })
        var finished = 0
        fun run(onQueue: () -> Unit = {}) {
            sync.periodic(host) { finished++ }
            onQueue()
            worker.runAll()
            main.idle()
        }
        run()
        Store.setSharing(app, host, true)
        Store.setAutomatic(app, false)
        run()
        assertTrue(calls.isEmpty())
        Store.setDevicesAutomatic(app, true)
        assertEquals(1, app.getSystemService(JobScheduler::class.java).allPendingJobs.size)
        run()
        run()
        run { Store.setSharing(app, host, false) }
        assertEquals(5, finished)
        assertEquals(listOf(1, 2), calls.map {
            assertEquals("PUT", it.requestMethod)
            JSONObject(it.written.toString("UTF-8")).getJSONObject("memory").getInt("available")
        })
        assertEquals(before, Store.load(app))
        assertEquals("offline", Store.error(app))
        assertFalse(worker.hasQueuedTasks())
        worker.shutdown()
    }

    @Test fun oldServerNeverReceivesAForegroundReportAndLateResultsAreIgnored() {
        Store.connect(app, host)
        Store.setSharing(app, host, true)
        val worker = PausedExecutorService()
        val calls = mutableListOf<Probe>()
        val client = CapacityClient { url -> Probe(url, 404).also { calls.add(it) } }
        val updates = mutableListOf<CapacityUpdate>()
        val sync = CapacitySync(app, {}, { updates.add(it) }, client, { syntheticPhone() }, worker)
        sync.refresh()
        worker.runAll()
        main.idle()
        assertEquals(CapacityIssue.OLD_SERVER, updates.single().issue)
        assertEquals("GET", calls.single().requestMethod)
        sync.refresh()
        Store.connect(app, syntheticHost("second"))
        worker.runAll()
        main.idle()
        sync.stop()
        assertEquals(1, calls.size)
        assertEquals(1, updates.size)
        worker.shutdown()
    }

    @Test fun missingOrUnnormalizedConnectionRemainsLocalAndForegroundOptInSendsOnlyToSavedOrigin() {
        val worker = PausedExecutorService()
        val calls = mutableListOf<Probe>()
        val client = CapacityClient { url ->
            Probe(url, if (calls.size == 1) 204 else 200).also { calls.add(it) }
        }
        val local = mutableListOf<DeviceSample>()
        val updates = mutableListOf<CapacityUpdate>()
        val sync = CapacitySync(app, { local.add(it) }, { updates.add(it) }, client, { syntheticPhone() }, worker)
        fun refresh() {
            sync.refresh()
            worker.runAll()
            main.idle()
        }
        refresh()
        app.getSharedPreferences("roomleft", 0).edit().putString("host", "https://$host/")
            .putBoolean("shareCapacity", true).apply()
        refresh()
        assertTrue(calls.isEmpty())
        assertEquals(2, local.size)
        Store.connect(app, host)
        Store.setSharing(app, host, true)
        refresh()
        assertEquals(true, updates.last().uploaded)
        assertEquals(4, updates.last().feed!!.devices.size)
        Store.setSharing(app, host, false)
        refresh()
        assertNull(updates.last().uploaded)
        assertEquals(listOf("GET", "PUT", "GET"), calls.map { it.requestMethod })
        assertTrue(calls.all { it.url.toString() == "https://$host/v1/capacity" })
        assertEquals(4, local.size)
        assertFalse(app.getSharedPreferences("roomleft", 0).all.toString().contains("studio"))
        sync.stop()
        worker.shutdown()
    }

    @Test fun widgetOnlyGetsCapacityForChosenPeersEvenWhenSharingIsOn() {
        checkWidgetGet(PhoneWidget::class.java, R.layout.phone_widget)
    }

    @Test fun overviewChecksChosenPeersWithoutASeparateDevicesWidgetOrUpload() {
        checkWidgetGet(OverviewWidget::class.java, R.layout.overview_widget)
    }

    private fun checkWidgetGet(provider: Class<out android.appwidget.AppWidgetProvider>, layout: Int) {
        val manager = android.appwidget.AppWidgetManager.getInstance(app)
        shadowOf(manager).createWidgets(provider, layout, 1)
        Store.connect(app, host)
        Store.setSharing(app, host, true)
        val requests = mutableListOf<Probe>()
        val client = CapacityClient { url -> Probe(url, 200).also { requests.add(it) } }
        PhoneWidget.fetchSelected(app, host, client)
        assertTrue(requests.isEmpty())
        WidgetDevices.select(app, host, decodeDevices(FEED), android.os.SystemClock.elapsedRealtime(), listOf("server"))
        PhoneWidget.fetchSelected(app, host, client)
        assertEquals("GET", requests.single().requestMethod)
        assertEquals("https://$host/v1/capacity", requests.single().url.toString())
        assertEquals(0, requests.single().written.size())
        assertEquals("server", WidgetDevices.selected(app).single().id)
        assertNotNull(WidgetDevices.selected(app).single().memory)
        assertEquals(0L, Store.synced(app))
        Store.connect(app, "")
        PhoneWidget.fetchSelected(app, host, client)
        assertEquals(1, requests.size)
        assertTrue(WidgetDevices.selected(app).isEmpty())
    }

    private class Probe(
        url: URL, private val code: Int, private val body: String = FEED,
        private val type: String = "application/json", private val declaredLength: Long = -1,
        private val onOutput: () -> Unit = {}
    ) : HttpsURLConnection(url) {
        val written = ByteArrayOutputStream()
        val length get() = fixedContentLength
        var closed = false
        override fun getResponseCode() = code
        override fun getContentType() = type
        override fun getContentLengthLong() = declaredLength
        override fun getInputStream() = body.byteInputStream()
        override fun getOutputStream() = written.also { onOutput() }
        override fun disconnect() { closed = true }
        override fun connect() {}
        override fun usingProxy() = false
        override fun getCipherSuite() = ""
        override fun getLocalCertificates() = emptyArray<Certificate>()
        override fun getServerCertificates() = emptyArray<Certificate>()
    }
}
