import Foundation

// Run with the model files and the Rust readers. No device, account or network required.
// The expectations follow the Android app's unit tests, so both phones agree.

private var failures = 0

private func same<T: Equatable>(_ got: T, _ want: T, line: UInt = #line) {
    if got != want {
        failures += 1
        print("line \(line): got \(got), want \(want)")
    }
}

private func yes(_ condition: Bool, _ note: String = "", line: UInt = #line) {
    if !condition {
        failures += 1
        print("line \(line): expected true \(note)")
    }
}

// Friday, January 15, 2027 at 08:00 in a zone without daylight saving.
private let now: Int64 = 1_800_000_000_000
private let hour = 60 * minuteMs
private let wall = Wall(zone: TimeZone(identifier: "UTC")!, locale: Locale(identifier: "en_US")) { ms in
    let minutes = Int(ms / minuteMs % 1440)
    return String(format: "%02d:%02d", minutes / 60, minutes % 60)
}
private let today = wall.day(now)
private let host = "demo.tail123.ts.net:8443"
private let roomy = Capacity(total: 1_000, available: 600)
private let phone = DeviceReport(id: nil, name: "This iPhone", os: "ios", at: now, ram: roomy, disk: roomy)

private func week(_ left: Int, _ resetIn: Int64, _ label: String = "Weekly") -> Quota {
    Quota(label: label, left: left, resetAt: now + resetIn, accountWeek: true, id: label,
          startAt: now + resetIn - 7 * dayMs, reached: left == 0, account: true)
}

private func session(_ left: Int, _ resetIn: Int64) -> Quota {
    Quota(label: "5-hour", left: left, resetAt: now + resetIn, id: "5-hour", startAt: now + resetIn - 5 * hour,
          reached: left == 0, account: true)
}

private func model(_ label: String, _ left: Int, _ resetIn: Int64, start: Int64? = nil) -> Quota {
    Quota(label: label, left: left, resetAt: now + resetIn, id: label, startAt: start, reached: left == 0, account: false)
}

private func reading(_ id: String, _ limits: Quota...) -> Reading {
    Reading(id: id, name: providerNames[providerOf(id)]!, checkedAt: now, limits: limits, availability: "ready")
}

private func rows(_ readings: [Reading], devices: [DeviceReport] = [phone], outage: String? = nil,
                  plans: (String) -> PlanEvent? = { _ in nil }) -> Overview {
    overview(now: now, readings: readings, balance: nil, devices: devices, weekly: true, synced: 0, wall: wall,
             plans: plans)
}

private func look(_ readings: [Reading], devices: [DeviceReport] = [phone], busy: Bool = false,
                  outage: String? = nil, plans: (String) -> PlanEvent? = { _ in nil }) -> Glance {
    glance(now: now, readings: readings, data: rows(readings, devices: devices, plans: plans), busy: busy,
           weekly: true, outage: outage, wall: wall, plans: plans)
}

private func accounts() {
    same(providerOf("codex-work"), "codex")
    same(providerOf("codex"), "codex")
    for odd in ["codex-", "codex-../other", "codex-X", "codex-_work", "codex-" + String(repeating: "x", count: 33),
                "other-work", "host"] {
        same(providerOf(odd), odd)
    }
    same(accountKeys(["grok", "codex-b", "host", "codex", "claude-z", "codex-a", "codex-c", "codex-d", "codex-e"]),
         ["claude-z", "codex", "codex-a", "codex-b", "codex-c", "grok"])
    same(nickname(["label": "  Team (2) "]), "Team (2)")
    same(nickname(["label": "Ünïcode 9"]), "Ünïcode 9")
    for unsafe in ["person@example.test", "Account\u{202e}12", String(repeating: "Z", count: 25), "...", "", "a/b"] {
        same(nickname(["label": unsafe]), nil)
    }
    same(nickname(["label": ["email": "x"]]), nil)
}

private func calendar() {
    same(LocalDay(epochDay: 0).iso, "1970-01-01")
    same(today.iso, "2027-01-15")
    same(today.weekdayName, "Friday")
    same(today.dated, "Fri, Jan 15")
    same(LocalDay(ms: -1, zone: wall.zone).iso, "1969-12-31")
    same(LocalDay(ms: now, zone: TimeZone(secondsFromGMT: 16 * 3600)!).iso, "2027-01-16")
    for value in [-100_000, -1, 0, 59, 11_016, 19_782, 47_540, 90_000] {
        let date = LocalDay(epochDay: value)
        same(date.epochDay, value)
        same(LocalDay(iso: date.iso), date)
    }
    same(LocalDay(iso: "2028-02-29")?.plus(days: 1).iso, "2028-03-01")
    for bad in ["2027-02-29", "2027-13-01", "2027-00-10", "2027-1-01", "2027-01-1", "20270101", "2027/01/01",
                "2027-01-01 ", "٢٠٢٧-01-01"] {
        yes(LocalDay(iso: bad) == nil, bad)
    }

    func day(_ iso: String) -> LocalDay { LocalDay(iso: iso)! }
    let plan = PlanDate(kind: "monthly", date: day("2027-01-31"))!
    same(plan.next(day("2026-09-28")).date, plan.date)
    same(plan.next(plan.date).relative, "Today")
    same(plan.next(day("2027-02-01")).date, day("2027-02-28"))
    same(plan.next(day("2027-03-01")).date, day("2027-03-31"))
    same(plan.next(day("2028-02-28")).date, day("2028-02-29"))
    same(PlanDate(kind: "monthly", date: day("2026-12-10"))!.next(day("2029-12-31")).date, day("2030-01-10"))
    let end = PlanDate(kind: "ends", date: plan.date)!
    same(end.next(day("2027-01-30")).relative, "Tomorrow")
    same(end.next(end.date).title, "Ends Jan 31, 2027")
    same(end.next(day("2027-05-03")).title, "Ended Jan 31, 2027")
    same(end.next(day("2027-05-03")).relative, "92 days ago")
    same(plan.next(day("2027-02-01")).caption, "Renews Feb 28")
    same(PlanDate(JSON.object(plan.encoded)), plan)
    for invalid in [#"{"kind":"monthly","date":"2027-02-29"}"#, #"{"kind":"monthly","date":"1999-01-01"}"#,
                    #"{"kind":"yearly","date":"2027-03-04"}"#,
                    #"{"kind":"monthly","date":"2027-03-04","private":"ignored"}"#, "{}"] {
        yes(PlanDate(JSON.object(invalid)) == nil, invalid)
    }
}

private func savedRow() -> String {
    """
    {"id":"codex","checkedAt":\(now),"availability":"ready",
     "limits":[{"label":"Weekly","scope":"account","kind":"weekly","left":76,"resetAt":\(now + 600_000)},
               {"label":"5-hour","scope":"account","kind":"session","left":14,"resetAt":\(now + 300_000)}],
     "balance":"54 credits","credits":3,"expiries":[\(now + 3_000),\(now + 4_000)]}
    """
}

private func decoding() {
    let packet = """
    {"version":1,"providers":{"codex":{"report":{},"checkedAt":\(now),"offsetSecs":25200},
     "grok":{"report":{},"checkedAt":\(now + 90_000),"offsetSecs":3600},
     "claude":{"error":"spent"},"extra":{"name":"not allowed"}}}
    """
    var calls = 0
    let result = Store.decode(Data(packet.utf8), now: now) { id, _, at, zone in
        calls += 1
        same(id, "codex")
        same(at, now)
        same(zone, 25_200)
        return savedRow()
    }
    same(calls, 1)
    same(result?.rows.map(\.id), ["claude", "codex", "grok"])
    same(result?.rows[0].row["error"] as? String, "spent")
    same(result?.rows[1].row["balance"] as? String, "54 credits")
    same(result?.rows[2].row["error"] as? String, "unreadable")

    // A reader that answers for another account or another moment is not believed.
    for reply in [#"{"id":"claude","checkedAt":\#(now)}"#, #"{"id":"codex","checkedAt":\#(now - 1)}"#, "[]", ""] {
        let odd = Store.decode(Data(#"{"version":1,"providers":{"codex":{"report":{},"checkedAt":\#(now),"offsetSecs":0}}}"#.utf8),
                               now: now) { _, _, _, _ in reply }
        same(odd?.rows.first?.row["error"] as? String, "unreadable")
    }
    for body in ["", "[]", #"{"version":2,"providers":{}}"#, #"{"version":true,"providers":{}}"#,
                 #"{"version":1,"providers":{}}"#, #"{"version":1,"providers":{"extra":{}}}"#] {
        yes(Store.decode(Data(body.utf8), now: now) { _, _, _, _ in "{}" } == nil, body)
    }
    // A server explicitly configured with no AI providers sends an empty, versioned feed.
    let empty = Store.decode(Data(#"{"version":1,"providers":{},"serverVersion":"0.3.9","automatic":true}"#.utf8),
                             now: now) { _, _, _, _ in "{}" }
    same(empty?.rows.count, 0)
    same(empty?.serverVersion, "0.3.9")
    same(empty?.automatic, true)
    same(Store.decode(Data(#"{"version":1,"providers":{"claude":{"error":"pending"}},"serverVersion":"1.2","automatic":1}"#.utf8),
                      now: now) { _, _, _, _ in "{}" }?.automatic, nil)

    // Unknown slots are dropped, and no label or payload that could name a person is kept.
    var encoded: JSONObject = [:]
    func entry(_ label: Any) -> JSONObject { ["label": label, "error": "pending", "report": ["accountId": "DO NOT SAVE"]] }
    for key in ["host", "automatic", "codex-", "codex-../other", "codex-X", "codex-_work",
                "codex-" + String(repeating: "x", count: 33), "other-work"] {
        encoded[key] = entry("Bad key")
    }
    encoded["codex"] = entry("person@example.test")
    encoded["codex-a"] = entry("Account\u{202e}12")
    encoded["codex-b"] = entry(["email": "DO NOT SAVE"])
    encoded["codex-c"] = entry(String(repeating: "Z", count: 25))
    encoded["codex-d"] = entry("Team (2)")
    encoded["codex-e"] = entry("Over limit")
    let body = try! JSONSerialization.data(withJSONObject: ["version": 1, "providers": encoded])
    let unsafe = Store.decode(body, now: now) { _, _, _, _ in fatalError("An error envelope must not reach the reader") }!
    same(unsafe.rows.map(\.id), ["codex", "codex-a", "codex-b", "codex-c", "codex-d"])
    yes(!unsafe.rows.contains { JSON.text($0.row)!.contains("DO NOT SAVE") })
    var saved = ["host": host]
    Store.finish(&saved, target: host, packet: unsafe, issue: nil, at: now)
    same(Store.load(saved).map(\.name), ["Codex 1", "Codex 2", "Codex 3", "Codex 4", "Codex 5 · Team (2)"])
    same(saved["host"], host)
    yes(!saved.values.contains { $0.contains("DO NOT SAVE") })
}

private func storing() {
    var saved = ["host": host, "autoSubscriptions": "1"]
    let packet = """
    {"version":1,"providers":{
      "codex-work":{"label":"Studio","report":{"left":81},"checkedAt":\(now),"offsetSecs":0},
      "codex":{"label":"Personal","report":{"left":22},"checkedAt":\(now),"offsetSecs":0}},
     "serverVersion":"0.3.9","automatic":false}
    """
    func decode(at: Int64 = now) -> Packet {
        Store.decode(Data(packet.replacingOccurrences(of: "\(now)", with: "\(at)").utf8), now: at) { id, report, moment, _ in
            same(id, "codex")
            let left = JSON.integer(JSON.object(report)?["left"]) ?? -1
            return """
            {"id":"codex","checkedAt":\(moment),"availability":"ready","limits":[{"id":"week","label":"Weekly",
             "scope":"account","kind":"weekly","left":\(left),"startAt":\(now - dayMs),"resetAt":\(now + 6 * dayMs)}],
             "balance":"\(left) credits"}
            """
        }!
    }
    let first = decode()
    same(first.rows.map(\.id), ["codex", "codex-work"])
    same(first.rows[1].row["id"] as? String, "codex-work")

    // Another server's answer never lands here.
    Store.finish(&saved, target: "other.tail123.ts.net:8443", packet: first, issue: nil, at: now)
    same(saved, ["host": host, "autoSubscriptions": "1"])

    Store.finish(&saved, target: host, packet: first, issue: nil, at: now)
    var list = Store.load(saved)
    same(list.map(\.name), ["Codex 1 · Personal", "Codex 2 · Studio"])
    same(list.map { $0.featured(now, true)?.left }, [22, 81])
    same(list.map(\.balance), ["22 credits", "81 credits"])
    same(list.map { $0.title(among: list) }, ["Codex Personal", "Codex Studio"])
    same(list.map(\.accountNumber), [1, 2])
    yes(list.allSatisfy { $0.fresh(now) && $0.ready(now) && $0.limits[0].accountWeek })
    same(Store.synced(saved), now)
    same(saved["serverVersion"], "0.3.9")
    same(saved["serverAuto"], "0")
    same(saved["autoSubscriptions"], "1")
    same(list[0].limits[0].history, [Point(at: now, left: 22)])

    // Later checks in one window add to its history. The same bucket keeps its latest point.
    Store.finish(&saved, target: host, packet: decode(at: now + 2 * hour), issue: nil, at: now + 2 * hour)
    Store.finish(&saved, target: host, packet: decode(at: now + 2 * hour + minuteMs), issue: nil, at: now + 2 * hour + minuteMs)
    same(Store.load(saved)[0].limits[0].history.map(\.at), [now, now + 2 * hour + minuteMs])
    Store.finish(&saved, target: host, packet: first, issue: nil, at: now)
    same(Store.load(saved)[0].limits[0].history.map(\.at), [now])

    func update(_ error: String, label: String = "Studio") -> [Reading] {
        var failed = first
        failed.rows[1].row = ["error": error, "label": label, "id": "codex-work"]
        Store.finish(&saved, target: host, packet: failed, issue: nil, at: now)
        return Store.load(saved)
    }
    // A passing failure keeps the last reading, marked as no longer current.
    same(update("timeout").last?.balance, "81 credits")
    list = Store.load(saved)
    yes(!list[1].fresh(now) && list[0].fresh(now))
    same(list[1].issue, "timeout")
    // A renamed slot is another account, and a signed-out one has nothing to show.
    same(update("timeout", label: "New job").last?.balance, nil)
    Store.finish(&saved, target: host, packet: first, issue: nil, at: now)
    same(update("signed_out").last?.balance, nil)
    same(Store.load(saved).first?.balance, "22 credits")

    var fewer = first
    fewer.rows.removeLast()
    Store.finish(&saved, target: host, packet: fewer, issue: nil, at: now)
    same(Store.load(saved).map(\.name), ["Codex · Personal"])
    yes(saved["codex-work"] == nil)

    // A failed sync keeps every reading and only says why.
    Store.finish(&saved, target: host, packet: nil, issue: "offline", at: now + hour)
    list = Store.load(saved)
    same(list.map(\.issue), ["offline"])
    same(list[0].balance, "22 credits")
    yes(!list[0].fresh(now))
    same(Store.synced(saved), now)
    same(saved["autoSubscriptions"], "1")

    // Pausing every provider hides the saved quotas without deleting them.
    let none = Store.decode(Data(#"{"version":1,"providers":{},"serverVersion":"0.3.9"}"#.utf8), now: now) { _, _, _, _ in "" }
    Store.finish(&saved, target: host, packet: none, issue: nil, at: now)
    yes(Store.load(saved).isEmpty && saved["codex"] != nil)
    yes(saved["serverAuto"] == nil)
    Store.finish(&saved, target: host, packet: first, issue: nil, at: now)
    same(Store.load(saved).count, 2)
}

private func credits() {
    var saved = ["host": host]
    func receive(_ entry: String, at: Int64 = now) {
        let body = #"{"version":1,"providers":{"higgsfield":\#(entry)},"serverVersion":"0.3.1"}"#
        Store.finish(&saved, target: host, packet: Store.decode(Data(body.utf8), now: at) { _, _, _, _ in "" },
                     issue: nil, at: at)
    }
    receive(#"{"checkedAt":\#(now),"report":{"credits":325.5,"plan":" Pro ","workspace":"DO NOT SAVE"}}"#)
    var balance = Store.higgsfield(saved)
    same(balance, Higgsfield(credits: 325.5, plan: "Pro", checkedAt: now, issue: nil))
    yes(balance?.fresh(now) == true && !saved.values.contains { $0.contains("DO NOT SAVE") })
    yes(Store.load(saved).isEmpty)
    same(creditAmount(325.5, locale: wall.locale), "325.5")
    same(creditAmount(1_234.56789, locale: wall.locale), "1,234.5679")
    same(creditAmount(0.00001, locale: wall.locale), "<0.0001")
    same(creditAmount(0, locale: wall.locale), "0")

    // A passing failure keeps the last balance. Signing out does not.
    receive(#"{"error":"timeout"}"#)
    balance = Store.higgsfield(saved)
    same(balance?.credits, 325.5)
    same(balance?.issue, "timeout")
    yes(balance?.fresh(now) == false)
    receive(#"{"error":"signed_out"}"#)
    same(Store.higgsfield(saved), Higgsfield(credits: nil, plan: nil, checkedAt: 0, issue: "signed_out"))
    receive(#"{"checkedAt":\#(now),"report":{"credits":0}}"#)
    same(Store.higgsfield(saved)?.credits, 0)
    for bad in [#"{"checkedAt":\#(now),"report":{"credits":-1}}"#, #"{"checkedAt":\#(now),"report":{"credits":"5"}}"#,
                #"{"checkedAt":\#(now).5,"report":{"credits":5}}"#, #"{"checkedAt":\#(now + 2 * minuteMs),"report":{"credits":5}}"#,
                #"{"checkedAt":\#(now),"report":{"credits":true}}"#, #"{"checkedAt":"\#(now)","report":{"credits":5}}"#, "null", "7"] {
        same(Higgsfield.decode(JSON.object(#"{"v":\#(bad)}"#)?["v"] as? JSONObject, now: now)["error"] as? String, "unreadable")
    }
    same(Higgsfield.decode(["error": "choose_workspace"], now: now)["error"] as? String, "choose_workspace")
    same(Higgsfield.decode(["error": "other"], now: now)["error"] as? String, "unreadable")
    yes(Higgsfield.decode(["checkedAt": now, "report": ["credits": 5, "plan": "Bad/plan"]], now: now)["plan"] == nil)
}

private func dates() {
    var saved = ["host": host]
    let supplied = PlanDate(kind: "monthly", date: today.plus(days: 6))!
    let changed = PlanDate(kind: "ends", date: today.plus(days: 3))!
    let body = """
    {"version":1,"providers":{"codex":{"error":"pending"},"codex-work":{"error":"pending"},
     "higgsfield":{"checkedAt":\(now),"report":{"credits":5}}},"subscriptions":{"higgsfield":\(supplied.encoded)}}
    """
    let packet = Store.decode(Data(body.utf8), now: now) { _, _, _, _ in "" }!
    var bare = packet
    bare.subscriptions = nil
    func next(_ id: String) -> PlanEvent? { Plans.next(saved, id, today: today) }
    Store.finish(&saved, target: host, packet: packet, issue: nil, at: now)
    same(next(higgsfieldId), supplied.next(today))
    same(next("codex"), nil)
    Store.finish(&saved, target: host, packet: nil, issue: "offline", at: now)
    yes(Plans.save(&saved, id: higgsfieldId, plan: changed))
    yes(Plans.save(&saved, id: "codex-work", plan: supplied))
    // The server's date is a fallback. An edit on this phone survives a sync.
    Store.finish(&saved, target: host, packet: packet, issue: nil, at: now)
    same(Plans.local(saved, higgsfieldId), changed)
    same(next(higgsfieldId), changed.next(today))
    same(next("codex-work"), supplied.next(today))
    same(next("codex"), nil)
    yes(!Plans.save(&saved, id: "codex-another", plan: changed))
    yes(!Plans.save(&saved, id: "host", plan: changed))
    yes(Plans.save(&saved, id: higgsfieldId, plan: nil))
    same(next(higgsfieldId), supplied.next(today))
    var fewer = bare
    fewer.rows.removeAll { $0.id == "codex-work" }
    Store.finish(&saved, target: host, packet: fewer, issue: nil, at: now)
    same(Plans.local(saved, "codex-work"), nil)
    same(Plans.server(saved, higgsfieldId), nil)

    for invalid in [#"{"kind":"monthly","date":"2027-02-29"}"#, #"{"kind":"yearly","date":"2027-03-04"}"#, "{}", "null"] {
        var odd = packet
        odd.subscriptions = JSON.object(#"{"codex":\#(invalid),"higgsfield":\#(changed.encoded),"codex-ghost":\#(changed.encoded)}"#)
        Store.finish(&saved, target: host, packet: odd, issue: nil, at: now)
        same(next("codex"), nil)
        same(next("codex-ghost"), nil)
        same(next(higgsfieldId), changed.next(today))
    }
}

private func advice() {
    // A week with a day to go and 80% left wastes far more than one that just began.
    let spare = reading("codex", session(90, hour), week(80, dayMs))
    let fresh = reading("grok", week(95, 6 * dayMs + 12 * hour))
    var result = look([fresh, spare])
    same(result.first, "codex")
    same(result.verdict, Verdict(title: "Use Codex first", detail: "Refills tomorrow, mostly unused.", key: "Codex",
                                 tone: .good, id: "codex"))
    same(result.ready, 2)
    same(result.total, 2)
    same(look([reading("codex", week(60, dayMs))]).verdict.detail, "Refills tomorrow, partly unused.")
    // 25 points over an even pace is the line. A session never counts, however full.
    same(look([reading("codex", week(38, dayMs))]).first, nil)
    same(look([reading("codex", week(40, dayMs))]).first, "codex")
    same(look([reading("codex", session(100, hour))]).first, nil)
    same(look([reading("claude", model("Weekly · Fable", 90, dayMs, start: now - 6 * dayMs))]).first, nil)

    // Use first needs an account that works now.
    let full = week(90, dayMs)
    func first(_ change: (inout Reading) -> Void, plans: (String) -> PlanEvent? = { _ in nil }) -> String? {
        var row = reading("codex", full)
        change(&row)
        return look([row], plans: plans).first
    }
    same(first { _ in }, "codex")
    same(first { $0.availability = "blocked"; $0.blockedUntil = now + hour }, nil)
    same(first { $0.availability = "unknown" }, nil)
    same(first { $0.issue = "timeout" }, nil)
    same(first { $0.checkedAt = now - dayMs }, nil)
    same(first { $0.limits.append(session(4, hour)) }, nil)
    same(first({ _ in }, plans: { _ in PlanEvent(date: today.plus(days: -1), days: -1, monthly: false) }), nil)
    // A saved reading still advises, and says that it is not current.
    var aged = reading("codex", full)
    aged.checkedAt = now - hour
    result = look([aged])
    same(result.first, "codex")
    same(result.verdict.detail, "Refills tomorrow, was mostly unused.")
    same(result.ready, nil)

    // Trouble comes in the order it can still be acted on.
    let back = now + 48 * minuteMs
    var out = reading("codex", session(0, 48 * minuteMs), week(50, 4 * dayMs))
    out.availability = "blocked"
    out.blockedUntil = back
    let low = reading("grok", week(6, 3 * dayMs))
    var fine = reading("antigravity", week(50, 4 * dayMs))
    result = look([low, fine, out])
    same(result.verdict, Verdict(title: "Codex is back at 08:48", detail: "Grok is down to 6%. The rest has room.",
                                 key: "08:48", tone: .bad, id: "codex"))
    same(result.ready, 2)
    same(result.first, nil)
    result = look([low])
    same(result.verdict.title, "Grok is down to 6%")
    same(result.verdict.key, "6%")
    fine.issue = "signed_out"
    fine.limits = []
    result = look([low, fine])
    same(result.verdict.title, "Antigravity needs a look")
    same(result.verdict.tone, .warn)
    var later = out
    later.blockedUntil = now + 3 * dayMs
    later.limits = [week(0, 3 * dayMs)]
    same(look([later]).verdict.title, "Codex is out until Monday")

    // A sync that failed for everyone blames no account and passes nothing old off as current.
    var offline = reading("codex", week(50, 4 * dayMs))
    offline.issue = "offline"
    result = look([offline], outage: "offline")
    same(result.verdict, Verdict(title: "Saved readings", detail: "Refresh for a current look."))
    same(result.ready, nil)
    same(look([offline]).verdict.title, "Codex needs a look")

    // Devices speak when they are tight.
    let tight = Capacity(total: 1_000, available: 80)
    var laptop = DeviceReport(id: "pc", name: "Laptop", os: "windows", at: now, ram: tight, disk: roomy, cpu: 93.4)
    result = look([reading("codex", week(50, 4 * dayMs))], devices: [phone, laptop])
    same(result.verdict, Verdict(title: "Laptop is low on memory", detail: "The rest has room.", key: "low on memory",
                                 tone: .warn, id: "pc", device: true))
    same(rows([], devices: [phone, laptop]).devices.map(\.cpu), [nil, 93])
    same(rows([], devices: [phone, laptop]).lowDevice, OverviewAlert(id: "pc", value: "8%", label: "Laptop RAM free"))
    laptop.ram = roomy
    laptop.disk = tight
    same(look([], devices: [phone, laptop]).verdict.title, "Laptop is low on disk")
    // CPU says nothing once the reading is old, and an old reading raises no alarm.
    laptop.at = now - liveFor - 1
    var old = rows([], devices: [phone, laptop]).devices[1]
    same(old.cpu, nil)
    same(old.state, "Saved")
    yes(!old.lowDisk)
    laptop.at = now
    laptop.online = false
    old = rows([], devices: [phone, laptop]).devices[1]
    same(old.state, "Offline")
    same(rows([], devices: [DeviceReport(id: nil, name: "This iPhone", os: "ios", at: nil, waiting: "Checking…")]).devices[0].state,
         "Checking…")

    // Nothing known asks for a refresh, and quiet says so.
    let blank = DeviceReport(id: nil, name: "This iPhone", os: "ios", at: nil)
    same(look([], devices: [blank]).verdict.title, "Refresh to see your room")
    same(look([], devices: [blank], busy: true).verdict.title, "Checking…")
    result = look([])
    same(result.verdict, Verdict(title: "Plenty of room", detail: "Nothing needs you."))
    same(result.ready, nil)
    same(look([reading("codex", session(70, 2 * hour), week(50, 4 * dayMs))]).verdict.detail,
         "Next: Codex 5-hour refills, 10:00.")
}

private func schedule() {
    let back = now + 48 * minuteMs
    var codex = reading("codex", session(0, 48 * minuteMs), week(74, 3 * dayMs))
    codex.availability = "blocked"
    codex.blockedUntil = back
    codex.credits = 2
    codex.expiries = [now + 3 * hour, now + 3 * hour, now + 2 * dayMs]
    var claude = reading("claude", session(68, 2 * hour), week(43, 23 * hour, "Weekly · All models"),
                         model("Weekly · Fable", 9, 23 * hour))
    var result = look([claude, codex])
    same(result.today.map(\.text), ["Codex is back", "Claude 5-hour refills", "2 Codex reset credits expire",
                                    "Claude Weekly · All models, Weekly · Fable refill"])
    same(result.today.map(\.at), [back, now + 2 * hour, now + 3 * hour, now + 23 * hour])
    same(result.today.map(\.warn), [false, false, true, false])
    same(result.today.map(\.account), ["codex", "claude", "codex", "claude"])
    same(codex.resets(now + 4 * hour), 0)
    // A reset time stays true after the reading ages. A day later it is gone.
    claude.checkedAt = now - 2 * hour
    same(look([claude]).today.count, 2)
    claude.checkedAt = now - dayMs
    yes(look([claude]).today.isEmpty)
    yes(look([reading("grok", week(50, 2 * dayMs))]).today.isEmpty)

    // The week marks long windows and plan dates on their day.
    let busy = reading("codex", session(50, hour), week(50, 3 * dayMs))
    let two = reading("claude", week(60, 5 * dayMs, "Weekly · All models"),
                      model("Weekly · Fable", 9, 2 * dayMs, start: now - 5 * dayMs))
    var undated = reading("grok", week(70, 2 * dayMs))
    undated.limits[0].startAt = nil
    undated.limits[0].accountWeek = false
    let plans: (String) -> PlanEvent? = { id in
        switch id {
        case "codex": return PlanEvent(date: today.plus(days: 4), days: 4, monthly: false)
        case "claude": return PlanEvent(date: today.plus(days: 7), days: 7, monthly: true)
        case "grok": return PlanEvent(date: today.plus(days: 9), days: 9, monthly: true)
        default: return nil
        }
    }
    result = look([two, busy, undated], plans: plans)
    same(result.week.map(\.date), (0...7).map { today.plus(days: $0) })
    same(result.week[3].marks, [DayMark(id: "codex", text: "Codex refills")])
    same(result.week[5].marks, [DayMark(id: "claude", text: "Claude refills")])
    // The model's own week and the session are not the account's refill.
    same(result.week[2].marks, [DayMark(id: "grok", text: "Grok refills")])
    yes(result.week[0].marks.isEmpty)
    same(result.week[4].marks, [DayMark(id: "codex", text: "Codex ends", ends: true)])
    same(result.week[7].marks, [DayMark(id: "claude", text: "Claude renews")])
    same(look([reading("codex", week(50, 3 * dayMs))], plans: plans).verdict.title, "Codex ends Tuesday")

    // A blocked row carries its wait: both columns name the moment it returns.
    var out = reading("codex", session(0, 48 * minuteMs), week(50, 4 * dayMs))
    out.availability = "blocked"
    out.blockedUntil = back
    let row = rows([out]).ai[0]
    yes(row.out && row.soon)
    same(row.elapsed, 84)
    same(row.value, "0%")
    same(row.back, "48m")
    same(row.reset, row.back)
    let fine = rows([reading("codex", session(70, 3 * hour))]).ai[0]
    yes(!fine.out && !fine.soon && fine.back == nil && fine.elapsed == nil)
    same(fine.title, "Codex")
    same(fine.reset, "3h 0m")
    let weekly = rows([reading("claude", session(5, hour), week(43, 2 * dayMs, "Weekly · All models"))]).ai[0]
    same(weekly.name, "Claude · Weekly")
    same(weekly.value, "43%")
    same(weekly.reset, "2d 0h")
    same(remaining(now + 1, now), "1m")
    same(remaining(now, now), "Due")

    // A plan that ended hides the account's numbers everywhere.
    let ended = rows([reading("codex", week(50, 3 * dayMs))]) { _ in PlanEvent(date: today.plus(days: -2), days: -2, monthly: false) }
    same(ended.ai[0].reset, "Ended")
    yes(ended.ai[0].stale)
}

private func sample() {
    let readings = Samples.readings(now)
    let plans: (String) -> PlanEvent? = { Samples.plan($0, today: today) }
    let data = overview(now: now, readings: readings, balance: Samples.balance(now),
                        devices: Samples.devices(now, phone: "This iPhone"), weekly: true, synced: 0, wall: wall, plans: plans)
    same(data.ai.map(\.name), ["Claude · Weekly", "Codex", "Grok", "Antigravity", "Higgsfield"])
    same(data.ai.map(\.value), ["43%", "0%", "9%", "61%", "325.5 cr"])
    same(data.ai.map(\.reset), ["2d 17h", "48m", "1d 5h", "1d 21h", "Renews Jan 21"])
    same(data.ai.map(\.out), [false, true, false, false, false])
    // An account that is out is also at its lowest. The row shows "Out", not the figure.
    same(data.ai.map(\.low), [false, true, true, false, false])
    same(data.devices.map(\.state), [nil, nil, nil, "Offline"])
    same(data.devices.map(\.cpu), [nil, 71, 12, nil])
    same(data.devices.map(\.lowRam), [false, true, false, false])
    let result = glance(now: now, readings: readings, data: data, weekly: true, outage: nil, wall: wall, plans: plans)
    // The shared pool has 61% left with a quarter of its week to go, so it is the one to use.
    same(result.verdict, Verdict(title: "Use Antigravity first",
                                 detail: "Refills Sunday, partly unused. Codex is back at 08:48.",
                                 key: "Antigravity", tone: .good, id: "antigravity"))
    same(result.first, "antigravity")
    same(result.ready, 3)
    same(result.total, 4)
    same(result.today.map(\.text), ["Codex is back", "Claude 5-hour refills", "1 Codex reset credit expires",
                                    "Antigravity Gemini · 5h refills"])
    same(result.week.map { $0.marks.map(\.text) },
         [[], ["Grok refills"], ["Antigravity refills"], ["Claude refills", "Codex refills", "Claude renews"], [], [],
          ["Higgsfield renews"], []])
}

// The real readers, through C: one provider report in, one stored row out.
private func readers() {
    let moment: Int64 = 1_700_000_000_000
    func body(_ used: Int, at: Int64) -> Data {
        Data("""
        {"version":1,"serverVersion":"0.3.9","providers":{"grok":{"checkedAt":\(at),"offsetSecs":0,"label":"Build","report":
          {"id":2,"result":{"subscriptionTier":"Example","onDemandEnabled":true,"config":{
            "currentPeriod":{"type":"WEEKLY","end":"2023-11-14T23:13:20Z"},"creditUsagePercent":\(used),
            "prepaidBalance":{"val":"1234"},"onDemandCap":{"val":5000},
            "additionalUsageLimit":{"spent":{"val":"320"},"state":"STATE_ACTIVE"},
            "topUpMethod":"TOP_UP_METHOD_SAVED_PAYMENT_METHOD","paymentMethod":"omit-this-detail"}}}},
          "codex":{"checkedAt":\(at),"offsetSecs":0,"report":{"id":8,"result":{"accountId":"omit-this-account",
            "rateLimits":{"planType":"plus","primary":{"usedPercent":\(Double(used) / 2 + 0.1),"windowDurationMins":300,
              "resetsAt":1700003600},"credits":{"balance":"501.557","hasCredits":true}}}}},
          "claude":{"checkedAt":\(at),"offsetSecs":0,"report":{"result":"not a usage report"}}}}
        """.utf8)
    }
    var saved = ["host": host]
    var at = moment - 30 * minuteMs
    Store.finish(&saved, target: host, packet: Store.decode(body(40, at: at), now: at, read: Core.read), issue: nil, at: at)
    at = moment - 10 * minuteMs
    Store.finish(&saved, target: host, packet: Store.decode(body(55, at: at), now: at, read: Core.read), issue: nil, at: at)
    var list = Store.load(saved)
    same(list.map(\.name), ["Claude", "Codex", "Grok Build · Build"])
    same(list[0].issue, "unreadable")
    yes(list[0].limits.isEmpty)
    let codex = list[1]
    same(codex.plan, "Plus")
    same(codex.balance, "501.55 credits")
    same(codex.limits.map(\.label), ["5-hour session"])
    same(codex.limits[0].id, "session")
    same(codex.limits[0].left, 72)
    same(codex.limits[0].startAt, moment + hour - 5 * hour)
    yes(codex.limits[0].account && !codex.limits[0].accountWeek && codex.limits[0].tick != nil)
    // Two checks in one window are two points of its history.
    same(codex.limits[0].history, [Point(at: moment - 30 * minuteMs, left: 79), Point(at: at, left: 72)])
    yes(!saved.values.contains { $0.contains("omit-this-account") })
    // The forecast is the readers' too. Whatever it says, it must come back whole.
    if let outlook = codex.limits[0].projection(checked: codex.checkedAt, zone: wall.zone, forecast: Core.forecast) {
        yes(!outlook.text.isEmpty && outlook.low <= outlook.high, outlook.text)
        print("  forecast:", outlook.text)
    }
    var grok = list[2]
    same(grok.plan, "Example")
    same(grok.balance, "$12.34 prepaid")
    same(grok.availability, "ready")
    same(grok.limits.map(\.label), ["Weekly"])
    same(grok.limits[0].left, 45)
    same(grok.limits[0].resetAt, moment + hour)
    // Grok names the end of its week but not its length, so there is no window to chart.
    same(grok.limits[0].startAt, nil)
    yes(grok.limits[0].account && grok.limits[0].accountWeek && !grok.limits[0].reached && grok.limits[0].history.isEmpty)
    same(grok.spend, [Spend(label: "Additional usage", value: "$3.20 spent",
                            lines: ["Status · Active", "Cap · $50.00", "Top-ups use a saved payment method"], notable: true)])
    yes(!saved.values.contains { $0.contains("omit-this-detail") })
    same(JSON.object(Core.forecast("not json", start: 0, end: 10, now: 5, offsetSecs: 0))?.count, 0)

    Store.finish(&saved, target: host, packet: Store.decode(body(100, at: moment), now: moment, read: Core.read), issue: nil, at: moment)
    list = Store.load(saved)
    grok = list[2]
    same(grok.availability, "blocked")
    same(grok.blockedUntil, moment + hour)
    same(grok.backAt(moment), moment + hour)
    yes(grok.limits[0].reached && grok.limits[0].left == 0)
    same(grok.limits[0].percentText, "0%")
    same(JSON.object(Core.read("nothing", "{}", moment, 0))?["error"] as? String, "unreadable")
}

private func client() async {
    final class Server: @unchecked Sendable {
        var replies: [Data?]
        var calls: [Bool] = []
        init(_ replies: [String?]) { self.replies = replies.map { $0.map { Data($0.utf8) } } }
        func answer(_ refresh: Bool) -> Data? {
            calls.append(refresh)
            return replies.removeFirst()
        }
    }
    func run(_ server: Server, allowed: @escaping () -> Bool = { true }, clock: @escaping () -> Int64 = { 0 }) async -> Result<String, UsageError> {
        let client = UsageClient(exchange: { _, refresh in server.answer(refresh) }, pause: {}, clock: clock)
        do {
            return .success(String(decoding: try await client.fetch(host, allowed: allowed), as: UTF8.self))
        } catch is CancellationError {
            return .failure(.offline)
        } catch {
            return .failure(UsageError(error))
        }
    }
    // One check is started, then only read until it is done.
    var server = Server([#"{"refreshInProgress":true}"#, #"{"refreshInProgress":true}"#, #"{"version":1}"#])
    var result = await run(server)
    same(try? result.get(), #"{"version":1}"#)
    same(server.calls, [true, false, false])
    // An older server still supplies its saved readings.
    server = Server([nil, #"{"version":1}"#])
    result = await run(server)
    same(try? result.get(), #"{"version":1}"#)
    same(server.calls, [true, false])
    // A long check is bounded, by count and by the clock.
    server = Server(Array(repeating: #"{"refreshInProgress":true}"#, count: 40))
    result = await run(server)
    yes({ if case .failure(.stillChecking) = result { return true } else { return false } }())
    same(server.calls.count, 31)
    var time: Int64 = 0
    server = Server(Array(repeating: #"{"refreshInProgress":true}"#, count: 40))
    result = await run(server, clock: { time += 25_000; return time })
    yes({ if case .failure(.stillChecking) = result { return true } else { return false } }())
    same(server.calls.count, 3)
    // Changing the server during a check stops the polling.
    var asked = 0
    server = Server(Array(repeating: #"{"refreshInProgress":true}"#, count: 40))
    _ = await run(server, allowed: { asked += 1; return asked < 3 })
    same(server.calls.count, 2)
    same(UsageError(URLError(.serverCertificateUntrusted)).code, "certificate")
    same(UsageError(URLError(.timedOut)).code, "offline")
    same(UsageError(UsageError.rejected).code, "denied")
    same(UsageError(CocoaError(.fileNoSuchFile)).code, "invalid")
}

@main
enum ReadingsTests {
    static func main() async {
        accounts()
        calendar()
        decoding()
        storing()
        credits()
        dates()
        advice()
        schedule()
        sample()
        readers()
        await client()
        if failures > 0 {
            print("\(failures) failed")
            exit(1)
        }
        print("Readings, dates, advice and readers behave")
    }
}
