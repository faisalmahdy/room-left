import Foundation

// Run with Capacity.swift and swiftc. No device, account, or network required.
@main
enum CapacityTests {
    static func main() throws {
        let hub = Hub("My-Hub.TailNET.ts.net")
        precondition(hub?.endpoint.absoluteString == "https://my-hub.tailnet.ts.net:8443/v1/capacity")
        precondition(hub == Hub("my-hub.tailnet.ts.net:8443"))
        let longest = String(repeating: "a", count: 63)
        precondition(Hub("\(longest).\(longest).ts.net:8443") != nil)
        for bad in ["", "host", "127.0.0.1", "a.ts.net", "a.b.c.ts.net", "a.b.ts.net.",
                    "a..ts.net", "-a.b.ts.net", "a.b-.ts.net", "a.b.ts.net:443",
                    "a.b.ts.net:8443:8443", "a.b.ts.net:08443", "\(longest)x.b.ts.net",
                    "https://a.b.ts.net", "user@a.b.ts.net", "a.b.ts.net/path",
                    "a.b.ts.net?query", "a.b.ts.net#fragment", "a.b.ts.net\n",
                    "a%00.b.ts.net", "a.b.ts.net.example.org", "a_b.c.ts.net", "K.b.ts.net"] {
            precondition(Hub(bad) == nil, bad)
        }

        let json = """
        {"version":1,"generatedAt":50000,"selfId":"hub","viewerId":"phone","devices":[
          {"id":"phone","name":"me","os":"iOS","online":true,"lastSeen":null,"sample":null},
          {"id":"hub","name":"server","os":"linux","online":true,"lastSeen":null,"sample":{
            "at":5000,"memory":{"total":20,"available":10},"swap":{"total":7,"available":0},
            "disks":[{"name":"/","format":"ext4","total":50,"available":39,"free":40,"removable":false},
              {"name":"Volume 2","format":"exfat","total":19,"available":9,"free":9,"removable":true}]}},
          {"id":"pad","name":"tablet","os":"iOS","online":false,"lastSeen":49000,"sample":{
            "at":49000,"memory":{"total":8,"available":4},"disks":[]}},
          {"id":"other","name":"mobile","os":"android","online":true,"lastSeen":null,"sample":{
            "at":48000,"memory":null,
            "disks":[{"name":"Internal","format":"Storage","total":9,"available":0,"removable":false}]}}
        ]}
        """
        let fleet = try Fleet.decode(Data(json.utf8))
        precondition(fleet.peers.map(\.id) == ["hub", "pad", "other"])
        let server = fleet.peers[0]
        precondition(server.isLive(at: fleet.generatedAt))
        precondition(!server.isLive(at: fleet.generatedAt + 1))
        precondition(!server.isLive(at: 4999))
        precondition(!fleet.peers[1].isLive(at: fleet.generatedAt))
        precondition(!fleet.devices[0].isLive(at: fleet.generatedAt))
        precondition(server.sample?.memory?.fraction == 0.5)
        precondition(server.sample?.swap?.available == 0)
        guard let drives = server.sample?.disks, drives.count == 2 else { fatalError("Expected two volumes") }
        precondition(drives[0].available == 39 && drives[0].allocation?.used == 10)
        precondition(drives[0].allocation?.reserved == 1)
        precondition(drives[1].removable && drives[1].allocation?.used == 10)
        precondition(drives[1].allocation?.reserved == 0)
        precondition(fleet.peers[1].sample?.disks.isEmpty == true)
        precondition(fleet.peers[2].sample?.disks.first?.allocation == nil)
        for (old, new) in [(#""version":1"#, #""version":2"#), (#""id":"pad""#, #""id":"hub""#),
                           (#""selfId":"hub""#, #""selfId":"missing""#),
                           (#""viewerId":"phone""#, #""viewerId":"missing""#),
                           (#""viewerId":"phone""#, #""viewerId":"hub""#),
                           (#""id":"pad""#, #""id":"phone""#),
                           (#""total":20"#, #""total":0"#), (#""available":10"#, #""available":21"#),
                           (#""total":50"#, #""total":9007199254740992"#),
                           (#""free":40"#, #""free":38"#), (#""at":5000"#, #""at":-1"#),
                           (#""free":40"#, #""free":51"#), (#""Volume 2""#, #""/""#),
                           (#""available":0"#, #""available":-1"#), (#""server""#, #""a\nb""#)] {
            let bad = json.replacingOccurrences(of: old, with: new)
            precondition((try? Fleet.decode(Data(bad.utf8))) == nil, bad)
        }
        precondition(Fleet.limit == 1_048_576)
        var padded = Data(json.utf8)
        padded.append(Data(repeating: 32, count: Fleet.limit - padded.count))
        precondition((try? Fleet.decode(padded)) != nil)
        padded.append(32)
        precondition((try? Fleet.decode(padded)) == nil)

        func reading(_ amount: Int64) -> Capacity { Capacity(total: 1000, available: amount) }
        for kind: Capacity.Kind in [.ram, .disk] {
            precondition(reading(50).warning(for: kind, live: true) == .critical)
            precondition(reading(51).warning(for: kind, live: true) == .low)
            precondition(reading(0).warning(for: kind, live: false) == nil)
        }
        precondition(reading(100).warning(for: .ram, live: true) == .low)
        precondition(reading(101).warning(for: .ram, live: true) == nil)
        precondition(reading(150).warning(for: .disk, live: true) == .low)
        precondition(reading(151).warning(for: .disk, live: true) == nil)
        precondition(reading(0).warning(for: .swap, live: true) == nil)

        func canonical(_ data: Data) throws -> Data {
            let json = try JSONSerialization.jsonObject(with: data)
            return try JSONSerialization.data(withJSONObject: json, options: [.sortedKeys])
        }
        precondition(LocalReading(totalRAM: nil, availableRAM: 4, storage: reading(0)).ramReport == nil)
        precondition(LocalReading(totalRAM: 8, availableRAM: nil, storage: reading(0)).ramReport == nil)
        precondition(LocalReading(totalRAM: 8, availableRAM: 9, storage: reading(0)).ramReport == nil)
        let ramOnly = #"{"version":1,"memory":{"total":8,"available":4},"disks":[]}"#
        let expectedRAM = try canonical(Data(ramOnly.utf8))
        // Every RAM-only report must be identical even when storage is missing or invalid.
        for storage: Capacity? in [nil, reading(0), reading(711), reading(1001),
                                  Capacity(total: Int64.max, available: Int64.min)] {
            let local = LocalReading(totalRAM: 8, availableRAM: 4, storage: storage)
            guard let report = local.ramReport else { fatalError("Missing RAM-only report") }
            let data = try report.encoded()
            precondition(data.count < 16 * 1024)
            let actual = try canonical(data)
            precondition(actual == expectedRAM, String(decoding: data, as: UTF8.self))
        }
        print("Capacity tests passed")
    }
}
