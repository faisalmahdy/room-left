import Foundation

/// A calendar date with no time or zone, as on a bill.
struct LocalDay: Hashable, Comparable {
    let year: Int
    let month: Int
    let day: Int

    static let weekdays = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
    static let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

    static func length(year: Int, month: Int) -> Int {
        switch month {
        case 2: return year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) ? 29 : 28
        case 4, 6, 9, 11: return 30
        default: return 31
        }
    }

    init?(year: Int, month: Int, day: Int) {
        guard (1...12).contains(month), day >= 1, day <= LocalDay.length(year: year, month: month) else { return nil }
        self.year = year
        self.month = month
        self.day = day
    }

    /// Days since January 1, 1970.
    init(epochDay: Int) {
        let z = epochDay + 719_468
        let era = (z >= 0 ? z : z - 146_096) / 146_097
        let doe = z - era * 146_097
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
        let mp = (5 * doy + 2) / 153
        day = doy - (153 * mp + 2) / 5 + 1
        month = mp < 10 ? mp + 3 : mp - 9
        year = yoe + era * 400 + (month <= 2 ? 1 : 0)
    }

    /// The date on the wall in [zone] at a moment.
    init(ms: Int64, zone: TimeZone) {
        let seconds = ms / 1000 - (ms % 1000 < 0 ? 1 : 0)
        let local = seconds + Int64(zone.secondsFromGMT(for: Date(timeIntervalSince1970: Double(ms) / 1000)))
        self.init(epochDay: Int(local >= 0 ? local / 86_400 : (local - 86_399) / 86_400))
    }

    /// Exactly `2027-01-31`.
    init?(iso: String) {
        let text = Array(iso.utf8)
        guard text.count == 10, text[4] == 45, text[7] == 45 else { return nil }
        func number(_ range: Range<Int>) -> Int? {
            text[range].allSatisfy { (48...57).contains($0) } ? Int(String(decoding: text[range], as: UTF8.self)) : nil
        }
        guard let year = number(0..<4), let month = number(5..<7), let day = number(8..<10) else { return nil }
        self.init(year: year, month: month, day: day)
    }

    var epochDay: Int {
        let y = month <= 2 ? year - 1 : year
        let era = (y >= 0 ? y : y - 399) / 400
        let yoe = y - era * 400
        let doy = (153 * (month > 2 ? month - 3 : month + 9) + 2) / 5 + day - 1
        return era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    var iso: String { String(format: "%04d-%02d-%02d", year, month, day) }
    func plus(days: Int) -> LocalDay { LocalDay(epochDay: epochDay + days) }
    func days(until other: LocalDay) -> Int { other.epochDay - epochDay }
    /// Monday is 0.
    var weekday: Int { ((epochDay % 7) + 10) % 7 }
    var weekdayName: String { LocalDay.weekdays[weekday] }
    var shortWeekday: String { String(weekdayName.prefix(3)) }
    /// `Jan 6`
    var short: String { "\(LocalDay.months[month - 1]) \(day)" }
    /// `Wed, Jan 6`
    var dated: String { "\(shortWeekday), \(short)" }

    static func < (a: LocalDay, b: LocalDay) -> Bool { a.epochDay < b.epochDay }
}

struct PlanEvent: Equatable {
    let date: LocalDay
    let days: Int
    let monthly: Bool

    private var verb: String { monthly ? "Renews" : days < 0 ? "Ended" : "Ends" }
    var relative: String {
        switch days {
        case 0: return "Today"
        case 1: return "Tomorrow"
        case -1: return "Yesterday"
        default: return days < 0 ? "\(-days) days ago" : "In \(days) days"
        }
    }
    var caption: String { "\(verb) \(date.short)" }
    var title: String { "\(verb) \(date.short), \(date.year)" }
    var label: String { "\(title)  ·  \(relative)" }
}

// Retain the original date. A January 31 plan renews on February's last day
// and returns to the 31st in March even when the phone was offline.
struct PlanDate: Equatable {
    let kind: String
    let date: LocalDay

    init?(kind: String, date: LocalDay) {
        guard kind == "monthly" || kind == "ends", (2000...2199).contains(date.year) else { return nil }
        self.kind = kind
        self.date = date
    }

    init?(_ value: JSONObject?) {
        guard let value, value.count == 2, let kind = value["kind"] as? String,
              let raw = value["date"] as? String, let date = LocalDay(iso: raw) else { return nil }
        self.init(kind: kind, date: date)
    }

    func next(_ today: LocalDay) -> PlanEvent {
        let monthly = kind == "monthly"
        var at = date
        if monthly, date < today {
            func occurrence(_ year: Int, _ month: Int) -> LocalDay {
                LocalDay(year: year, month: month, day: min(date.day, LocalDay.length(year: year, month: month)))!
            }
            at = occurrence(today.year, today.month)
            if at < today {
                at = today.month == 12 ? occurrence(today.year + 1, 1) : occurrence(today.year, today.month + 1)
            }
        }
        return PlanEvent(date: at, days: today.days(until: at), monthly: monthly)
    }

    var encoded: String { JSON.text(["kind": kind, "date": date.iso]) ?? "" }
}

/// Renewal and end dates. Both sets live with the connection and go when it changes.
enum Plans {
    private static let local = "subscription.local."
    private static let server = "subscription.server."

    private static func read(_ saved: [String: String], _ key: String) -> PlanDate? {
        PlanDate(saved[key].flatMap(JSON.object))
    }

    static func local(_ saved: [String: String], _ id: String) -> PlanDate? { read(saved, local + id) }
    static func server(_ saved: [String: String], _ id: String) -> PlanDate? { read(saved, server + id) }

    static func next(_ saved: [String: String], _ id: String, today: LocalDay) -> PlanEvent? {
        (local(saved, id) ?? server(saved, id))?.next(today)
    }

    /// A date set on this phone wins over the server's. False when the account is gone.
    static func save(_ saved: inout [String: String], id: String, plan: PlanDate?) -> Bool {
        guard !(saved["host"] ?? "").isEmpty, saved[id] != nil, saved["devicesOnly"] != "1",
              id == higgsfieldId || providerNames[providerOf(id)] != nil else { return false }
        saved[local + id] = plan?.encoded
        return true
    }

    // Called only for an accepted snapshot. Failed syncs keep both dates. No
    // remote snapshot ever replaces a local edit.
    static func reconcile(_ saved: inout [String: String], ids: Set<String>, source: JSONObject?) {
        for key in Array(saved.keys) {
            if key.hasPrefix(server) { saved[key] = nil }
            // A devices-only feed can temporarily hide all accounts. A removed
            // extra slot must not pass its reminder to a later account with that ID.
            if key.hasPrefix(local), !ids.isEmpty {
                let id = String(key.dropFirst(local.count))
                if !ids.contains(id), providerOf(id) != id { saved[key] = nil }
            }
        }
        guard let source else { return }
        for id in ids {
            guard let plan = PlanDate(source[id] as? JSONObject) else { continue }
            saved[server + id] = plan.encoded
        }
    }
}
