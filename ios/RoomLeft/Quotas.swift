import Combine
import Foundation

/// Why a reading could not be updated, in words for the person holding the phone.
func explanation(_ code: String) -> String {
    switch code {
    case "checking": return "The server is still checking subscriptions. Your saved readings are here. Try Sync now again shortly."
    case "offline": return "Server unavailable. Check Tailscale and the server address."
    case "denied": return "Use the same Tailscale account as the server owner."
    case "certificate": return "Couldn’t verify the HTTPS certificate. Check the server name."
    case "invalid": return "The server response was unexpected. Check its address and version."
    case "signed_out": return "Sign in to this tool on the server."
    case "spent": return "Paused on the server because the tool reported model use."
    case "missing": return "Install this tool on the server and sign in."
    case "pending": return "The server is checking this account."
    case "timeout": return "The provider took too long. A later check will retry."
    default: return "Couldn’t read this quota. Check the signed-in tool on the server."
    }
}

/// Subscription readings: what was saved on this phone, and the sync that replaces it.
@MainActor
final class Quotas: ObservableObject {
    /// Everything kept for the connected server. See [Store].
    @Published private(set) var saved: [String: String] {
        didSet {
            readings = Store.load(saved)
            write()
        }
    }
    @Published private(set) var readings: [Reading] = []
    @Published private(set) var busy = false
    /// When sample readings were opened. Zero outside the sample.
    @Published private(set) var demoAt: Int64 = 0
    @Published var claudeWeekly: Bool {
        didSet { UserDefaults.standard.set(claudeWeekly, forKey: "claudeWeekly") }
    }

    private let file: URL?
    private var syncing: String?
    private var lastAttempt: Int64 = 0
    private var ticker: Task<Void, Never>?
    private var pulling: Task<Void, Never>?

    nonisolated static var now: Int64 { Int64(Date().timeIntervalSince1970 * 1000) }

    nonisolated static let defaultFile: URL? = {
        guard let folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else {
            return nil
        }
        return folder.appendingPathComponent("Readings.json")
    }()

    init(hub: Hub?, file: URL? = Quotas.defaultFile) {
        self.file = file
        claudeWeekly = UserDefaults.standard.object(forKey: "claudeWeekly") as? Bool ?? true
        var kept = file.flatMap { try? Data(contentsOf: $0) }
            .flatMap { try? JSONDecoder().decode([String: String].self, from: $0) } ?? [:]
        // Readings belong to one server. A different address starts empty.
        let host = hub?.address ?? ""
        if kept["host"] ?? "" != host { kept = host.isEmpty ? [:] : ["host": host] }
        saved = kept
        readings = Store.load(kept)
    }

    private func write() {
        guard let file else { return }
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard let data = try? JSONEncoder().encode(saved) else { return }
        try? data.write(to: file, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        // An atomic write makes a new file each time, so it is kept out of backups each time.
        var kept = file
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? kept.setResourceValues(values)
    }

    var demo: Bool { demoAt > 0 }
    var host: String { saved["host"] ?? "" }
    var connected: Bool { !host.isEmpty }
    var error: String? { demo ? nil : saved["error"] }
    var synced: Int64 { demo ? 0 : Store.synced(saved) }
    var serverVersion: String? { saved["serverVersion"] }
    /// Whether the server checks on its own. Nil when it has not said.
    var serverAutomatic: Bool? { saved["serverAuto"].map { $0 == "1" } }
    var balance: Higgsfield? { demo ? Samples.balance(demoAt) : Store.higgsfield(saved) }
    var shown: [Reading] { demo ? Samples.readings(demoAt) : readings }

    /// Starting a check on the server needs the person's say-so, so this is off at first.
    var automatic: Bool {
        get { saved["autoSubscriptions"] == "1" }
        set {
            guard connected, newValue != automatic else { return }
            saved["autoSubscriptions"] = newValue ? "1" : nil
            if newValue { sync() }
        }
    }

    func plan(_ id: String, today: LocalDay) -> PlanEvent? {
        demo ? Samples.plan(id, today: today) : Plans.next(saved, id, today: today)
    }

    func localPlan(_ id: String) -> PlanDate? { Plans.local(saved, id) }
    func serverPlan(_ id: String) -> PlanDate? { Plans.server(saved, id) }

    @discardableResult
    func savePlan(_ id: String, _ plan: PlanDate?) -> Bool {
        var next = saved
        guard !demo, Plans.save(&next, id: id, plan: plan) else { return false }
        saved = next
        return true
    }

    /// Changing or leaving the server clears its readings and dates from this phone.
    func connect(_ hub: Hub?) {
        let next = hub?.address ?? ""
        demoAt = 0
        guard next != host else { return }
        busy = false
        syncing = nil
        lastAttempt = 0
        saved = next.isEmpty ? [:] : ["host": next]
    }

    func startDemo() { demoAt = Quotas.now }
    func endDemo() { demoAt = 0 }

    /// The app came to the front or left it.
    func setActive(_ active: Bool) {
        ticker?.cancel()
        ticker = nil
        guard active else { return }
        // A server that was connected before this app could read subscriptions has never been asked.
        let unasked = connected && !demo && synced == 0 && error == nil
        if automatic || unasked, Quotas.now - lastAttempt > minuteMs { sync() }
        ticker = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 60_000_000_000)
                guard let self, !Task.isCancelled else { return }
                if self.automatic, Quotas.now - self.lastAttempt >= 5 * minuteMs { self.sync() }
            }
        }
    }

    func sync() {
        let target = host
        guard !busy, !demo, !target.isEmpty else { return }
        busy = true
        syncing = target
        lastAttempt = Quotas.now
        pulling = Task {
            let (packet, issue) = await Quotas.pull(target) { [weak self] in await self?.host == target }
            guard syncing == target else { return }
            syncing = nil
            busy = false
            var next = saved
            Store.finish(&next, target: target, packet: packet, issue: issue, at: Quotas.now)
            saved = next
        }
    }

    /// Sync and wait for the answer: what pulling a page down does.
    func refresh() async {
        sync()
        await pulling?.value
    }

    // Reading a report can take a moment, so it happens away from the screen.
    private nonisolated static func pull(_ host: String, allowed: @escaping @Sendable () async -> Bool) async -> (Packet?, String?) {
        do {
            let body = try await UsageClient().fetch(host, allowed: allowed)
            guard let packet = Store.decode(body, now: now, read: Core.read) else { return (nil, "invalid") }
            return (packet, nil)
        } catch is CancellationError {
            return (nil, nil)
        } catch {
            return (nil, UsageError(error).code)
        }
    }
}
