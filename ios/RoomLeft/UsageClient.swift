import Foundation

enum UsageError: Error {
    /// The server refused this device.
    case rejected
    /// A check is still running on the server after a minute.
    case stillChecking
    case certificate, offline, invalid

    /// The short code saved with the readings and explained on screen.
    var code: String {
        switch self {
        case .rejected: return "denied"
        case .stillChecking: return "checking"
        case .certificate: return "certificate"
        case .offline: return "offline"
        case .invalid: return "invalid"
        }
    }

    init(_ error: Error) {
        if let known = error as? UsageError {
            self = known
        } else if let error = error as? URLError {
            let secure: [URLError.Code] = [.secureConnectionFailed, .serverCertificateHasBadDate,
                                           .serverCertificateUntrusted, .serverCertificateHasUnknownRoot,
                                           .serverCertificateNotYetValid, .clientCertificateRejected]
            self = secure.contains(error.code) ? .certificate : .offline
        } else {
            self = .invalid
        }
    }
}

private final class NoRedirects: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

/// Fetches subscription readings from the person's own Room Left server.
struct UsageClient {
    static let limit = 512 * 1024

    /// One request. Nil means the server only knows the older, read-only address.
    var exchange: (_ host: String, _ refresh: Bool) async throws -> Data? = UsageClient.request
    var pause: () async throws -> Void = { try await Task.sleep(nanoseconds: 2_000_000_000) }
    var clock: () -> Int64 = { Int64(Date().timeIntervalSince1970 * 1000) }

    // One explicit check can take up to a minute. Joining it must never start a second one.
    func fetch(_ host: String, allowed: () async -> Bool) async throws -> Data {
        guard await allowed() else { throw CancellationError() }
        let deadline = clock() + minuteMs
        // Older servers implement only GET. Never fall back on a denial or redirect.
        guard var packet = try await exchange(host, true) else {
            guard await allowed() else { throw CancellationError() }
            guard let body = try await exchange(host, false) else { throw UsageError.invalid }
            return body
        }
        var polls = 0
        while JSON.bool(JSON.object(packet)?["refreshInProgress"]) == true {
            polls += 1
            if polls > 30 || clock() >= deadline { throw UsageError.stillChecking }
            try await pause()
            guard await allowed() else { throw CancellationError() }
            guard let body = try await exchange(host, false) else { throw UsageError.invalid }
            packet = body
        }
        return packet
    }

    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 10
        config.timeoutIntervalForResource = 20
        config.urlCache = nil
        config.httpCookieStorage = nil
        config.urlCredentialStorage = nil
        config.httpMaximumConnectionsPerHost = 1
        return URLSession(configuration: config, delegate: NoRedirects(), delegateQueue: nil)
    }()

    private static func request(_ host: String, refresh: Bool) async throws -> Data? {
        guard Hub(host)?.address == host,
              let url = URL(string: "https://\(host)/v1/usage" + (refresh ? "/refresh" : "")) else {
            throw UsageError.invalid
        }
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData)
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
        request.setValue("RoomLeft", forHTTPHeaderField: "User-Agent")
        if refresh {
            request.httpMethod = "POST"
            request.httpBody = Data()
            request.setValue("1", forHTTPHeaderField: "X-Room-Left-Refresh")
            request.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
            request.setValue("0", forHTTPHeaderField: "Content-Length")
        }
        try Task.checkCancellation()
        let (bytes, response) = try await session.bytes(for: request)
        defer { bytes.task.cancel() }
        guard let http = response as? HTTPURLResponse, http.url == url else { throw UsageError.invalid }
        let code = http.statusCode
        if code == 401 || code == 403 { throw UsageError.rejected }
        if refresh, [404, 405, 501].contains(code) { return nil }
        guard code == 200 || (refresh && code == 202) else { throw UsageError.offline }
        guard http.mimeType == "application/json", http.expectedContentLength <= Int64(limit) else {
            throw UsageError.invalid
        }
        var data = Data()
        for try await byte in bytes {
            guard data.count < limit else { throw UsageError.invalid }
            data.append(byte)
        }
        if code == 202, JSON.bool(JSON.object(data)?["refreshInProgress"]) != true { throw UsageError.invalid }
        return data
    }
}
