import SwiftUI

/// Storage and RAM: this device in full, then every other one the server knows.
@MainActor
struct DevicesScreen: View {
    @Environment(\.scenePhase) private var phase
    @Environment(\.palette) private var colors
    @ObservedObject var dashboard: Dashboard
    /// Open the sheet that connects, changes or leaves the server.
    var connect: () -> Void = {}
    @State private var confirmingRAM = false

    var body: some View {
        NavigationStack {
            List {
                Section {
                    localCard
                } footer: {
                    Text("Estimated RAM left includes free and inactive pages. iOS may still need some inactive pages.")
                }
                .listRowBackground(colors.panel)
                Section("Tailscale") {
                    Button(action: connect) {
                        Label(dashboard.hub?.address ?? "Connect server", systemImage: "server.rack")
                    }
                    if let hub = dashboard.hub {
                        sharingControls(hub)
                        if let problem = dashboard.problem {
                            Label(problem + " Retrying automatically.", systemImage: "exclamationmark.triangle")
                                .font(.callout)
                        } else if dashboard.fleet == nil {
                            ProgressView("Checking devices…")
                        }
                    } else {
                        Text("Connect to your Room Left server to see your other devices.")
                            .foregroundStyle(.secondary)
                    }
                }
                .listRowBackground(colors.panel)
                if let fleet = dashboard.fleet {
                    Section("Other devices") {
                        ForEach(fleet.peers) { device in
                            DeviceCard(device: device, serverTime: fleet.generatedAt,
                                       received: dashboard.receivedAt, isHub: device.id == fleet.selfId)
                        }
                    }
                    .listRowBackground(colors.panel)
                }
            }
            // The same ground as the other tabs, in place of the system's grey.
            .scrollContentBackground(.hidden)
            .background(colors.night.ignoresSafeArea())
            .navigationTitle("Devices")
        }
        .onChange(of: phase) { phase in
            if phase != .active { confirmingRAM = false }
        }
    }

    private var localCard: some View {
        VStack(alignment: .leading, spacing: 16) {
            let pad = ThisDevice.isPad
            Label(ThisDevice.name, systemImage: ThisDevice.symbol)
                .font(.headline)
            #if targetEnvironment(simulator)
            Text("Run on an iPhone or iPad to see local readings.")
            #else
            if let reading = dashboard.local {
                if let disk = reading.storage {
                    Meter(title: "Internal storage", capacity: disk)
                    if disk.warning(for: .disk, live: true) != nil {
                        Text(pad ? "Review space in Settings → General → iPad Storage."
                                 : "Review space in Settings → General → iPhone Storage.")
                            .font(.footnote).foregroundStyle(.secondary)
                    }
                } else {
                    Text("Storage unavailable")
                }
                if let ram = reading.memory {
                    Meter(title: "RAM (estimate)", capacity: ram, kind: .ram)
                } else if let total = reading.totalRAM {
                    Text("RAM · \(formatBytes(total, true)) total · Estimate unavailable")
                } else {
                    Text("RAM unavailable")
                }
            } else {
                ProgressView("Checking this device…")
            }
            #endif
        }
        .padding(.vertical, 8)
    }

    @ViewBuilder
    private func sharingControls(_ hub: Hub) -> some View {
        #if !targetEnvironment(simulator)
        VStack(alignment: .leading, spacing: 6) {
            Toggle("Share RAM", isOn: Binding(
                get: { dashboard.sharingWith == hub },
                set: { enabled in
                    if enabled { confirmingRAM = true } else { dashboard.shareRAM(with: nil) }
                }
            ))
            .alert("Share RAM with \(hub.address)?", isPresented: $confirmingRAM) {
                Button("Share RAM") { dashboard.shareRAM(with: hub) }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("Send total and estimated available RAM every 12 seconds while the app is active. The server keeps the last report for up to 24 hours for your other devices to view. Storage stays on this device.")
            }
            Text("RAM sharing pauses when the screen locks or you leave Room Left.")
                .font(.footnote).foregroundStyle(.secondary)
            if let status = dashboard.shareStatus {
                Text(status).font(.footnote)
            }
        }
        #else
        Text("View only · Simulator sharing is disabled.").font(.footnote)
        #endif
    }
}

private struct DeviceCard: View {
    let device: Device
    let serverTime: Int64
    let received: Date
    let isHub: Bool

    var body: some View {
        if let sample = device.sample, device.isLive(at: serverTime) {
            // Expire exactly once between polls, without comparing server and phone clocks.
            let delay = Double(45_001 - (serverTime - sample.at)) / 1000
            let expiry = received.addingTimeInterval(delay)
            TimelineView(.explicit([received, expiry])) { context in
                card(live: context.date < expiry)
            }
        } else {
            card(live: false)
        }
    }

    private func card(live: Bool) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(device.name).font(.headline)
                Text(device.os + (isHub ? " · Server" : "") + " · " + status(live))
                    .font(.subheadline).foregroundStyle(.secondary)
                if !device.online, let seen = device.lastSeen {
                    Text("Last seen \(date(seen))").font(.caption)
                }
            }
            if let sample = device.sample {
                if !live { Text("Last reading \(date(sample.at))").font(.caption) }
                if sample.disks.isEmpty { Text("No storage report").font(.footnote) }
                ForEach(sample.disks, id: \.name) { disk in
                    let title = disk.name + " · " + disk.format + (disk.removable ? " · Removable" : "")
                    Meter(title: title, capacity: disk.capacity, live: live, remoteDisk: disk)
                }
                if let ram = sample.memory {
                    let title = ["ios", "ipados"].contains(device.os.lowercased()) ? "RAM (estimate)" : "RAM"
                    Meter(title: title, capacity: ram, kind: .ram, live: live)
                } else {
                    Text("RAM unavailable").font(.footnote)
                }
                if let swap = sample.swap {
                    Meter(title: "Swap", capacity: swap, kind: .swap, live: live)
                }
            } else {
                Text("No capacity report yet. Open Room Left and enable sharing on this device.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 8)
    }

    private func status(_ live: Bool) -> String {
        guard device.online else { return "Offline" }
        guard device.sample != nil else { return "Online" }
        return live ? "Live" : "Stale"
    }

    private func date(_ ms: Int64) -> String {
        Date(timeIntervalSince1970: Double(ms) / 1000).formatted(date: .abbreviated, time: .shortened)
    }
}

private func formatBytes(_ bytes: Int64, _ memory: Bool) -> String {
    bytes == 0 ? "0 B" : ByteCountFormatter.string(fromByteCount: bytes, countStyle: memory ? .memory : .file)
}

private struct Meter: View {
    @Environment(\.palette) private var colors
    let title: String
    let capacity: Capacity
    var kind: Capacity.Kind = .disk
    var live = true
    var remoteDisk: Disk? = nil

    var body: some View {
        let fraction = capacity.fraction
        let memory = kind != .disk
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(title)
                Spacer()
                if let warning = capacity.warning(for: kind, live: live) {
                    Text(warning == .critical ? "Critical" : "Low")
                        .foregroundStyle(meterColor).fontWeight(.semibold)
                }
                Text("\(Int((fraction * 100).rounded()))% left").fontWeight(.semibold)
            }
            ProgressView(value: fraction).tint(meterColor).accessibilityHidden(true)
            Text("\(formatBytes(capacity.available, memory)) available of \(formatBytes(capacity.total, memory)) · \(usage)")
                .font(.footnote).foregroundStyle(.secondary)
        }
        .font(.subheadline).monospacedDigit().accessibilityElement(children: .combine)
    }

    private var usage: String {
        let unavailable = formatBytes(capacity.total - capacity.available, kind != .disk)
        guard let remoteDisk else { return "\(unavailable) used" }
        guard let amounts = remoteDisk.allocation else { return "\(unavailable) used or reserved" }
        return "\(formatBytes(amounts.used, false)) used · \(formatBytes(amounts.reserved, false)) reserved"
    }

    private var meterColor: Color {
        if !live { return .gray }
        switch capacity.warning(for: kind, live: live) {
        case .critical: return colors.coral
        case .low: return colors.low
        case nil: return kind == .swap ? .secondary : colors.healthy
        }
    }
}
