import Foundation

enum CapacityError: Error {
    case invalid, refused, missingService, redirected, server
}

struct Hub: Equatable {
    let address: String
    let endpoint: URL

    init?(_ input: String) {
        guard input.utf8.count <= 139, input.utf8.allSatisfy({ $0 < 128 }) else { return nil }
        let name = (input.hasSuffix(":8443") ? String(input.dropLast(5)) : input).lowercased()
        let labels = name.split(separator: ".", omittingEmptySubsequences: false)
        guard labels.count == 4, labels[2] == "ts", labels[3] == "net",
              labels.prefix(2).allSatisfy({ label in
                  (1...63).contains(label.count) && label.first != "-" && label.last != "-" &&
                  label.allSatisfy { $0.isLetter || $0.isNumber || $0 == "-" }
              }),
              let url = URL(string: "https://\(name):8443/v1/capacity") else { return nil }
        address = name + ":8443"
        endpoint = url
    }
}

private func validLabel(_ text: String, limit: Int) -> Bool {
    !text.isEmpty && text.utf8.count <= limit &&
        text.rangeOfCharacter(from: .controlCharacters.union(.newlines)) == nil
}

private let timestamps: ClosedRange<Int64> = 0...253_402_300_799_999

struct Capacity: Codable {
    enum Kind { case disk, ram, swap }
    enum Warning { case low, critical }

    let total: Int64
    let available: Int64

    var valid: Bool {
        (1...9_007_199_254_740_991).contains(total) && available >= 0 && available <= total
    }

    var fraction: Double { Double(available) / Double(total) }

    func warning(for kind: Kind, live: Bool) -> Warning? {
        guard live, kind != .swap, valid else { return nil }
        // Compare the original counts, before rounding the displayed percentage.
        if available * 100 <= total * 5 { return .critical }
        return available * 100 <= total * (kind == .ram ? 10 : 15) ? .low : nil
    }
}

struct Disk: Decodable {
    let name: String
    let format: String
    let total: Int64
    let available: Int64
    let free: Int64?
    let removable: Bool

    var capacity: Capacity { Capacity(total: total, available: available) }
    var allocation: (used: Int64, reserved: Int64)? {
        guard let free, valid else { return nil }
        return (total - free, free - available)
    }

    var valid: Bool {
        validLabel(name, limit: 32) && validLabel(format, limit: 16) && capacity.valid &&
            (free.map { (available...total).contains($0) } ?? true)
    }
}

struct LocalReading {
    let totalRAM: Int64?
    let availableRAM: Int64?
    let storage: Capacity?

    var memory: Capacity? {
        guard let totalRAM, let availableRAM else { return nil }
        let reading = Capacity(total: totalRAM, available: availableRAM)
        return reading.valid ? reading : nil
    }

    var ramReport: RAMReport? { memory.map(RAMReport.init) }
}

// The client accepts only this report. The API requires a disks key and [Never]
// can only represent an empty array, even in a development build.
struct RAMReport: Encodable {
    private let version = 1
    private let memory: Capacity
    private let disks: [Never] = []

    fileprivate init(memory: Capacity) { self.memory = memory }

    func encoded() throws -> Data {
        let body = try JSONEncoder().encode(self)
        guard body.count < 16 * 1024 else { throw CapacityError.invalid }
        return body
    }
}

struct Sample: Decodable {
    let at: Int64
    let memory: Capacity?
    let disks: [Disk]
    let swap: Capacity?
    /// One busy percentage for the whole computer. A phone cannot read its own.
    let cpu: Double?

    var valid: Bool {
        timestamps.contains(at) && (memory != nil || !disks.isEmpty) &&
            memory?.valid != false && swap?.valid != false &&
            (cpu.map { (0...100).contains($0) } ?? true) &&
            disks.count <= 32 && disks.allSatisfy(\.valid) &&
            Set(disks.map(\.name)).count == disks.count
    }
}

struct Device: Decodable, Identifiable {
    let id: String
    let name: String
    let os: String
    let online: Bool
    let lastSeen: Int64?
    let sample: Sample?

    var valid: Bool {
        validLabel(id, limit: 64) && validLabel(name, limit: 63) && validLabel(os, limit: 20) &&
            (lastSeen.map { timestamps.contains($0) } ?? true) && sample?.valid != false
    }

    func isLive(at serverTime: Int64) -> Bool {
        guard online, let sample else { return false }
        return (0...45_000).contains(serverTime - sample.at)
    }
}

struct Fleet: Decodable {
    static let limit = 1024 * 1024
    let version: Int
    let generatedAt: Int64
    let selfId: String
    let viewerId: String
    let devices: [Device]

    var peers: [Device] { devices.filter { $0.id != viewerId } }

    static func decode(_ body: Data) throws -> Fleet {
        guard body.count <= limit, let fleet = try? JSONDecoder().decode(Fleet.self, from: body),
              fleet.version == 1, timestamps.contains(fleet.generatedAt),
              validLabel(fleet.selfId, limit: 64), validLabel(fleet.viewerId, limit: 64),
              fleet.selfId != fleet.viewerId, (2...128).contains(fleet.devices.count),
              fleet.devices.allSatisfy(\.valid) else {
            throw CapacityError.invalid
        }
        let ids = Set(fleet.devices.map(\.id))
        guard ids.count == fleet.devices.count, ids.contains(fleet.selfId), ids.contains(fleet.viewerId) else {
            throw CapacityError.invalid
        }
        return fleet
    }
}
