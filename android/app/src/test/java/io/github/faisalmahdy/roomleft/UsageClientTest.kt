package io.github.faisalmahdy.roomleft

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.URL
import java.security.cert.Certificate
import javax.net.ssl.HttpsURLConnection
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class UsageClientTest {
    private val host = "reader.example.ts.net:8443"
    private val checking = """{"version":1,"providers":{},"refreshInProgress":true}"""
    private val ready = """{"version":1,"providers":{},"serverVersion":"0.3.2","automatic":false}"""
    private val requests = mutableListOf<Probe>()

    private fun client(vararg responses: Pair<Int, String>, wait: () -> Unit = {}) =
        UsageClient({ url ->
            val (code, body) = responses[requests.size.coerceAtMost(responses.lastIndex)]
            Probe(url, code, body).also { requests.add(it) }
        }, wait)

    @Test fun onlyOneCheckWhileWaitingForProviders() {
        val transport = client(202 to checking, 200 to checking, 200 to ready)
        assertEquals(ready, transport.fetch(host) { true })
        assertEquals(listOf("POST", "GET", "GET"), requests.map { it.requestMethod })
        val post = requests.first()
        assertEquals("https://$host/v1/usage/refresh", post.url.toString())
        assertEquals("1", post.getRequestProperty("X-Room-Left-Refresh"))
        assertEquals(0, post.length)
        assertTrue(requests.drop(1).all { it.url.toString() == "https://$host/v1/usage" && !it.doOutput })
        assertTrue(requests.all { it.closed && !it.instanceFollowRedirects && !it.useCaches })
    }

    @Test fun oldReaderCanStillSupplyASnapshot() {
        for (status in listOf(404, 405, 501)) {
            requests.clear()
            assertEquals(ready, client(status to "", 200 to ready).fetch(host) { true })
            assertEquals(listOf("POST", "GET"), requests.map { it.requestMethod })
        }
    }

    @Test fun deniedRedirectedOrMalformedRequestsNeverRetry() {
        for (status in listOf(401, 403, 307, 500, 202)) {
            requests.clear()
            val error = runCatching { client(status to ready).fetch(host) { true } }.exceptionOrNull()
            when (status) {
                401, 403 -> assertTrue(error is Rejected)
                202 -> assertNotNull(error)
                else -> assertTrue(error is IOException)
            }
            assertTrue(requests.single().closed)
        }
    }

    @Test fun changingHostDuringACheckStopsPollingAndLongChecksAreBounded() {
        var allowed = true
        val stale = client(202 to checking) { allowed = false }
        assertThrows(IllegalArgumentException::class.java) { stale.fetch(host) { allowed } }
        assertEquals(1, requests.size)
        requests.clear()
        val slow = client(202 to checking, 200 to checking)
        assertThrows(StillChecking::class.java) { slow.fetch(host) { true } }
        assertEquals(31, requests.size)
        assertEquals(1, requests.count { it.doOutput })
    }

    private class Probe(url: URL, private val code: Int, private val body: String) : HttpsURLConnection(url) {
        val length get() = fixedContentLength
        var closed = false
        override fun getResponseCode() = code
        override fun getContentType() = "application/json"
        override fun getContentLengthLong() = -1L
        override fun getInputStream() = body.byteInputStream()
        override fun getOutputStream() = ByteArrayOutputStream()
        override fun disconnect() { closed = true }
        override fun connect() {}
        override fun usingProxy() = false
        override fun getCipherSuite() = ""
        override fun getLocalCertificates() = emptyArray<Certificate>()
        override fun getServerCertificates() = emptyArray<Certificate>()
    }
}
