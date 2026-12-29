package io.github.faisalmahdy.roomleft

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.URL
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.Future
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLException

private const val MAX_FEED = 1024 * 1024
internal const val CAPACITY_INTERVAL_SECONDS = 12

internal enum class CapacityIssue {
    UNAVAILABLE, DENIED, CERTIFICATE, OLD_SERVER, INVALID
}

internal data class CapacityUpdate(
    val feed: Devices?, val issue: CapacityIssue?, val uploaded: Boolean?,
    val receivedAt: Long = SystemClock.elapsedRealtime()
)

private class ServerError(val issue: CapacityIssue) : IOException()

internal class CapacityClient(
    private val timeoutMs: Int = 4_000,
    private val open: (URL) -> HttpsURLConnection = { it.openConnection() as HttpsURLConnection }
) {
    fun get(host: String, allowed: () -> Boolean): Devices = requireNotNull(exchange(host, null, allowed))

    fun put(host: String, sample: DeviceSample, allowed: () -> Boolean) {
        exchange(host, requireNotNull(phoneReport(sample)), allowed)
    }

    private fun exchange(host: String, body: ByteArray?, allowed: () -> Boolean): Devices? {
        require(Store.normalize(host) == host && allowed())
        val request = open(URL("https://$host/v1/capacity"))
        try {
            request.instanceFollowRedirects = false
            request.connectTimeout = minOf(3_000, timeoutMs)
            request.readTimeout = timeoutMs
            request.useCaches = false
            request.setRequestProperty("Accept", "application/json")
            // Android's default User-Agent can include the device model and build.
            request.setRequestProperty("User-Agent", "RoomLeft")
            require(allowed())
            if (body != null) {
                request.requestMethod = "PUT"
                request.doOutput = true
                request.setRequestProperty("Content-Type", "application/json")
                request.setFixedLengthStreamingMode(body.size)
                request.outputStream.use {
                    // Consent can be withdrawn while DNS or TLS is in progress.
                    require(allowed())
                    it.write(body)
                }
            }
            when (request.responseCode) {
                401, 403 -> throw ServerError(CapacityIssue.DENIED)
                404, 405, 501 -> throw ServerError(CapacityIssue.OLD_SERVER)
                if (body == null) 200 else 204 -> Unit
                else -> throw IOException()
            }
            if (body != null) return null
            require(request.contentType?.substringBefore(';')?.trim().equals("application/json", true))
            require(request.contentLengthLong <= MAX_FEED)
            val bytes = ByteArrayOutputStream()
            val deadline = SystemClock.elapsedRealtime() + request.readTimeout
            request.inputStream.use {
                val chunk = ByteArray(4096)
                while (true) {
                    if (Thread.currentThread().isInterrupted || SystemClock.elapsedRealtime() > deadline)
                        throw IOException()
                    val count = it.read(chunk)
                    if (count < 0) break
                    require(bytes.size() + count <= MAX_FEED)
                    bytes.write(chunk, 0, count)
                }
            }
            return try {
                decodeDevices(bytes.toString("UTF-8"))
            } catch (_: Exception) {
                throw ServerError(CapacityIssue.INVALID)
            }
        } finally {
            request.disconnect()
        }
    }
}

/**
 * Each foreground owner stops its loop on pause. The existing periodic job can
 * request just one upload. All three share one serial worker, separate from quotas.
 */
internal class CapacitySync(
    context: Context,
    private val local: ((DeviceSample) -> Unit)? = null,
    private val updated: (CapacityUpdate) -> Unit = {},
    private val client: CapacityClient = CapacityClient(),
    private val sample: (Context) -> DeviceSample = ::phoneSample,
    private val worker: ExecutorService = serial,
    private val overview: Boolean = false
) {
    private val app = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private val next = Runnable { if (Store.devicesAutomatic(app)) refresh() }
    @Volatile private var generation = 0
    private var task: Future<*>? = null

    fun stop() {
        generation++
        main.removeCallbacks(next)
        task?.cancel(true)
        task = null
    }

    fun refresh() {
        if (task != null) return
        main.removeCallbacks(next)
        val host = Store.capacityHost(app)
        if (local != null || Store.sharing(app, host)) request(host, null)
    }

    fun periodic(host: String, done: () -> Unit) {
        if (!Store.devicesAutomatic(app) || !Store.sharing(app, host)) return done()
        request(host, done)
    }

    private fun request(host: String?, jobDone: (() -> Unit)?) {
        val ticket = generation
        val started = SystemClock.elapsedRealtime()
        fun current() = generation == ticket && Store.capacityHost(app) == host
        // The overview refresh is read-only. Keep separately opted-in automatic sharing.
        fun canSend() = current() && Store.sharing(app, host) &&
            ((!overview && jobDone == null) || Store.devicesAutomatic(app))
        task = worker.submit {
            val phone = sample(app)
            if (local != null) main.post { if (current()) local.invoke(phone) }
            if (current()) PhoneWidget.record(app, phone)
            var issue: CapacityIssue? = null
            var feed: Devices? = null
            var uploaded: Boolean? = null
            if (host != null && local != null && current() && (!overview || WidgetDevices.selected(app).isNotEmpty())) {
                try {
                    feed = client.get(host, ::current)
                } catch (e: ServerError) {
                    issue = e.issue
                } catch (_: SSLException) {
                    issue = CapacityIssue.CERTIFICATE
                } catch (_: IOException) {
                    issue = CapacityIssue.UNAVAILABLE
                } catch (_: Exception) {
                    issue = CapacityIssue.INVALID
                }
            }
            val receivedAt = SystemClock.elapsedRealtime()
            if (host != null && issue == null && canSend()) {
                uploaded = runCatching { client.put(host, phone, ::canSend) }.isSuccess
            }
            main.post {
                if (generation != ticket) return@post
                task = null
                if (jobDone != null) jobDone()
                else if (current()) {
                    updated(CapacityUpdate(feed, issue, uploaded, receivedAt))
                    if (!Store.devicesAutomatic(app)) return@post
                    val elapsed = SystemClock.elapsedRealtime() - started
                    main.postDelayed(next, (CAPACITY_INTERVAL_SECONDS * 1000L - elapsed).coerceAtLeast(1_000))
                }
            }
        }
    }

    companion object {
        private val serial = Executors.newSingleThreadExecutor()
    }
}
