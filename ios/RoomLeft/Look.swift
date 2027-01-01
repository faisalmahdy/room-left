import Foundation

/// Everything the screens show for one moment, worked out once so that the
/// sentence, the rows and the cards can never disagree.
struct Look {
    let now: Int64
    let wall: Wall
    let readings: [Reading]
    let balance: Higgsfield?
    let weekly: Bool
    /// A sync that failed for every account, as opposed to one account's trouble.
    let outage: String?
    /// Every account and device as one row each.
    let rows: Overview
    /// What the home screen says above and below those rows.
    let home: Glance
    let plans: (String) -> PlanEvent?

    @MainActor
    init(now actual: Int64, quotas: Quotas, dashboard: Dashboard, wall: Wall = Wall()) {
        // Sample readings stay as they were when the sample was opened.
        let now = quotas.demo ? quotas.demoAt : actual
        let today = wall.day(now)
        let plans: (String) -> PlanEvent? = { quotas.plan($0, today: today) }
        let devices = quotas.demo ? Samples.devices(now, phone: ThisDevice.name) : dashboard.reports(now: now)
        self.now = now
        self.wall = wall
        self.plans = plans
        readings = quotas.shown
        balance = quotas.balance
        weekly = quotas.claudeWeekly
        outage = quotas.error
        rows = overview(now: now, readings: readings, balance: balance, devices: devices, weekly: weekly,
                        synced: quotas.synced, wall: wall, plans: plans)
        home = glance(now: now, readings: readings, data: rows, busy: quotas.busy, weekly: weekly,
                      outage: outage, wall: wall, plans: plans)
    }
}

extension Dashboard {
    /// This device first, then the others the server knows about.
    func reports(now: Int64) -> [DeviceReport] {
        var own = DeviceReport(id: nil, name: ThisDevice.name, os: ThisDevice.os, at: nil, waiting: "Checking…")
        if let local {
            if local.memory != nil || local.storage != nil {
                own.at = now
                own.ram = local.memory
                own.disk = local.storage
            } else {
                own.waiting = "No reading"
            }
        }
        guard let fleet else { return [own] }
        // The server stamps its own clock. How old a reading is by that clock is
        // how old it was when the list arrived here.
        let received = Int64(receivedAt.timeIntervalSince1970 * 1000)
        return [own] + fleet.peers.map { device in
            var report = DeviceReport(id: device.id, name: device.name, os: device.os, at: nil, online: device.online)
            if let sample = device.sample, sample.at <= fleet.generatedAt {
                let at = received - (fleet.generatedAt - sample.at)
                if now - at < dayMs {
                    report.at = at
                    report.ram = sample.memory
                    // The fullest disk is the one worth a glance.
                    report.disk = sample.disks.map(\.capacity).min { $0.fraction < $1.fraction }
                    report.cpu = sample.cpu
                }
            }
            return report
        }
    }
}
