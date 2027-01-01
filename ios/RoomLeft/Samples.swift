import Foundation

/// Made-up accounts, machines and dates, so the app can be explored before a
/// server is connected. Nothing here is measured or sent anywhere.
enum Samples {
    static func readings(_ at: Int64) -> [Reading] {
        func time(_ minutes: Int64) -> Int64 { at + minutes * minuteMs }
        func q(_ label: String, _ left: Int, _ minutes: Int64) -> Quota {
            let duration: Int64 = minutes > 300 ? 10_080 : 300
            let start = time(minutes - duration)
            let used = [0, 6, 18, 20, 39, 57, 74, 83, 91, 94, 100]
            let history = used.enumerated().map { index, share in
                Point(at: start + (at - start) * Int64(index) / 10, left: 100 - share * (100 - left) / 100)
            }
            return Quota(label: label, left: left, resetAt: time(minutes), id: label, startAt: start,
                         tick: Double(minutes) * 100 / Double(duration), reached: left == 0, history: history,
                         account: !label.contains("Fable") && !label.contains("Gemini") && !label.contains("GPT"))
        }
        var week = q("Weekly · All models", 43, 3900)
        week.accountWeek = true
        week.pace = "7h 26m to spare"
        week.budget = "About 15% a day until reset"
        var pool = q("Claude + GPT · 7d", 61, 2700)
        pool.pool = true
        return [
            Reading(id: "claude", name: "Claude", checkedAt: at,
                    limits: [q("5-hour", 68, 112), week, q("Weekly · Fable", 9, 3780)],
                    plan: "Max", availability: "ready"),
            Reading(id: "codex", name: "Codex", checkedAt: at, limits: [q("5-hour", 0, 48), q("Weekly", 74, 5040)],
                    balance: "218 credits", credits: 2, expiry: time(195), plan: "Plus", availability: "blocked",
                    expiries: [time(195), time(4300)], blockedUntil: time(48)),
            Reading(id: "grok", name: "Grok Build", checkedAt: at, limits: [q("Weekly", 9, 1760)],
                    balance: "$12.50 prepaid", plan: "SuperGrok", availability: "ready",
                    spend: [Spend(label: "Additional usage", value: "$2.50 spent",
                                  lines: ["$7.50 remaining on a $10 cap"], notable: true)]),
            Reading(id: "antigravity", name: "Antigravity", checkedAt: at,
                    limits: [q("Gemini · 5h", 87, 230), pool], availability: "ready"),
        ]
    }

    static func balance(_ at: Int64) -> Higgsfield {
        Higgsfield(credits: 325.5, plan: "Pro", checkedAt: at, issue: nil)
    }

    static func devices(_ at: Int64, phone: String) -> [DeviceReport] {
        func space(_ total: Int64, _ free: Double) -> Capacity {
            Capacity(total: total << 30, available: Int64(free * Double(1 << 30)))
        }
        return [
            DeviceReport(id: nil, name: phone, os: "ios", at: at, ram: space(8, 2.9), disk: space(256, 84)),
            DeviceReport(id: "sample-laptop", name: "Work laptop", os: "windows", at: at,
                         ram: space(32, 2.5), disk: space(512, 127), cpu: 71),
            DeviceReport(id: "sample-server", name: "Home server", os: "linux", at: at,
                         ram: space(16, 7), disk: space(256, 96), cpu: 12),
            DeviceReport(id: "sample-studio", name: "Studio", os: "macos", at: nil, online: false),
        ]
    }

    static func plan(_ id: String, today: LocalDay) -> PlanEvent? {
        guard let days = ["claude": 3, higgsfieldId: 6][id] else { return nil }
        return PlanEvent(date: today.plus(days: days), days: days, monthly: true)
    }
}
