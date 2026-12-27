import Combine
import Foundation

@MainActor
final class Dashboard: ObservableObject {
    @Published private(set) var hub = UserDefaults.standard.string(forKey: "hub").flatMap(Hub.init)
    @Published private(set) var local: LocalReading?
    @Published private(set) var fleet: Fleet?
    @Published private(set) var problem: String?
    @Published private(set) var sharingWith: Hub?
    @Published private(set) var shareStatus: String?
    private(set) var receivedAt = Date()
    private var active = false
    private var worker: Task<Void, Never>?

    func connect(_ newHub: Hub?) {
        guard hub != newHub else { return }
        sharingWith = nil
        hub = newHub
        UserDefaults.standard.set(newHub?.address, forKey: "hub")
        restart()
    }

    #if !targetEnvironment(simulator)
    func shareRAM(with recipient: Hub?) {
        guard recipient == nil || (active && recipient == hub) else { return }
        sharingWith = recipient
        restart()
    }
    #endif

    func setActive(_ value: Bool) {
        guard active != value else { return }
        active = value
        restart()
    }

    private func restart() {
        let previous = worker
        previous?.cancel()
        fleet = nil
        shareStatus = nil
        problem = nil
        guard active else {
            local = nil
            return
        }
        worker = Task { [weak self] in
            // Wait for a cancelled URLSession operation before starting the next poll.
            await previous?.value
            let clock = ContinuousClock()
            while !Task.isCancelled, self != nil {
                let next = clock.now.advanced(by: .seconds(12))
                await self?.poll()
                try? await clock.sleep(until: next)
            }
        }
    }

    private func poll() async {
        let reading = await LocalReading.current()
        guard !Task.isCancelled else { return }
        local = reading
        guard let hub else { return }
        do {
            let result = try await CapacityClient.fetch(hub)
            guard !Task.isCancelled else { return }
            receivedAt = Date()
            fleet = result
            problem = nil
        } catch {
            guard !Task.isCancelled else { return }
            fleet = nil
            problem = Self.message(for: error)
            shareStatus = nil
            return
        }
        #if !targetEnvironment(simulator)
        guard active, sharingWith == hub, !Task.isCancelled else { return }
        guard let report = reading.ramReport else {
            shareStatus = "Sharing paused until the RAM estimate is available."
            return
        }
        do {
            try await CapacityClient.share(report, with: hub)
            guard !Task.isCancelled else { return }
            shareStatus = "RAM shared at " + Date().formatted(date: .omitted, time: .standard)
        } catch {
            guard !Task.isCancelled else { return }
            shareStatus = "Upload failed. " + Self.message(for: error)
        }
        #endif
    }

    private static func message(for error: Error) -> String {
        switch error {
        case CapacityError.refused: return "Access denied. Check the Tailscale owner and device permissions."
        case CapacityError.missingService: return "Enable capacity on the Room Left server."
        case CapacityError.redirected: return "Redirect blocked. Check the server address."
        case CapacityError.invalid: return "The server returned an invalid capacity response."
        case CapacityError.server: return "Server unavailable. Check Tailscale on the server."
        case let error as URLError where [.secureConnectionFailed, .serverCertificateHasBadDate,
             .serverCertificateUntrusted, .serverCertificateHasUnknownRoot,
             .serverCertificateNotYetValid].contains(error.code):
            return "Secure connection failed. Check the server’s HTTPS certificate."
        default: return "Server offline. Check the address and your Tailscale connection."
        }
    }
}
