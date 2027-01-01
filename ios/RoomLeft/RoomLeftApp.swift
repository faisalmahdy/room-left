import SwiftUI

@main
@MainActor
struct RoomLeftApp: App {
    var body: some Scene {
        WindowGroup { RootView() }
    }
}

/// The five places in the app, as in the Android app.
private enum Place: Hashable {
    case glance, limits, devices, dates, settings
}

@MainActor
private struct RootView: View {
    @Environment(\.scenePhase) private var phase
    @Environment(\.colorScheme) private var scheme
    @StateObject private var dashboard = Dashboard()
    @StateObject private var quotas = Quotas(hub: UserDefaults.standard.string(forKey: "hub").flatMap(Hub.init))
    @State private var place = Place.glance
    @State private var connecting = false
    @State private var dating: Slot?

    var body: some View {
        let colors = Palette(dark: scheme == .dark)
        // Times such as "48m" count down on the minute, whether or not anything arrives.
        TimelineView(.everyMinute) { _ in
            let look = Look(now: Quotas.now, quotas: quotas, dashboard: dashboard)
            let editDate: (String, String) -> Void = { dating = Slot(id: $0, name: $1) }
            TabView(selection: $place) {
                home(look, editDate)
                    .tabItem { Label("Glance", systemImage: "eye") }.tag(Place.glance)
                LimitsScreen(look: look, quotas: quotas, editDate: editDate) { connecting = true }
                    .tabItem { Label("Limits", systemImage: "chart.bar") }.tag(Place.limits)
                DevicesScreen(dashboard: dashboard) { connecting = true }
                    .tabItem { Label("Devices", systemImage: "desktopcomputer") }.tag(Place.devices)
                DatesScreen(look: look, quotas: quotas, editDate: editDate) { connecting = true }
                    .tabItem { Label("Dates", systemImage: "calendar") }.tag(Place.dates)
                SettingsScreen(look: look, quotas: quotas) { connecting = true }
                    .tabItem { Label("Settings", systemImage: "gearshape") }.tag(Place.settings)
            }
            .sheet(item: $dating) { slot in
                DateEditor(quotas: quotas, slot: slot, today: look.wall.day(look.now))
                    .environment(\.palette, colors).tint(colors.mint)
            }
        }
        .environment(\.palette, colors)
        .tint(colors.mint)
        .sheet(isPresented: $connecting) {
            ServerSheet(dashboard: dashboard, quotas: quotas).environment(\.palette, colors).tint(colors.mint)
        }
        .onAppear { setActive(phase == .active) }
        .onChange(of: phase) { setActive($0 == .active) }
    }

    @ViewBuilder
    private func home(_ look: Look, _ editDate: @escaping (String, String) -> Void) -> some View {
        if quotas.connected || quotas.demo {
            let model = quotas
            GlanceScreen(
                look: look, busy: quotas.busy, sample: quotas.demo, notice: quotas.error.map(explanation),
                empty: quotas.synced == 0 ? "Waiting for the first reading…" : "No AI accounts configured on this server.",
                actions: GlanceActions(refresh: quotas.sync, reload: { await model.refresh() },
                                       devices: { place = .devices }, exitSample: quotas.endDemo, editDate: editDate))
        } else {
            WelcomeScreen(connect: { connecting = true }, explore: quotas.startDemo, devices: { place = .devices })
        }
    }

    // Readings are only fetched, measured and shared while the app is in front.
    private func setActive(_ active: Bool) {
        dashboard.setActive(active)
        quotas.setActive(active)
    }
}
