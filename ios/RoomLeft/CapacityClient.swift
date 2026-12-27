import Foundation

private final class NoRedirects: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

enum CapacityClient {
    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 5
        config.timeoutIntervalForResource = 7
        config.urlCache = nil
        config.httpCookieStorage = nil
        config.urlCredentialStorage = nil
        config.httpMaximumConnectionsPerHost = 1
        return URLSession(configuration: config, delegate: NoRedirects(), delegateQueue: nil)
    }()

    static func fetch(_ hub: Hub) async throws -> Fleet {
        let body = try await request(hub)
        return try Fleet.decode(body)
    }

    #if !targetEnvironment(simulator)
    static func share(_ report: RAMReport, with hub: Hub) async throws {
        _ = try await request(hub, report: report)
    }
    #endif

    private static func request(_ hub: Hub, report: RAMReport? = nil) async throws -> Data {
        var request = URLRequest(url: hub.endpoint, cachePolicy: .reloadIgnoringLocalCacheData)
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.setValue("identity", forHTTPHeaderField: "Accept-Encoding")
        if let report {
            let body = try report.encoded()
            request.httpMethod = "PUT"
            request.httpBody = body
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.setValue(String(body.count), forHTTPHeaderField: "Content-Length")
        }
        try Task.checkCancellation()
        let (bytes, response) = try await session.bytes(for: request)
        defer { bytes.task.cancel() }
        guard let http = response as? HTTPURLResponse, http.url == hub.endpoint else {
            throw CapacityError.invalid
        }
        switch http.statusCode {
        case 204 where report != nil: return Data()
        case 200 where report == nil: break
        case 300...399: throw CapacityError.redirected
        case 401, 403: throw CapacityError.refused
        case 404, 405: throw CapacityError.missingService
        case 500...599: throw CapacityError.server
        default: throw CapacityError.invalid
        }
        guard http.mimeType == "application/json", http.expectedContentLength <= Int64(Fleet.limit) else {
            throw CapacityError.invalid
        }
        var data = Data()
        for try await byte in bytes {
            guard data.count < Fleet.limit else { throw CapacityError.invalid }
            data.append(byte)
        }
        return data
    }
}
