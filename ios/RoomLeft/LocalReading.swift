import Darwin
import Foundation

extension LocalReading {
    static func current() async -> LocalReading {
        #if targetEnvironment(simulator)
        // The simulator reports the Mac's resources.
        return LocalReading(totalRAM: nil, availableRAM: nil, storage: nil)
        #else
        let bytes = ProcessInfo.processInfo.physicalMemory
        let total = bytes > 0 ? Int64(exactly: bytes) : nil
        return LocalReading(totalRAM: total, availableRAM: estimatedRAM(), storage: internalDisk())
        #endif
    }

    private static func internalDisk() -> Capacity? {
        let home = URL(fileURLWithPath: NSHomeDirectory(), isDirectory: true)
        guard let volume = try? home.resourceValues(forKeys: [.volumeTotalCapacityKey,
                                                             .volumeAvailableCapacityKey]),
              let total = volume.volumeTotalCapacity, let left = volume.volumeAvailableCapacity
        else { return nil }
        let disk = Capacity(total: Int64(total), available: Int64(left))
        return disk.valid ? disk : nil
    }

    private static func estimatedRAM() -> Int64? {
        let host = mach_host_self()
        defer { mach_port_deallocate(mach_task_self_, host) }
        var pageSize: vm_size_t = 0
        guard host_page_size(host, &pageSize) == KERN_SUCCESS, pageSize > 0 else { return nil }
        var stats = vm_statistics64()
        let words = MemoryLayout<vm_statistics64>.stride / MemoryLayout<integer_t>.stride
        var count = mach_msg_type_number_t(words)
        let result = withUnsafeMutablePointer(to: &stats) { pointer in
            pointer.withMemoryRebound(to: integer_t.self, capacity: words) {
                host_statistics64(host, HOST_VM_INFO64, $0, &count)
            }
        }
        guard result == KERN_SUCCESS, count >= 3 else { return nil }
        // Free + inactive pages are an estimate. Some inactive pages are still needed.
        let pages = Int64(stats.free_count) + Int64(stats.inactive_count)
        return pages * Int64(pageSize)
    }
}
