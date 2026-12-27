package io.github.faisalmahdy.roomleft

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Handler
import android.os.Looper
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.URL
import java.util.concurrent.Executors
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLException

object Sync {
    private val executor = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val active = mutableMapOf<String, MutableList<() -> Unit>>()
    // Up to eight provider reports at 48 KiB each, plus the metadata envelope.
    private const val MAX_BYTES = 512 * 1024
    private class Rejected : IOException()

    private fun fetch(host: String): String {
        val request = URL("https://$host/v1/usage").openConnection() as HttpsURLConnection
        try {
            request.instanceFollowRedirects = false
            request.connectTimeout = 8_000
            request.readTimeout = 10_000
            request.useCaches = false
            request.setRequestProperty("Accept", "application/json")
            if (request.responseCode == 403) throw Rejected()
            if (request.responseCode != 200) throw IOException()
            require(request.contentType?.substringBefore(';') == "application/json")
            require(request.contentLengthLong <= MAX_BYTES)
            return request.inputStream.use {
                val chunk = ByteArray(4096)
                val body = ByteArrayOutputStream()
                while (true) {
                    val count = it.read(chunk)
                    if (count < 0) break
                    require(body.size() + count <= MAX_BYTES)
                    body.write(chunk, 0, count)
                }
                body.toString("UTF-8")
            }
        } finally {
            request.disconnect()
        }
    }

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
            var result: Map<String, JSONObject>? = null
            try {
                val body = fetch(host)
                result = Store.decode(body, System.currentTimeMillis(), { version = it }) { id, report, at, offset ->
                    Native.read(id, report, at, offset)
                }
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
                Store.finish(app, host, result, error, version)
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
        if (host.isEmpty() || !Store.automatic(this)) return false
        active = params
        Sync.request(this) {
            if (active === params) capacity.periodic(host) {
                active = null
                jobFinished(params, false)
            }
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        capacity.stop()
        active = null
        return false
    }

    companion object {
        private const val ID = 4410
        fun schedule(context: Context) {
            val scheduler = context.getSystemService(JobScheduler::class.java) ?: return
            if (Store.host(context).isEmpty() || !Store.automatic(context)) {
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
