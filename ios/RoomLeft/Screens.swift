import SwiftUI

/// A plan whose date is being set.
struct Slot: Identifiable, Equatable {
    let id: String
    let name: String
}

/// The frame every page but the home screen shares.
private struct Page<Content: View>: View {
    @Environment(\.palette) private var colors
    @ViewBuilder let content: () -> Content

    var body: some View {
        ScrollView {
            content().padding(.horizontal, 16).padding(.top, 6).padding(.bottom, 22).readable()
        }
        .background(colors.night.ignoresSafeArea())
    }
}

private struct SampleBanner: View {
    let exit: () -> Void

    var body: some View {
        Button("Sample readings   ·   Exit preview", action: exit).buttonStyle(RoomButton())
    }
}

// MARK: Before a server is connected

struct WelcomeScreen: View {
    @Environment(\.palette) private var colors
    var connect: () -> Void = {}
    var explore: () -> Void = {}
    var devices: () -> Void = {}

    var body: some View {
        Page { content }
    }

    var content: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Logo("tide", 30)
                Text("Room Left").type(19, .bold).foregroundColor(colors.ink)
            }
            .frame(minHeight: 52)
            VStack(alignment: .leading, spacing: 9) {
                Text(ThisDevice.isPad ? "On your iPad" : "On your iPhone").type(27, .bold).foregroundColor(colors.ink)
                Text("Private sync via Tailscale").type(14, .semibold).foregroundColor(colors.mint)
            }
            .padding(18)
            .frame(maxWidth: .infinity, minHeight: 132, alignment: .bottomLeading)
            .background(RoundedRectangle(cornerRadius: 20, style: .continuous).fill(colors.soft))
            Button(action: devices) {
                Text("\(ThisDevice.name)’s storage and RAM  ›").type(14, .semibold).foregroundColor(colors.mint)
                    .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .padding(.top, 4)
            Text("Your quotas, anywhere").type(23, .bold).foregroundColor(colors.ink).padding(.top, 12)
            Text("Connect your always-on server through Tailscale. It keeps checking while your laptop is off, and Room Left shows what it found.")
                .type(15).foregroundColor(colors.dim).lineSpacing(4).padding(.top, 10)
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 12) {
                    ForEach(providerOrder + [higgsfieldId], id: \.self) { Logo($0, 34) }
                }
                Text("Claude, Codex, Grok Build, Antigravity and Higgsfield").type(17, .semibold)
                    .foregroundColor(colors.ink).padding(.top, 16)
                Text("Sign in to the tools on your server. Account credentials stay there.").type(14)
                    .foregroundColor(colors.dim).padding(.top, 8)
            }
            .padding(18)
            .frame(maxWidth: .infinity, alignment: .leading)
            .card(colors, corner: 20)
            .padding(.top, 20)
            Button("Connect server", action: connect).buttonStyle(RoomButton(primary: true)).padding(.top, 20)
            Button("Explore sample readings", action: explore).buttonStyle(RoomButton()).padding(.top, 10)
        }
    }
}

/// A page that has nothing to show until there is a server.
private struct NeedsServer: View {
    @Environment(\.palette) private var colors
    let title: String
    let text: String
    let connect: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageTitle(text: title)
            Text(text).type(15).foregroundColor(colors.dim).lineSpacing(3).padding(.top, 6)
            Button("Connect server", action: connect).buttonStyle(RoomButton(primary: true)).padding(.top, 18)
        }
    }
}

// MARK: Limits

/// Every account with every limit it has, one card each.
struct LimitsScreen: View {
    @Environment(\.palette) private var colors
    let look: Look
    @ObservedObject var quotas: Quotas
    var editDate: (String, String) -> Void = { _, _ in }
    var connect: () -> Void = {}

    var body: some View {
        ScrollViewReader { proxy in
            Page {
                content { id in
                    withAnimation { proxy.scrollTo(id, anchor: .top) }
                }
            }
            .refreshable { [quotas] in await quotas.refresh() }
        }
    }

    func content(go: @escaping (String) -> Void = { _ in }) -> some View {
        let list = look.readings
        let quiet = !quotas.demo && list.isEmpty && quotas.error == nil && quotas.synced > 0
        return VStack(alignment: .leading, spacing: 0) {
            if quotas.demo {
                PageTitle(text: "Limits")
                SampleBanner(exit: quotas.endDemo)
            } else if !quotas.connected {
                NeedsServer(title: "Limits", text: "Every limit of every account appears here once a server is connected.",
                            connect: connect)
            } else {
                PageTitle(text: quiet ? "Connected" : "Limits")
                status
                if let error = quotas.error {
                    Warning(message: explanation(error)).padding(.top, 12)
                } else if list.isEmpty, look.balance == nil {
                    Text(quotas.synced == 0 ? "Waiting for the first reading…"
                         : "No AI accounts configured. Open Devices to check RAM and storage.")
                        .type(15).foregroundColor(colors.dim).padding(.top, 18)
                }
            }
            ForEach(list, id: \.id) { reading in
                AccountCard(reading: reading, look: look, editDate: quotas.demo ? nil : editDate, go: go)
                    .padding(.top, 9).id(reading.id)
            }
            if let balance = look.balance {
                CreditCard(balance: balance, look: look, editDate: quotas.demo ? nil : editDate).padding(.top, 9)
            }
        }
    }

    private var status: some View {
        let name = quotas.host.components(separatedBy: ".").first ?? quotas.host
        let caption = quotas.busy ? "Checking \(name)…"
            : quotas.error != nil ? "Saved readings  ·  \(name)"
            : quotas.synced == 0 ? "Waiting for \(name)"
            : "\(name)  ·  Synced \(look.wall.short(quotas.synced, now: look.now))"
        return HStack(spacing: 8) {
            Text(caption).type(13).foregroundColor(colors.dim).frame(maxWidth: .infinity, alignment: .leading)
            Button(quotas.busy ? "Syncing…" : "Sync now", action: quotas.sync)
                .buttonStyle(RoomButton(wide: false)).disabled(quotas.busy)
        }
    }
}

// MARK: Dates

/// Every plan with its next date, soonest first. Tapping one sets it on this phone.
struct DatesScreen: View {
    @Environment(\.palette) private var colors
    let look: Look
    @ObservedObject var quotas: Quotas
    var editDate: (String, String) -> Void = { _, _ in }
    var connect: () -> Void = {}

    private struct Row: Identifiable {
        let id: String
        let name: String
        let event: PlanEvent?
    }

    var body: some View {
        Page { content }
    }

    var content: some View {
        var rows = look.readings.map { Row(id: $0.id, name: $0.name, event: look.plans($0.id)) }
        if look.balance != nil { rows.append(Row(id: higgsfieldId, name: "Higgsfield", event: look.plans(higgsfieldId))) }
        let dated = rows.filter { $0.event != nil }.sorted { $0.event!.date < $1.event!.date }
        return VStack(alignment: .leading, spacing: 0) {
            if quotas.demo {
                PageTitle(text: "Dates")
                SampleBanner(exit: quotas.endDemo)
                Text("Renewal and end dates are saved with your server connection. Connect a server to set them.")
                    .type(14).foregroundColor(colors.dim).lineSpacing(3).padding(.top, 14)
            } else if !quotas.connected {
                NeedsServer(title: "Dates", text: "Renewal and end dates of your plans appear here once a server is connected.",
                            connect: connect)
            } else {
                PageTitle(text: "Dates")
                Text(rows.isEmpty ? "Plans appear here after the first sync."
                     : "Renewals and end dates. Tap a plan to set its date on this \(ThisDevice.isPad ? "iPad" : "iPhone").")
                    .type(14).foregroundColor(colors.dim).lineSpacing(3)
            }
            group("Upcoming", dated.filter { $0.event!.days >= 0 })
            group("Ended", dated.filter { $0.event!.days < 0 }.reversed())
            group("No date set", rows.filter { $0.event == nil })
        }
    }

    @ViewBuilder
    private func group(_ title: String, _ rows: [Row]) -> some View {
        if !rows.isEmpty {
            Text(title).type(13, .semibold).foregroundColor(colors.mint).padding(.top, 18)
                .accessibilityAddTraits(.isHeader)
            ForEach(rows) { row in
                Button { editDate(row.id, row.name) } label: {
                    HStack(spacing: 0) {
                        Logo(row.id, 26)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(row.name).type(15, .semibold).foregroundColor(colors.ink)
                            if let event = row.event {
                                Text(event.label).type(13).foregroundColor(event.days <= 3 ? colors.low : colors.dim)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.leading, 10)
                        if row.event == nil {
                            Text("Set date").type(13, .semibold).foregroundColor(colors.mint).padding(.leading, 6)
                        }
                        Image(systemName: "chevron.right").font(.system(size: 13, weight: .semibold))
                            .foregroundColor(colors.dim).padding(.leading, 8).accessibilityHidden(true)
                    }
                    .padding(.horizontal, 11).padding(.vertical, 10)
                    .frame(minHeight: 58)
                    .card(colors, corner: 14)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(quotas.demo)
                .padding(.top, 7)
            }
        }
    }
}

/// Set when one plan renews or ends. The date stays on this phone.
struct DateEditor: View {
    @Environment(\.palette) private var colors
    @Environment(\.dismiss) private var dismiss
    @ObservedObject var quotas: Quotas
    let slot: Slot
    let today: LocalDay
    @State private var kind = "monthly"
    @State private var date = Date()
    @State private var gone = false

    private static let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .current
        return calendar
    }()

    private static func moment(_ day: LocalDay) -> Date {
        calendar.date(from: DateComponents(year: day.year, month: day.month, day: day.day, hour: 12)) ?? Date()
    }

    private var picked: LocalDay? {
        let parts = DateEditor.calendar.dateComponents([.year, .month, .day], from: date)
        return LocalDay(year: parts.year ?? 0, month: parts.month ?? 0, day: parts.day ?? 0)
    }

    var body: some View {
        let local = quotas.localPlan(slot.id)
        let remote = quotas.serverPlan(slot.id)
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    HStack(spacing: 10) {
                        Logo(slot.id, 30)
                        Text(slot.name).type(18, .semibold).foregroundColor(colors.ink)
                    }
                    if let current = local ?? remote {
                        Text("\(local != nil ? "On this device" : "From server")  ·  \(current.next(today).title)")
                            .type(14, .semibold).foregroundColor(colors.mint).padding(.top, 12)
                    }
                    Text("Choose your billing date. Changes stay on this device.").type(14).foregroundColor(colors.dim)
                        .padding(.top, 10)
                    Picker("Kind of date", selection: $kind) {
                        Text("Renews monthly").tag("monthly")
                        Text("Ends on a date").tag("ends")
                    }
                    .pickerStyle(.segmented).padding(.top, 18)
                    DatePicker(kind == "monthly" ? "Monthly renewal" : "Subscription end", selection: $date,
                               in: DateEditor.moment(LocalDay(year: 2000, month: 1, day: 1)!)...DateEditor.moment(LocalDay(year: 2199, month: 12, day: 31)!),
                               displayedComponents: .date)
                        .datePickerStyle(.graphical).padding(.top, 8)
                    if gone {
                        Text("This account is no longer connected.").type(14).foregroundColor(colors.low).padding(.top, 8)
                    }
                    Button("Save") { save(picked.flatMap { PlanDate(kind: kind, date: $0) }) }
                        .buttonStyle(RoomButton(primary: true)).disabled(picked == nil).padding(.top, 12)
                    if local != nil {
                        Button(remote == nil ? "Clear date" : "Use server date") { save(nil) }
                            .buttonStyle(RoomButton()).padding(.top, 8)
                    }
                }
                .padding(20)
            }
            .background(colors.night.ignoresSafeArea())
            .navigationTitle("Subscription date")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
        }
        .onAppear {
            guard let current = local ?? remote else { return }
            kind = current.kind
            date = DateEditor.moment(current.date)
        }
    }

    private func save(_ plan: PlanDate?) {
        if quotas.savePlan(slot.id, plan) { dismiss() } else { gone = true }
    }
}

// MARK: Settings

struct SettingsScreen: View {
    @Environment(\.palette) private var colors
    let look: Look
    @ObservedObject var quotas: Quotas
    var connect: () -> Void = {}

    var body: some View {
        Page { content }
    }

    var content: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageTitle(text: "Settings")
            if quotas.demo {
                SampleBanner(exit: quotas.endDemo)
            } else {
                section("Server")
                if quotas.connected {
                    entry(quotas.host.components(separatedBy: ".").first ?? quotas.host,
                          quotas.error != nil ? "Showing saved readings"
                              : quotas.synced == 0 ? "Waiting for the first reading"
                              : "Synced \(look.wall.short(quotas.synced, now: look.now))", action: connect)
                    section("Refresh")
                    if let automatic = quotas.serverAutomatic {
                        Text(automatic
                             ? "This server checks subscriptions every 5 minutes. Sync now fetches its latest readings."
                             : "This server checks subscriptions on request. Tap Sync now or turn on auto-refresh.")
                            .type(13).foregroundColor(colors.dim).lineSpacing(2).padding(.top, 6)
                    }
                    toggle("Auto-refresh subscriptions",
                           "Check when Room Left opens and every 5 minutes while it is open. Leave off to use Sync now.",
                           isOn: Binding(get: { quotas.automatic }, set: { quotas.automatic = $0 }))
                } else {
                    entry("Connect server", "See your subscriptions and your other devices", action: connect)
                    section("Refresh")
                }
                toggle("Claude weekly limit",
                       "Show each Claude account’s weekly limit for all models on the home screen. Turn off to show each account’s lowest limit.",
                       isOn: $quotas.claudeWeekly)
            }
            Text("Room Left  \(version)" + (quotas.demo ? "" : quotas.serverVersion.map { "  ·  Server  \($0)" } ?? ""))
                .type(12).foregroundColor(colors.dim).frame(maxWidth: .infinity).padding(.top, 26)
        }
    }

    private var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
    }

    private func section(_ name: String) -> some View {
        Text(name).type(13, .semibold).foregroundColor(colors.mint).padding(.top, 20)
            .accessibilityAddTraits(.isHeader)
    }

    private func entry(_ name: String, _ caption: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(name).type(15, .semibold).foregroundColor(colors.ink)
                    Text(caption).type(13).foregroundColor(colors.dim).lineSpacing(2).multilineTextAlignment(.leading)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: "chevron.right").font(.system(size: 13, weight: .semibold))
                    .foregroundColor(colors.dim).accessibilityHidden(true)
            }
            .padding(.horizontal, 15).padding(.vertical, 10)
            .frame(minHeight: 60)
            .card(colors, corner: 16)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .padding(.top, 8)
    }

    private func toggle(_ label: String, _ hint: String, isOn: Binding<Bool>) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Toggle(isOn: isOn) {
                Text(label).type(15).foregroundColor(colors.ink)
            }
            .tint(colors.healthy)
            .frame(minHeight: 48)
            Text(hint).type(13).foregroundColor(colors.dim).lineSpacing(2)
        }
        .padding(.top, 6)
    }
}

/// Connect, change or leave the server. Its readings go with it.
struct ServerSheet: View {
    @Environment(\.palette) private var colors
    @Environment(\.dismiss) private var dismiss
    @ObservedObject var dashboard: Dashboard
    @ObservedObject var quotas: Quotas
    @State private var address = ""
    @State private var leaving = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("machine.tailnet.ts.net:8443", text: $address).addressField()
                } header: {
                    Text("Room Left server")
                } footer: {
                    Text("Enter the full MagicDNS name printed by the Room Left server. Port 8443 is optional. Keep Tailscale connected. Changing servers clears the saved readings and turns off sharing.")
                }
                if !address.isEmpty && Hub(address) == nil {
                    Text("Use machine.tailnet.ts.net without https:// or a path.").foregroundColor(colors.coral)
                }
                Section {
                    Text("Sign in to each Claude, Codex, Grok Build or Antigravity account on your Room Left server, then sync to see them here. For Higgsfield credits, sign in to the official CLI and enable Higgsfield on your server.")
                        .font(.footnote).foregroundColor(.secondary)
                } header: {
                    Text("Subscriptions")
                }
                if dashboard.hub != nil {
                    Button("Disconnect and clear readings", role: .destructive) { leaving = true }
                }
            }
            .navigationTitle("Tailscale server")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(dashboard.hub == nil ? "Connect" : "Save") {
                        guard let hub = Hub(address) else { return }
                        use(hub)
                    }
                    .disabled(Hub(address) == nil)
                }
            }
            .alert("Disconnect this device?", isPresented: $leaving) {
                Button("Disconnect", role: .destructive) { use(nil) }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("This clears saved quotas and subscription dates here and stops RAM sharing. Your server keeps running.")
            }
            .onAppear { address = dashboard.hub?.address ?? "" }
        }
    }

    private func use(_ hub: Hub?) {
        dashboard.connect(hub)
        quotas.connect(hub)
        // Connecting is the person asking for a first look.
        if hub != nil { quotas.sync() }
        dismiss()
    }
}
