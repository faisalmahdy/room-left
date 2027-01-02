import SwiftUI

/// The Tide palette of the other Room Left apps, in its light and dark form.
struct Palette {
    let dark: Bool
    let night: Color
    let ink: Color
    let panel: Color
    let dim: Color
    let mint: Color
    let healthy: Color
    let action: Color
    let border: Color
    let track: Color
    let soft: Color
    let low: Color
    let coral: Color

    init(dark: Bool) {
        func rgb(_ light: UInt32, _ night: UInt32, _ alpha: Double = 1) -> Color {
            let hex = dark ? night : light
            return Color(.sRGB, red: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255,
                         blue: Double(hex & 255) / 255, opacity: alpha)
        }
        self.dark = dark
        night = rgb(0xFCFCFC, 0x0A0A0A)
        ink = rgb(0x1B1B1E, 0xF5F5F5)
        panel = rgb(0xFFFFFF, 0x141414)
        dim = rgb(0x4D4D55, 0xC3C3CA)
        mint = rgb(0x006653, 0x75E2C5)
        healthy = rgb(0x008771, 0x47D2AE)
        action = rgb(0xA8540F, 0xFFCF8A)
        border = rgb(0x1B1B1E, 0xF5F5F5, 0.125)
        track = rgb(0x1B1B1E, 0xF5F5F5, 0.133)
        soft = rgb(0x006653, 0x75E2C5, 0.11)
        low = rgb(0x8A4700, 0xFFCB78)
        coral = rgb(0xAC2140, 0xFF9D9E)
    }

    func shade(_ left: Int) -> Color { left <= 10 ? coral : left <= 30 ? low : ink }
    func meter(_ left: Int) -> Color { left <= 30 ? shade(left) : healthy }
    func tone(_ tone: Tone) -> Color {
        switch tone {
        case .good: return mint
        case .warn: return low
        case .bad: return coral
        }
    }
}

private struct PaletteKey: EnvironmentKey {
    static let defaultValue = Palette(dark: false)
}

extension EnvironmentValues {
    var palette: Palette {
        get { self[PaletteKey.self] }
        set { self[PaletteKey.self] = newValue }
    }
}

/// Sizes follow the other apps' layouts and still grow with the text size set
/// on the device, up to the point where rows would stop lining up.
private struct Sized: ViewModifier {
    @ScaledMetric(relativeTo: .body) private var unit: CGFloat = 1
    let size: CGFloat
    let weight: Font.Weight

    func body(content: Content) -> some View {
        content.font(.system(size: size * min(unit, 1.35), weight: weight))
    }
}

extension View {
    func type(_ size: CGFloat, _ weight: Font.Weight = .regular) -> some View {
        modifier(Sized(size: size, weight: weight))
    }

    /// On an iPad a page keeps the width of a column and sits in the middle,
    /// so a figure stays next to the name it belongs to.
    func readable() -> some View {
        frame(maxWidth: 620).frame(maxWidth: .infinity)
    }

    /// The ground of a scrolling page. It also lies over the strip with the
    /// clock and battery, so a page scrolled up goes under it instead of
    /// showing through the time.
    func ground(_ colors: Palette) -> some View {
        background(colors.night.ignoresSafeArea())
            .safeAreaInset(edge: .top, spacing: 0) {
                Color.clear.frame(height: 0).background(colors.night)
            }
    }

    /// A surface that holds a group: the sentence, a day, an account.
    func card(_ colors: Palette, corner: CGFloat = 18) -> some View {
        background(RoundedRectangle(cornerRadius: corner, style: .continuous).fill(colors.panel))
            .overlay(RoundedRectangle(cornerRadius: corner, style: .continuous).strokeBorder(colors.border, lineWidth: 1))
    }
}

/// A provider's mark, or Room Left's own for anything else.
struct Logo: View {
    let id: String
    let size: CGFloat

    init(_ id: String, _ size: CGFloat) {
        self.id = id
        self.size = size
    }

    var body: some View {
        let known = ["claude", "codex", "grok", "antigravity", higgsfieldId]
        let provider = providerOf(id)
        Image(known.contains(provider) ? "logo_\(provider)" : "tide")
            .resizable()
            .interpolation(.high)
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// How much is left, as the filled part of a line. [tick] marks an even pace.
struct PaceBar: View {
    @Environment(\.palette) private var colors
    let percent: Int
    let fill: Color
    var tick: Double? = nil
    var height: CGFloat = 5

    var body: some View {
        GeometryReader { area in
            ZStack(alignment: .leading) {
                Capsule().fill(colors.track)
                if percent > 0 {
                    Capsule().fill(fill).frame(width: max(height, area.size.width * CGFloat(min(percent, 100)) / 100))
                }
                if let tick {
                    Rectangle().fill(colors.ink).frame(width: 2)
                        .padding(.horizontal, 1).background(colors.panel)
                        .offset(x: area.size.width * CGFloat(tick) / 100 - 2)
                }
            }
        }
        .frame(height: height)
        .accessibilityHidden(true)
    }
}

/// The two kinds of button: the one thing to do, and everything else.
struct RoomButton: ButtonStyle {
    @Environment(\.palette) private var colors
    @Environment(\.isEnabled) private var enabled
    var primary = false
    var wide = true

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .type(15, .semibold)
            .foregroundColor(primary ? colors.night : colors.mint)
            .multilineTextAlignment(.center)
            .padding(.horizontal, 13).padding(.vertical, 10)
            .frame(maxWidth: wide ? .infinity : nil, minHeight: 48)
            .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(primary ? colors.mint : colors.soft))
            .opacity(configuration.isPressed ? 0.7 : enabled ? 1 : 0.45)
    }
}

/// A caution in the accent's soft box: a failed sync, or the sample banner's neighbor.
struct Warning: View {
    @Environment(\.palette) private var colors
    let message: String

    var body: some View {
        Text(message).type(14).foregroundColor(colors.low).lineSpacing(3)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(14)
            .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(colors.soft))
    }
}

struct PageTitle: View {
    @Environment(\.palette) private var colors
    let text: String

    var body: some View {
        Text(text).type(23, .bold).foregroundColor(colors.ink)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .accessibilityAddTraits(.isHeader)
    }
}
