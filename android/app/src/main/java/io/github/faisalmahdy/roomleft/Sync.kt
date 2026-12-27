package io.github.faisalmahdy.roomleft

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.URL
import java.util.concurrent.Executors
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLException

private const val MAX_BYTES = 512 * 1024
internal class Rejected : IOException()
internal class StillChecking : IOException()

internal class UsageClient(
    private val open: (URL) -> HttpsURLConnection = { it.openConnection() as HttpsURLConnection },
    private val waitForCheck: () -> Unit = { Thread.sleep(2_000) }
) {
    // One explicit check can take up to a minute. Joining it must never start a second one.
    fun fetch(host: String, allowed: () -> Boolean): String {
        require(Store.normalize(host) == host && allowed())
        val deadline = SystemClock.elapsedRealtime() + MINUTE
        val reply = exchange(host, refresh = true)
        // Older servers implement only GET. Never fall back on a denial or redirect.
        if (reply == null) {
            require(allowed())
            return requireNotNull(exchange(host, refresh = false))
        }
        var packet: String = reply
        var polls = 0
        while (JSONObject(packet).optBoolean("refreshInProgress")) {
            if (polls++ >= 30 || SystemClock.elapsedRealtime() >= deadline) throw StillChecking()
            waitForCheck()
            require(allowed())
            packet = requireNotNull(exchange(host, refresh = false))
        }
        return packet
    }

    private fun exchange(host: String, refresh: Boolean): String? {
        val path = if (refresh) "/v1/usage/refresh" else "/v1/usage"
        val request = open(URL("https://$host$path"))
        try {
            request.instanceFollowRedirects = false
            request.connectTimeout = 8_000
            request.readTimeout = 10_000
            request.useCaches = false
            request.setRequestProperty("Accept", "application/json")
            request.setRequestProperty("User-Agent", "RoomLeft")
            if (refresh) {
                request.requestMethod = "POST"
                request.setRequestProperty("X-Room-Left-Refresh", "1")
                request.setRequestProperty("Content-Type", "application/octet-stream")
                request.doOutput = true
                request.setFixedLengthStreamingMode(0)
                request.outputStream.close()
            }
            val code = request.responseCode
            if (code == 401 || code == 403) throw Rejected()
            if (refresh && code in setOf(404, 405, 501)) return null
            if (code != 200 && !(refresh && code == 202)) throw IOException()
            require(request.contentType?.substringBefore(';') == "application/json")
            require(request.contentLengthLong <= MAX_BYTES)
            val deadline = SystemClock.elapsedRealtime() + request.readTimeout
            return request.inputStream.use {
                val chunk = ByteArray(4096)
                val body = ByteArrayOutputStream()
                while (true) {
                    if (SystemClock.elapsedRealtime() > deadline) throw IOException()
                    val count = it.read(chunk)
                    if (count < 0) break
                    require(body.size() + count <= MAX_BYTES)
                    body.write(chunk, 0, count)
                }
                body.toString("UTF-8").also {
                    if (code == 202) require(JSONObject(it).getBoolean("refreshInProgress"))
                }
            }
        } finally {
            request.disconnect()
        }
    }
}

object Sync {
    private val executor = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val active = mutableMapOf<String, MutableList<() -> Unit>>()

    /** Called on the main thread. A widget update and opening the app share a request. */
    fun request(context: Context, done: () -> Unit = {}) {
        val app = context.applicationContext
        val host = Store.host(app)
        if (Store.normalize(host) != host) return done()
        active[host]?.let { it.add(done); return }
        active[host] = mutableListOf(done)
        executor.execute {
            var error: String? = null
            var version: String? = null
            var serverAuto: Boolean? = null
            var subscriptions: JSONObject? = null
            var result: Map<String, JSONObject>? = null
            try {
                val body = UsageClient().fetch(host) { host == Store.host(app) }
                val packet = JSONObject(body)
                serverAuto = packet.opt("automatic") as? Boolean
                subscriptions = packet.optJSONObject("subscriptions")
                result = Store.decode(body, System.currentTimeMillis(), { version = it }) { id, report, at, offset ->
                    Native.read(id, report, at, offset)
                }
            } catch (_: StillChecking) {
                error = "checking"
            } catch (_: Rejected) {
                error = "denied"
            } catch (_: SSLException) {
                error = "certificate"
            } catch (_: IOException) {
                error = "offline"
            } catch (_: Exception) {
                error = "invalid"
            } catch (_: LinkageError) {
                error = "unsupported"
            }
            main.post {
                Store.finish(app, host, result, error, version, serverAuto, subscriptions)
                active.remove(host)?.forEach { it() }
            }
        }
    }
}

class SyncJob : JobService() {
    private var active: JobParameters? = null
    private val capacity by lazy { CapacitySync(this) }

    override fun onStartJob(params: JobParameters): Boolean {
        val host = Store.host(this)
        if (!needed(this, host)) return false
        active = params
        val afterQuotas = {
            if (active === params) capacity.periodic(host) {
                active = null
                jobFinished(params, false)
            }
        }
        if (Store.automatic(this)) Sync.request(this, afterQuotas) else afterQuotas()
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        capacity.stop()
        active = null
        return false
    }

    companion object {
        private const val ID = 4410
        private fun needed(context: Context, host: String) = host.isNotEmpty() &&
            (Store.automatic(context) || Store.devicesAutomatic(context) && Store.sharing(context, host))

        fun schedule(context: Context) {
            val scheduler = context.getSystemService(JobScheduler::class.java) ?: return
            if (!needed(context, Store.host(context))) {
                scheduler.cancel(ID)
                return
            }
            if (scheduler.getPendingJob(ID) != null) return
            scheduler.schedule(JobInfo.Builder(ID, ComponentName(context, SyncJob::class.java))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setPeriodic(15 * MINUTE)
                .setPersisted(true)
                .build())
        }
    }
}
