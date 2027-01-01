import Foundation

enum Tone { case good, warn, bad }

/// The sentence on top of the home screen. [key] is the part of [title] that carries the color.
struct Verdict: Equatable {
    var title: String
    var detail = ""
    var key = ""
    var tone = Tone.good
    var id: String? = nil
    var device = false
}

/// Something that happens at a known clock time in the next 24 hours.
struct Moment: Equatable, Identifiable {
    let at: Int64
    let account: String
    let text: String
    var warn = false

    var id: String { "\(at) \(account) \(text)" }
}

struct DayMark: Equatable {
    let id: String
    let text: String
    var ends = false
}

struct WeekDay: Equatable, Identifiable {
    let date: LocalDay
    let marks: [DayMark]

    var id: Int { date.epochDay }
}

/// What to use now, what comes back today and what the week holds. The rows
/// themselves come from [Overview], so every list of accounts agrees.
struct Glance: Equatable {
    let verdict: Verdict
    let ready: Int?
    let total: Int
    let first: String?
    let today: [Moment]
    let week: [WeekDay]
}

private struct Spare {
    let over: Double
    let left: Int
    let at: Int64
}

private extension Reading {
    /// Room that would go to waste: a long window with far more left than the time
    /// to its reset. At an even pace both shrink together.
    func spare(_ now: Int64) -> Spare? {
        limits.compactMap { q -> Spare? in
            guard let start = q.startAt, let end = q.resetAt, !q.reached, end > now, end - start >= dayMs,
                  q.account || q.pool else { return nil }
            return Spare(over: Double(q.left) - Double(end - now) * 100 / Double(end - start), left: q.left, at: end)
        }.max { $0.over < $1.over }
    }
}

/// [outage] is a sync that failed for every account, which is no fault of any one of them.
func glance(now: Int64, readings: [Reading], data: Overview, busy: Bool = false, weekly: Bool,
            outage: String?, wall: Wall = Wall(), plans: (String) -> PlanEvent?) -> Glance {
    let rows = Dictionary(data.ai.map { ($0.id, $0) }) { first, _ in first }
    let today = wall.day(now)
    func title(_ id: String) -> String { rows[id]?.title ?? id }
    func dayName(_ at: Int64) -> String {
        let date = wall.day(at)
        let days = today.days(until: date)
        if days <= 0 { return "at \(wall.time(at))" }
        if days == 1 { return "tomorrow" }
        return days < 7 ? date.weekdayName : date.short
    }
    // A reset time stays true after its reading ages, so a saved one counts for a day.
    let dated = readings.filter { $0.checkedAt > 0 && now - $0.checkedAt >= -minuteMs && now - $0.checkedAt < dayMs }
    func inDay(_ at: Int64) -> Bool { at > now && at <= now + dayMs }

    var moments: [Moment] = []
    for row in dated {
        let name = title(row.id)
        let back = row.backAt(now)
        var resets: [(at: Int64, limits: [Quota])] = []
        for limit in row.limits {
            guard let at = limit.resetAt, inDay(at) else { continue }
            if let index = resets.firstIndex(where: { $0.at == at }) {
                resets[index].limits.append(limit)
            } else {
                resets.append((at, [limit]))
            }
        }
        for (at, limits) in resets {
            let what = limits.map(\.label).joined(separator: ", ") + (limits.count == 1 ? " refills" : " refill")
            moments.append(Moment(at: at, account: row.id, text: at == back ? "\(name) is back" : "\(name) \(what)"))
        }
        if let back, inDay(back), !resets.contains(where: { $0.at == back }) {
            moments.append(Moment(at: back, account: row.id, text: "\(name) is back"))
        }
        var expiring: [(at: Int64, count: Int)] = []
        for at in row.expiries where inDay(at) {
            if let index = expiring.firstIndex(where: { $0.at == at }) {
                expiring[index].count += 1
            } else {
                expiring.append((at, 1))
            }
        }
        for (at, count) in expiring {
            moments.append(Moment(at: at, account: row.id,
                                  text: "\(count) \(name) reset credit" + (count == 1 ? " expires" : "s expire"),
                                  warn: true))
        }
    }
    // Stable: two things at the same minute keep the order their accounts are listed in.
    moments = moments.enumerated().sorted { ($0.element.at, $0.offset) < ($1.element.at, $1.offset) }.map(\.element)

    let week: [WeekDay] = (0...7).map { offset -> WeekDay in
        let date = today.plus(days: offset)
        var marks: [DayMark] = []
        for row in dated {
            let refills = row.limits.contains { q in
                guard let end = q.resetAt else { return false }
                // Without a start, only a reset more than a day after the check proves a long window.
                let long = q.startAt.map { end - $0 >= dayMs } ?? (end - row.checkedAt > dayMs)
                return end > now && long && (q.account || q.pool) && wall.day(end) == date
            }
            if refills { marks.append(DayMark(id: row.id, text: "\(title(row.id)) refills")) }
        }
        for item in data.ai {
            guard let plan = plans(item.id), plan.days >= 0, plan.date == date else { continue }
            marks.append(DayMark(id: item.id, text: "\(item.title) \(plan.monthly ? "renews" : "ends")", ends: !plan.monthly))
        }
        return WeekDay(date: date, marks: marks)
    }

    // Use first: the most room about to be lost, on an account that works right now.
    var first: (reading: Reading, row: OverviewAI, spare: Spare)?
    for r in readings {
        guard let row = rows[r.id] else { continue }
        let failed = r.issue != nil && r.issue != outage
        if failed || !dated.contains(r) || !["ready", "partial"].contains(r.availability) || row.out || row.low ||
            r.limits.contains(where: { !$0.active(now) }) || (plans(r.id).map { $0.days < 0 } ?? false) { continue }
        guard let spare = r.spare(now), spare.over >= 25, spare.over > (first?.spare.over ?? -.infinity) else { continue }
        first = (r, row, spare)
    }

    // Trouble, in the order it can still be acted on. An account that is out for
    // days is already known, so it comes last.
    struct News {
        let rank: Double
        let text: String
        let key: String
        let tone: Tone
        let id: String?
        var device = false
    }
    var news: [News] = []
    for item in data.ai {
        let r = readings.first { $0.id == item.id }
        let plan = plans(item.id)
        if let plan, plan.days < 0 { continue }
        if let r, r.issue != nil, r.issue != outage {
            news.append(News(rank: 0, text: "\(item.title) needs a look", key: "needs a look", tone: .warn, id: item.id))
        } else if let r, item.out {
            if let back = r.backAt(now) {
                if back - now < dayMs {
                    let hour = wall.time(back)
                    news.append(News(rank: 1 + Double(back - now) / Double(dayMs) / 10,
                                     text: "\(item.title) is back at \(hour)", key: hour, tone: .bad, id: item.id))
                } else {
                    news.append(News(rank: 7, text: "\(item.title) is out until \(dayName(back))", key: "out",
                                     tone: .bad, id: item.id))
                }
            } else {
                news.append(News(rank: 7, text: "\(item.title) is out", key: "out", tone: .bad, id: item.id))
            }
        } else if let r, item.low {
            let quota = r.featured(now, weekly)
            let name = quota.map { $0.account ? item.title : "\(item.title) \($0.label)" } ?? item.title
            news.append(News(rank: 2 + Double(item.percent ?? 0) / 100, text: "\(name) is down to \(item.value)",
                             key: item.value, tone: .bad, id: item.id))
        }
        if let plan, !plan.monthly, (0...7).contains(plan.days) {
            let day = plan.days == 0 ? "today" : plan.days == 1 ? "tomorrow" : plan.date.weekdayName
            news.append(News(rank: 6, text: "\(item.title) ends \(day)", key: "ends", tone: .warn, id: item.id))
        }
    }
    if let hint = data.reminder, let at = hint.at, hint.id != first?.reading.id {
        let unused = "\(hint.value) unused"
        news.append(News(rank: 5, text: "\(hint.name) resets in \(remaining(at, now)), \(unused)", key: unused,
                         tone: .good, id: hint.id))
    }
    for device in data.devices where device.lowRam || device.lowDisk {
        func share(_ space: Capacity?) -> Double { space.map { Double($0.available) / Double($0.total) } ?? 1 }
        let memory = device.lowRam && (!device.lowDisk || share(device.ram) < share(device.disk))
        let what = memory ? "memory" : "disk"
        news.append(News(rank: 3 + share(memory ? device.ram : device.disk), text: "\(device.name) is low on \(what)",
                         key: "low on \(what)", tone: .warn, id: device.key, device: true))
    }
    news = news.enumerated().sorted { ($0.element.rank, $0.offset) < ($1.element.rank, $1.offset) }.map(\.element)

    let known = data.ai.contains { $0.value != "—" } || data.devices.contains { $0.ram != nil || $0.disk != nil }
    let live = readings.filter { $0.fresh(now) }.count
    // Every reading is a saved one. Nothing here may claim to be how things are now.
    let aged = !readings.isEmpty && live == 0
    let next = moments.first.map { "Next: \($0.text), \(wall.time($0.at))." }
    let verdict: Verdict
    if !known {
        verdict = Verdict(title: busy ? "Checking…" : "Refresh to see your room",
                          detail: "Subscriptions and devices, in one look.")
    } else if let first {
        let was = first.reading.fresh(now) ? "" : "was "
        let why = "Refills \(dayName(first.spare.at)), \(was)\(first.spare.left >= 70 ? "mostly" : "partly") unused"
        let also = news.first.flatMap { why.count + $0.text.count <= 58 ? $0.text : nil }
        verdict = Verdict(title: "Use \(first.row.title) first",
                          detail: [why, also].compactMap { $0 }.joined(separator: ". ") + ".",
                          key: first.row.title, tone: .good, id: first.reading.id)
    } else if news.isEmpty, aged {
        verdict = Verdict(title: "Saved readings",
                          detail: ["Refresh for a current look.", next].compactMap { $0 }.joined(separator: " "))
    } else if let top = news.first {
        let rest = news.dropFirst().map(\.text)
        let two = Array(rest.prefix(2))
        let said = two.joined(separator: ". ").count <= 58 ? two : Array(rest.prefix(1))
        let others = data.ai.count + data.devices.count - Set(news.map(\.id)).count
        let tail: String? = said.count != rest.count || others <= 0 ? nil
            : aged ? "AI readings are saved." : "The rest has room."
        verdict = Verdict(title: top.text, detail: (said.map { "\($0)." } + [tail].compactMap { $0 }).joined(separator: " "),
                          key: top.key, tone: top.tone, id: top.id, device: top.device)
    } else {
        verdict = Verdict(title: "Plenty of room", detail: next ?? "Nothing needs you.")
    }
    return Glance(verdict: verdict, ready: live == 0 ? nil : readings.filter { $0.ready(now) }.count,
                  total: readings.count, first: first?.reading.id, today: moments, week: week)
}
