import Foundation

let minuteMs: Int64 = 60_000
let dayMs = 24 * 60 * minuteMs
let freshFor = 15 * minuteMs
let higgsfieldId = "higgsfield"
let providerOrder = ["claude", "codex", "grok", "antigravity"]
let providerNames = ["claude": "Claude", "codex": "Codex", "grok": "Grok Build", "antigravity": "Antigravity"]

private let maxExtraAccounts = 4

/// A second account of a provider: `claude-work`. Anything else is its own provider.
private func isExtraAccount(_ id: String) -> Bool {
    guard let dash = id.firstIndex(of: "-"), providerNames[String(id[..<dash])] != nil else { return false }
    let slot = id[id.index(after: dash)...].unicodeScalars
    func plain(_ c: Unicode.Scalar) -> Bool { ("a"..."z").contains(c) || ("0"..."9").contains(c) }
    guard let first = slot.first, plain(first), slot.count <= 32 else { return false }
    return slot.allSatisfy { plain($0) || $0 == "_" || $0 == "-" }
}

func providerOf(_ id: String) -> String {
    isExtraAccount(id) ? String(id[..<id.firstIndex(of: "-")!]) : id
}

// Keep the provider order. Extra slots have a stable identity even when two
// labels match, a label changes or a check fails.
func accountKeys<Keys: Sequence>(_ keys: Keys) -> [String] where Keys.Element == String {
    let all = Set(keys)
    // Reserve every base provider even if a malformed feed exceeds the shared cap.
    let extras = all.filter(isExtraAccount).sorted().prefix(maxExtraAccounts)
    return providerOrder.flatMap { id in
        (all.contains(id) ? [id] : []) + extras.filter { providerOf($0) == id }
    }
}

typealias JSONObject = [String: Any]

/// Strict readers for values that came over the network or out of storage.
/// A boolean is never a number, and a number is never a boolean.
enum JSON {
    static func object(_ text: String) -> JSONObject? {
        guard let data = text.data(using: .utf8) else { return nil }
        return object(data)
    }

    static func object(_ data: Data) -> JSONObject? {
        (try? JSONSerialization.jsonObject(with: data)) as? JSONObject
    }

    static func text(_ value: Any) -> String? {
        guard JSONSerialization.isValidJSONObject(value),
              let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    private static func figure(_ value: Any?) -> NSNumber? {
        guard let number = value as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID() else { return nil }
        return number
    }

    /// A number written without a fraction or exponent.
    static func whole(_ value: Any?) -> Int64? {
        guard let number = figure(value), !CFNumberIsFloatType(number) else { return nil }
        return number.int64Value
    }

    /// A number with no fractional part, however it was written.
    static func integer(_ value: Any?) -> Int64? {
        guard let number = figure(value) else { return nil }
        guard CFNumberIsFloatType(number) else { return number.int64Value }
        let double = number.doubleValue
        return double == double.rounded() && abs(double) < 9.0e15 ? Int64(double) : nil
    }

    static func double(_ value: Any?) -> Double? {
        figure(value)?.doubleValue
    }

    static func bool(_ value: Any?) -> Bool? {
        guard let number = value as? NSNumber, CFGetTypeID(number) == CFBooleanGetTypeID() else { return nil }
        return number.boolValue
    }

    /// Text worth showing: present, not blank and cut to a sane length.
    static func label(_ value: Any?, limit: Int = 90) -> String? {
        guard let value, !(value is NSNull) else { return nil }
        let text = (value as? String) ?? String(describing: value)
        return text.allSatisfy(\.isWhitespace) ? nil : String(text.prefix(limit))
    }

    static func positive(_ value: Any?) -> Int64? {
        integer(value).flatMap { $0 > 0 ? $0 : nil }
    }
}

// A server nickname is the only account metadata retained. No arbitrary strings,
// email addresses, paths, controls, bidirectional overrides or nested objects.
func nickname(_ row: JSONObject) -> String? {
    guard let raw = row["label"] as? String else { return nil }
    let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    let scalars = text.unicodeScalars
    func word(_ c: Unicode.Scalar) -> Bool {
        switch c.properties.generalCategory {
        case .uppercaseLetter, .lowercaseLetter, .titlecaseLetter, .modifierLetter, .otherLetter, .decimalNumber:
            return true
        default:
            return false
        }
    }
    guard (1...24).contains(scalars.count), scalars.contains(where: word),
          scalars.allSatisfy({ word($0) || " -_.()".unicodeScalars.contains($0) }) else { return nil }
    return text
}

struct Spend: Equatable {
    let label: String
    let value: String
    let lines: [String]
    let notable: Bool
}

/// One recorded reading of a limit: how much was left at a moment.
struct Point: Equatable {
    let at: Int64
    let left: Int
}

struct Quota: Equatable {
    var label: String
    var left: Int
    var resetAt: Int64?
    var accountWeek = false
    var id: String
    var startAt: Int64?
    var pace: String?
    var tick: Double?
    var budget: String?
    var reached: Bool
    var history: [Point] = []
    var account: Bool
    var pool = false

    var percentText: String { left == 0 && !reached ? "<1%" : "\(left)%" }
    func active(_ now: Int64) -> Bool { resetAt.map { $0 > now } ?? true }
}

struct Reading: Equatable {
    var id: String
    var name: String
    var checkedAt: Int64
    var limits: [Quota]
    var balance: String?
    var credits: Int?
    var expiry: Int64?
    var plan: String?
    var availability = "unknown"
    var expiries: [Int64] = []
    var issue: String?
    var accountNumber: Int?
    var nickname: String?
    var blockedUntil: Int64?
    var spend: [Spend] = []

    func fresh(_ now: Int64) -> Bool {
        issue == nil && now - checkedAt >= -minuteMs && now - checkedAt <= freshFor
    }

    func usesWeekly(_ claudeWeekly: Bool) -> Bool { claudeWeekly && providerOf(id) == "claude" }

    // A missing or expired account week must never silently switch to a model's allowance.
    func featured(_ now: Int64, _ claudeWeekly: Bool) -> Quota? {
        let active = limits.filter { (0...100).contains($0.left) && $0.active(now) }
        return usesWeekly(claudeWeekly) ? active.first(where: \.accountWeek) : active.min { $0.left < $1.left }
    }

    func ready(_ now: Int64) -> Bool {
        fresh(now) && ["partial", "ready"].contains(availability) &&
            !limits.isEmpty && limits.allSatisfy { $0.active(now) }
    }

    func resets(_ now: Int64) -> Int? {
        credits.map { max(0, $0 - expiries.filter { $0 <= now }.count) }
    }

    // A single model reset is insufficient evidence of an account-wide return.
    func backAt(_ now: Int64) -> Int64? {
        guard fresh(now), availability == "blocked", limits.allSatisfy({ $0.active(now) }) else { return nil }
        return blockedUntil.flatMap { $0 > now ? $0 : nil }
    }

    var shortName: String { name.components(separatedBy: " · ").first ?? name }
}

/// A credit balance has no usage windows or account readiness.
struct Higgsfield: Equatable {
    let credits: Double?
    let plan: String?
    let checkedAt: Int64
    let issue: String?

    func fresh(_ now: Int64) -> Bool {
        credits != nil && issue == nil && now - checkedAt >= -minuteMs && now - checkedAt <= freshFor
    }

    // Only accept the balance projection. Keep workspace identities and CLI data off the phone.
    static func decode(_ entry: JSONObject?, now: Int64) -> JSONObject {
        func error(_ code: String) -> JSONObject { ["error": code] }
        guard let entry else { return error("unreadable") }
        if let issue = entry["error"], !(issue is NSNull) {
            let known = ["pending", "missing", "signed_out", "choose_workspace", "timeout", "failed"]
            return error((issue as? String).flatMap { known.contains($0) ? $0 : nil } ?? "unreadable")
        }
        guard let checkedAt = JSON.whole(entry["checkedAt"]), checkedAt >= 1, checkedAt <= now + minuteMs,
              let report = entry["report"] as? JSONObject,
              let credits = JSON.double(report["credits"]), credits.isFinite,
              credits >= 0, credits <= Double(Float.greatestFiniteMagnitude) else { return error("unreadable") }
        let allowed = Set("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 _+-".unicodeScalars)
        let plan = (report["plan"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        let named = plan.flatMap { name in
            (1...48).contains(name.unicodeScalars.count) && name.unicodeScalars.allSatisfy(allowed.contains) ? name : nil
        }
        // Match the CLI's single-precision decimal without its expanded JSON rounding noise.
        var row: JSONObject = ["checkedAt": checkedAt, "credits": Double("\(Float(credits))") ?? credits]
        row["plan"] = named
        return row
    }
}

func creditAmount(_ value: Double, locale: Locale = .current) -> String {
    let format = NumberFormatter()
    format.locale = locale
    format.numberStyle = .decimal
    format.maximumFractionDigits = 4
    func text(_ number: Double) -> String { format.string(from: NSNumber(value: number)) ?? "\(number)" }
    return value > 0 && value < 0.0001 ? "<" + text(0.0001) : text(value)
}

// Preserve the start and the latest point in each time bucket. Repeated pulls
// of one server check must never count as independent observations.
private let buckets = 144

private func points(_ limit: JSONObject) -> [Point] {
    guard let rows = limit["history"] as? [Any] else { return [] }
    var list: [Point] = []
    for case let pair as [Any] in rows.prefix(buckets + 1) {
        let at = pair.indices.contains(0) ? JSON.integer(pair[0]) ?? 0 : 0
        let left = pair.indices.contains(1) ? JSON.integer(pair[1]) ?? -1 : -1
        if (0...100).contains(left), at > (list.last?.at ?? 0) { list.append(Point(at: at, left: Int(left))) }
    }
    return list
}

func historyJSON(_ history: [Point]) -> [[Int64]] {
    history.map { [$0.at, Int64($0.left)] }
}

private func recordHistory(_ row: inout JSONObject, old: JSONObject?) {
    guard var limits = row["limits"] as? [Any] else { return }
    let at = JSON.integer(row["checkedAt"]) ?? 0
    var previous: [String: JSONObject] = [:]
    for case let limit as JSONObject in (old?["limits"] as? [Any]) ?? [] {
        previous[(limit["id"] as? String) ?? ""] = limit
    }
    for index in limits.indices {
        guard var q = limits[index] as? JSONObject else { continue }
        q["history"] = nil
        let id = (q["id"] as? String) ?? ""
        let start = JSON.integer(q["startAt"]) ?? 0
        let end = JSON.integer(q["resetAt"]) ?? 0
        let left = JSON.integer(q["left"]) ?? -1
        if !id.allSatisfy(\.isWhitespace), start > 0, at >= start, at < end, (0...100).contains(left) {
            var kept: [Point] = []
            if let before = previous[id], (JSON.integer(before["startAt"]) ?? 0) == start,
               (JSON.integer(before["resetAt"]) ?? 0) == end {
                kept = points(before).filter { $0.at >= start && $0.at < at }
            }
            let width = (end - start) / Int64(buckets) + 1
            if kept.count > 1, let last = kept.last, (last.at - start) / width == (at - start) / width {
                kept.removeLast()
            }
            kept.append(Point(at: at, left: Int(left)))
            q["history"] = historyJSON(kept)
        }
        limits[index] = q
    }
    row["limits"] = limits
}

/// What one sync brought back, before any of it is saved. The rows are plain
/// JSON values that nothing changes after decoding, so a packet may cross threads.
struct Packet: @unchecked Sendable {
    var rows: [(id: String, row: JSONObject)] = []
    var serverVersion: String?
    var automatic: Bool?
    var subscriptions: JSONObject?
}

/// What this phone keeps between launches: the server, its last readings and
/// the dates set here. Every value is text, so a saved file can be read back exactly.
enum Store {
    typealias Reader = (_ id: String, _ report: String, _ nowMs: Int64, _ offsetSecs: Int32) -> String

    // Only normalized, displayable values leave the reader. Never persist provider payloads.
    static func decode(_ body: Data, now: Int64, read: Reader) -> Packet? {
        guard let packet = JSON.object(body), JSON.integer(packet["version"]) == 1,
              let data = packet["providers"] as? JSONObject else { return nil }
        var result = Packet()
        for id in accountKeys(data.keys) {
            guard let entry = data[id] as? JSONObject else { continue }
            let provider = providerOf(id)
            var row: JSONObject
            if let issue = JSON.label(entry["error"]) {
                let known = ["pending", "missing", "signed_out", "spent", "timeout", "failed"]
                row = ["error": known.contains(issue) ? issue : "failed"]
            } else if let at = JSON.integer(entry["checkedAt"]), let offset = JSON.integer(entry["offsetSecs"]),
                      at >= 1, at <= now + minuteMs, (-64_800...64_800).contains(offset),
                      let report = entry["report"] as? JSONObject, let text = JSON.text(report),
                      let decoded = JSON.object(read(provider, text, at, Int32(offset))),
                      decoded["error"] != nil ||
                        (decoded["id"] as? String == provider && JSON.integer(decoded["checkedAt"]) == at) {
                row = decoded
            } else {
                row = ["error": "unreadable"]
            }
            row["label"] = nickname(entry)
            row["id"] = id
            result.rows.append((id, row))
        }
        if data[higgsfieldId] != nil {
            result.rows.append((higgsfieldId, Higgsfield.decode(data[higgsfieldId] as? JSONObject, now: now)))
        }
        if let version = packet["serverVersion"] as? String, isVersion(version) { result.serverVersion = version }
        // A server explicitly configured with no AI providers sends an empty, versioned feed.
        guard !result.rows.isEmpty || (data.isEmpty && result.serverVersion != nil) else { return nil }
        result.automatic = JSON.bool(packet["automatic"])
        result.subscriptions = packet["subscriptions"] as? JSONObject
        return result
    }

    private static func isVersion(_ text: String) -> Bool {
        let parts = text.split(separator: ".", omittingEmptySubsequences: false)
        return parts.count == 3 && parts.allSatisfy { part in
            (1...4).contains(part.count) && part.unicodeScalars.allSatisfy { ("0"..."9").contains($0) }
        }
    }

    /// Save one sync. [packet] is nil when it failed, and then only [issue] changes.
    static func finish(_ saved: inout [String: String], target: String, packet: Packet?, issue: String?, at: Int64) {
        guard target == saved["host"], !target.isEmpty else { return }
        let before = saved
        saved["error"] = issue
        guard let packet else { return }
        let ids = packet.rows.map(\.id)
        Plans.reconcile(&saved, ids: Set(ids), source: packet.subscriptions)
        saved["serverAuto"] = packet.automatic.map { $0 ? "1" : "0" }
        saved["synced"] = String(at)
        saved["serverVersion"] = packet.serverVersion
        saved["devicesOnly"] = packet.rows.isEmpty ? "1" : "0"
        if let balance = packet.rows.first(where: { $0.id == higgsfieldId })?.row {
            let code = JSON.label(balance["error"])
            var kept: JSONObject?
            if let code, ["failed", "timeout", "pending", "unreadable"].contains(code) {
                kept = before[higgsfieldId].flatMap(JSON.object)
                kept?["error"] = code
            }
            saved[higgsfieldId] = JSON.text(kept ?? balance)
        } else {
            saved[higgsfieldId] = nil
        }
        // Pausing all provider checks hides saved quotas without pruning history or notes.
        guard !packet.rows.isEmpty else { return }
        let keys = accountKeys(ids)
        for id in before.keys where providerNames[providerOf(id)] != nil && !keys.contains(id) {
            saved[id] = nil
        }
        for id in keys {
            guard var next = packet.rows.first(where: { $0.id == id })?.row else { continue }
            let error = JSON.label(next["error"])
            // Keep a transient failure's last reading only within the same slot and label.
            var old = before[id].flatMap(JSON.object)
            if let row = old, nickname(row) != nickname(next) { old = nil }
            switch error {
            case nil:
                recordHistory(&next, old: old)
            case "signed_out", "missing":
                break
            default:
                if var row = old {
                    row["error"] = error
                    next = row
                }
            }
            saved[id] = JSON.text(next)
        }
    }

    static func higgsfield(_ saved: [String: String]) -> Higgsfield? {
        guard let row = saved[higgsfieldId].flatMap(JSON.object) else { return nil }
        let credits = JSON.double(row["credits"]).flatMap { $0.isFinite && $0 >= 0 ? $0 : nil }
        return Higgsfield(credits: credits, plan: JSON.label(row["plan"]),
                          checkedAt: JSON.integer(row["checkedAt"]) ?? 0,
                          issue: JSON.label(row["error"]) ?? saved["error"])
    }

    static func synced(_ saved: [String: String]) -> Int64 { saved["synced"].flatMap(Int64.init) ?? 0 }

    static func load(_ saved: [String: String]) -> [Reading] {
        if saved["devicesOnly"] == "1" { return [] }
        let keys = accountKeys(saved.keys)
        return keys.compactMap { id in
            guard let row = saved[id].flatMap(JSON.object) else { return nil }
            let provider = providerOf(id)
            let label = nickname(row)
            let siblings = keys.filter { providerOf($0) == provider }
            let number = siblings.count > 1 ? siblings.firstIndex(of: id).map { $0 + 1 } : nil
            var name = providerNames[provider] ?? provider
            if let number { name += " \(number)" }
            if let label { name += " · \(label)" }

            var quotas: [Quota] = []
            for item in (row["limits"] as? [Any]) ?? [] {
                guard let q = item as? JSONObject else { return nil }
                let left = JSON.integer(q["left"]) ?? -1
                guard (0...100).contains(left) else { continue }
                guard let title = q["label"] as? String else { return nil }
                let label = String(title.prefix(60))
                let scope = q["scope"] as? String
                // Rows saved by the first readers had a scope and a label, but no window kind.
                let week = scope == "account" && (q["kind"] != nil ? q["kind"] as? String == "weekly"
                    : label == "Weekly" || label == "Weekly · All models")
                quotas.append(Quota(
                    label: label, left: Int(left), resetAt: JSON.positive(q["resetAt"]), accountWeek: week,
                    id: JSON.label(q["id"]) ?? label, startAt: JSON.positive(q["startAt"]),
                    pace: JSON.label(q["pace"]),
                    tick: JSON.double(q["tick"]).flatMap { $0 >= 0 && $0 <= 100 ? $0 : nil },
                    budget: JSON.label(q["budget"]), reached: JSON.bool(q["reached"]) ?? (left == 0),
                    history: points(q), account: scope == "account", pool: scope == "pool"))
            }
            var expiries: [Int64] = []
            for date in (row["expiries"] as? [Any]) ?? [] {
                guard let at = JSON.integer(date) else { return nil }
                expiries.append(at)
            }
            var spend: [Spend] = []
            for item in (row["spend"] as? [Any]) ?? [] {
                guard let detail = item as? JSONObject, let label = detail["label"] as? String,
                      let value = detail["value"] as? String else { return nil }
                var lines: [String] = []
                for line in (detail["lines"] as? [Any]) ?? [] {
                    guard let text = line as? String else { return nil }
                    lines.append(text)
                }
                spend.append(Spend(label: label, value: value, lines: lines, notable: JSON.bool(detail["notable"]) ?? false))
            }
            return Reading(
                id: id, name: name, checkedAt: JSON.integer(row["checkedAt"]) ?? 0, limits: quotas,
                balance: JSON.label(row["balance"]),
                credits: JSON.integer(row["credits"]).flatMap { $0 >= 0 ? Int(clamping: $0) : nil },
                expiry: JSON.positive(row["expiry"]), plan: JSON.label(row["plan"]),
                availability: (row["availability"] as? String) ?? "unknown", expiries: expiries.sorted(),
                issue: JSON.label(row["error"]) ?? saved["error"], accountNumber: number, nickname: label,
                blockedUntil: JSON.positive(row["blockedUntil"]), spend: spend)
        }
    }
}

/// Where a limit is heading, from the readings recorded in its current window.
struct Projection: Equatable {
    let low: Double
    let high: Double
    let first: Int64?
    let last: Int64?
    let text: String
}

extension Quota {
    typealias Forecaster = (_ samples: String, _ start: Int64, _ end: Int64, _ now: Int64, _ offsetSecs: Int32) -> String

    func projection(checked: Int64, zone: TimeZone = .current, forecast: Forecaster) -> Projection? {
        guard let start = startAt, let end = resetAt, history.count >= 2, history.last?.at == checked, !reached,
              let samples = JSON.text(historyJSON(history)) else { return nil }
        let offset = zone.secondsFromGMT(for: Date(timeIntervalSince1970: Double(checked) / 1000))
        guard let row = JSON.object(forecast(samples, start, end, checked, Int32(offset))),
              let text = row["text"] as? String, let low = JSON.double(row["low"]),
              let high = JSON.double(row["high"]) else { return nil }
        return Projection(low: low, high: high, first: JSON.positive(row["outFirst"]),
                          last: JSON.positive(row["outLast"]), text: text)
    }
}
