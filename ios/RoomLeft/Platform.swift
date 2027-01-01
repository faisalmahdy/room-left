import SwiftUI

// The few places where the screens touch UIKit. Everything else is plain
// SwiftUI, so the screens can also be type-checked and drawn on a Mac, where
// no iPhone SDK is installed.

#if canImport(UIKit)
import UIKit

enum ThisDevice {
    static var isPad: Bool { UIDevice.current.userInterfaceIdiom == .pad }
}

extension View {
    /// A field for a server address: no capitals, no corrections, the URL keys.
    func addressField() -> some View {
        keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
    }

    func inlineTitle() -> some View { navigationBarTitleDisplayMode(.inline) }
}
#else
enum ThisDevice {
    static var isPad: Bool { false }
}

extension View {
    func addressField() -> some View { autocorrectionDisabled() }
    func inlineTitle() -> some View { self }
}
#endif

extension ThisDevice {
    static var name: String { isPad ? "This iPad" : "This iPhone" }
    static var os: String { isPad ? "ipados" : "ios" }
    static var symbol: String { isPad ? "ipad" : "iphone" }
}
