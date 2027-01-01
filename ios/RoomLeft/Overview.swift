import Foundation

/// How long a device's reading counts as live, by the server's clock.
let liveFor: Int64 = 45_000
private let nearReset = 60 * minuteMs

/// How this device writes a moment. Tests pin the zone and the clock style.
struct Wall {
    var zone: TimeZone = .current
    /// Decides the decimal mark in a figure.
    var locale: Locale = .current
    /// `9:41 AM` or `09:41`, as set on the device.
    var time: (Int64) -> String = { ms in
        Date(timeIntervalSince1970: Double(ms) / 1000).formatted(date: .omitted, time: .shortened)
    }

    func day(_ ms: Int64) -> LocalDay { LocalDay(ms: ms, zone: zone) }

    /// A time today, or the date and the time.
    func short(_ at: Int64, now: Int64) -> String {
        day(at) == day(now) ? time(at) : "\(day(at).short) · \(time(at))"
    }
}

func remaining(_ time: Int64, _ now: Int64) -> String {
    let mins = (time - now + minuteMs - 1) / minuteMs
    if mins <= 0 { return "Due" }
    if mins >= 1440 { return "\(mins / 1440)d \(mins % 1440 / 60)h" }
    return mins >= 60 ? "\(mins / 60)h \(mins % 60)m" : "\(mins)m"
}

extension Capacity {
    var availablePercent: Int {
        if available == 0 { return 0 }
        if available == total { return 100 }
        return min(99, max(1, Int((Double(available) * 100 / Double(total)).rounded())))
    }
}

/// One set of facts and attention rules for every place that lists accounts.
struct OverviewAI: Equatable, Identifiable {
    let id: String
    let name: String
    let value: String
    let reset: String
    var percent: Int? = nil
    var stale = false
    var low = false
    // [title] is the name inside a sentence. A blocked account is [out], returns
    // in [back] and has waited through [elapsed] percent of the window that
    // holds it. [soon] is a reset within the hour.
    var title: String
    var out = false
    var back: String? = nil
    var elapsed: Int? = nil
    var soon = false
}

/// A device as it arrived: this iPhone, or one the server reported.
struct DeviceReport: Equatable {
    /// Nil for this iPhone or iPad.
    var id: String?
    var name: String
    var os: String
    /// When it was measured, by this phone's clock.
    var at: Int64?
    /// Nil when the list could not be fetched and the reading is a saved one.
    var online: Bool? = true
    var ram: Capacity?
    var disk: Capacity?
    var cpu: Double? = nil
    /// Why there are no figures, when the usual reasons do not apply.
    var waiting: String? = nil
}

extension Capacity: Equatable {
    static func == (a: Capacity, b: Capacity) -> Bool { a.total == b.total && a.available == b.available }
}

struct OverviewDevice: Equatable, Identifiable {
    let key: String?
    let name: String
    let symbol: String
    let ram: Capacity?
    let disk: Capacity?
    var state: String? = nil
    var lowRam = false
    var lowDisk = false
    var cpu: Int? = nil

    var id: String { key ?? "" }
}

struct OverviewAlert: Equatable {
    let id: String?
    let value: String
    let label: String
    var name = ""
    var at: Int64? = nil
}

struct Overview: Equatable {
    var ai: [OverviewAI] = []
    var devices: [OverviewDevice] = []
    var lowAI: OverviewAlert? = nil
    var lowDevice: OverviewAlert? = nil
    var reminder: OverviewAlert? = nil
    var stamp = ""
    /// The next moment at which something here stops being true.
    var nextChange: Int64? = nil
}

extension Reading {
    func title(among rows: [Reading]) -> String {
        let provider = providerOf(id)
        let base = provider == "grok" ? "Grok" : providerNames[provider] ?? name
        if let nickname, !rows.contains(where: { $0.id != id && providerOf($0.id) == provider && $0.nickname == nickname }) {
            return "\(base) \(nickname)"
        }
        return accountNumber != nil ? name : base
    }

    func condition(_ now: Int64, _ weekly: Bool) -> String {
        if issue != nil && checkedAt == 0 { return "Check setup" }
        if !fresh(now) { return "Saved" }
        if limits.isEmpty || limits.contains(where: { !$0.active(now) }) { return "Reset due" }
        if availability == "blocked" { return "At limit" }
        if availability == "partial" { return "Partial" }
        if !ready(now) { return "Unknown" }
        let left = featured(now, weekly)?.left ?? 100
        return left <= 10 ? "Nearly out" : left <= 30 ? "Low" : "Ready"
    }
}

func deviceSymbol(_ os: String) -> String {
    switch os.lowercased() {
    case "ios", "android": return "iphone"
    case "ipados": return "ipad"
    case "linux": return "server.rack"
    case "macos": return "laptopcomputer"
    default: return "desktopcomputer"
    }
}

func overview(now: Int64, readings: [Reading], balance: Higgsfield?, devices reports: [DeviceReport],
              weekly: Bool, synced: Int64, wall: Wall = Wall(), plans: (String) -> PlanEvent?) -> Overview {
    var next: Int64?
    func change(_ at: Int64) {
        if at > now, at < (next ?? .max) { next = at }
    }
    var lowAI: OverviewAlert?
    var lowest = 10
    struct Reset {
        let at: Int64
        let id: String
        let title: String
        let quota: Quota
        let featured: Bool
    }
    var resets: [Reset] = []
    var ai: [OverviewAI] = readings.map { reading -> OverviewAI in
        let title = reading.title(among: readings)
        let name = reading.usesWeekly(weekly) ? "\(title) · Weekly" : title
        let plan = plans(reading.id)
        let quota = reading.featured(now, weekly)
        var state: String?
        if let plan, plan.days < 0 {
            state = "Ended"
        } else if !reading.fresh(now) {
            state = reading.checkedAt > 0 ? "Saved" : "No report"
        } else if !["ready", "partial", "blocked"].contains(reading.availability) {
            state = "Unknown"
        } else if reading.limits.contains(where: { !$0.active(now) }) {
            state = "Reset due"
        } else if quota == nil {
            state = "No report"
        }
        if reading.fresh(now) { change(reading.checkedAt + freshFor + 1) }
        let low = state == nil && (quota?.left ?? 100) < 10
        if low, let quota, quota.left < lowest {
            lowest = quota.left
            let label = quota.account ? name : "\(name) \(quota.label)"
            lowAI = OverviewAlert(id: reading.id, value: quota.percentText, label: "\(label) left")
        }
        // A session can roll over before the limiting weekly allowance. Only
        // suggest a usable window, never a model sublimit or a duplicate low.
        for window in reading.limits {
            guard let at = window.resetAt else { continue }
            change(at)
            if state != nil || reading.availability != "ready" || window.reached ||
                !(0...100).contains(window.left) || (!window.account && !window.pool) ||
                (reading.usesWeekly(weekly) && !window.accountWeek) { continue }
            change(at - nearReset)
            guard at - now >= 1, at - now <= nearReset else { continue }
            let label = quota == window && window.account ? name : "\(name) \(window.label)"
            resets.append(Reset(at: at, id: reading.id, title: label, quota: window, featured: quota == window))
        }
        let out = state == nil && reading.availability == "blocked"
        let back = out ? reading.backAt(now) : nil
        let held = !out ? nil : reading.limits.first { $0.reached && $0.resetAt == back }
            ?? quota.flatMap { $0.reached ? $0 : nil }
        var elapsed: Int?
        if let start = held?.startAt, let end = held?.resetAt, now >= start, now < end {
            elapsed = Int((now - start) * 100 / (end - start))
        }
        let shown = state == nil ? back ?? quota?.resetAt : nil
        if let shown { change(shown - nearReset) }
        // The day line drops a return or an expiring credit the moment it passes.
        if let back { change(back) }
        reading.expiries.forEach(change)
        return OverviewAI(
            id: reading.id, name: name, value: quota?.percentText ?? "—",
            reset: state ?? quota?.resetAt.map { remaining($0, now) } ?? "—",
            percent: quota?.left, stale: state != nil, low: low, title: title, out: out,
            back: back.map { remaining($0, now) }, elapsed: elapsed,
            soon: shown.map { $0 - now >= 1 && $0 - now <= nearReset } ?? false)
    }
    let reminder = resets.filter { !($0.id == lowAI?.id && $0.featured) }.min { $0.at < $1.at }.map { reset -> OverviewAlert in
        let value = reset.quota.percentText
        return OverviewAlert(id: reset.id, value: value,
                             label: "\(reset.title) · \(value) left · Resets in \(remaining(reset.at, now))",
                             name: reset.title, at: reset.at)
    }
    if let balance {
        let fresh = balance.fresh(now)
        if fresh { change(balance.checkedAt + freshFor + 1) }
        ai.append(OverviewAI(
            id: higgsfieldId, name: "Higgsfield", value: balance.credits.map { "\(creditAmount($0, locale: wall.locale)) cr" } ?? "—",
            reset: fresh ? plans(higgsfieldId)?.caption ?? "—" : "Saved", stale: !fresh, title: "Higgsfield"))
    }

    var lowDevice: OverviewAlert?
    var tightest = 1.0
    let devices: [OverviewDevice] = reports.map { report -> OverviewDevice in
        var state: String?
        if report.online == false {
            state = "Offline"
        } else if report.at == nil {
            state = report.waiting ?? "No report"
        } else if let at = report.at, report.online == nil || now - at < 0 || now - at > liveFor {
            state = "Saved"
        }
        if state == nil, let at = report.at { change(at + liveFor + 1) }
        func check(_ value: Capacity?, _ resource: String) -> Bool {
            guard state == nil, let value, value.available * 5 < value.total else { return false }
            let fraction = Double(value.available) / Double(value.total)
            if fraction < tightest {
                tightest = fraction
                let text = value.available > 0 && value.available * 100 < value.total ? "<1%"
                    : value.availablePercent == 20 ? "<20%" : "\(value.availablePercent)%"
                lowDevice = OverviewAlert(id: report.id, value: text, label: "\(report.name) \(resource) free")
            }
            return true
        }
        // A CPU figure says nothing once it is old.
        return OverviewDevice(
            key: report.id, name: report.name, symbol: deviceSymbol(report.os), ram: report.ram, disk: report.disk,
            state: state, lowRam: check(report.ram, "RAM"), lowDisk: check(report.disk, "disk"),
            cpu: state == nil ? report.cpu.map { Int($0.rounded()) } : nil)
    }
    let stamp = synced > 0 ? "AI · \(wall.short(synced, now: now))" : ""
    return Overview(ai: ai, devices: devices, lowAI: lowAI, lowDevice: lowDevice, reminder: reminder,
                    stamp: stamp, nextChange: next)
}
