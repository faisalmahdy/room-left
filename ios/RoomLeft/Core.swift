import Foundation

/// The readers shared with the Android app, so both phones turn a provider's
/// report into the same row. They are Rust, linked from `ios/native`.
enum Core {
    static func read(_ id: String, _ report: String, _ nowMs: Int64, _ offsetSecs: Int32) -> String {
        take(roomleft_read(id, report, nowMs, offsetSecs)) ?? #"{"error":"unreadable"}"#
    }

    static func forecast(_ samples: String, start: Int64, end: Int64, now: Int64, offsetSecs: Int32) -> String {
        take(roomleft_forecast(samples, start, end, now, offsetSecs)) ?? "{}"
    }

    private static func take(_ pointer: UnsafeMutablePointer<CChar>?) -> String? {
        guard let pointer else { return nil }
        defer { roomleft_release(pointer) }
        return String(cString: pointer)
    }
}
