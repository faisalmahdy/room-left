import SwiftUI

/// What the home screen can ask the rest of the app to do.
struct GlanceActions {
    var refresh: () -> Void = {}
    /// The same, for pulling the page down: it returns once the answer is in.
    var reload: @Sendable () async -> Void = {}
    /// Open the Devices tab.
    var devices: () -> Void = {}
    /// Leave the sample readings.
    var exitSample: () -> Void = {}
    var editDate: (String, String) -> Void = { _, _ in }
}

private let shownToday = 3
private let shownPeers = 5

/// The home screen: one sentence, every account and device as a row, then what
/// returns today and this week. It is the layout of the Android app's Glance.
struct GlanceScreen: View {
    @Environment(\.palette) private var colors
    @Environment(\.displayScale) private var pixels
    @ScaledMetric(relativeTo: .body) private var unit: CGFloat = 1
    let look: Look
    var busy = false
    var sample = false
    /// Why the last sync failed, in words.
    var notice: String? = nil
    var empty = "Refresh to check subscriptions."
    var actions = GlanceActions()
    /// The account whose row is open in place.
    @State private var open: String? = nil
    @State private var allToday = false
    @State private var day: LocalDay? = nil

    private var data: Overview { look.rows }
    private var glance: Glance { look.home }
    /// Number columns keep their place when the text grows, up to a point.
    private var scale: CGFloat { min(unit, 1.25) }
    private var large: Bool { unit > 1.05 }

    var body: some View {
        ScrollView {
            content.padding(.horizontal, large ? 12 : 16).padding(.top, 2).padding(.bottom, 20)
                .readable()
        }
        .background(colors.night.ignoresSafeArea())
        .refreshable { [reload = actions.reload] in await reload() }
    }

    /// The page without its scrolling, so it can also be drawn at full length.
    var content: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            if sample {
                Button("Sample readings   ·   Exit preview", action: actions.exitSample)
                    .buttonStyle(RoomButton()).padding(.top, 2)
            } else if let notice {
                Warning(message: notice).padding(.top, 2)
            }
            verdict.padding(.top, sample || notice != nil ? 10 : 4)
            heading("AI", columns: [("Left", valueWidth), ("Resets in", resetWidth)])
            if data.ai.isEmpty {
                Text(empty).type(14).foregroundColor(colors.dim).lineSpacing(3)
                    .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
            }
            ForEach(data.ai) { item in
                account(item)
                rule
            }
            heading("Devices", note: "GiB free", columns: [("CPU", cpuWidth), ("RAM", spaceWidth), ("Disk", spaceWidth)])
            ForEach(data.devices.prefix(shownPeers + 1)) { item in
                device(item)
                rule
            }
            if data.devices.count > shownPeers + 1 {
                link("\(data.devices.count - shownPeers - 1) more in Devices  ›", action: actions.devices)
            } else if data.devices.count == 1 {
                link("Add your other devices  ›", action: actions.devices)
            }
            today.padding(.top, 16)
            week.padding(.top, 18)
        }
    }

    private var rule: some View {
        // One pixel, whatever the screen: half a point smears on an iPhone with three pixels to the point.
        Rectangle().fill(colors.border).frame(height: 1 / max(1, pixels))
    }

    private func link(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title).type(13, .semibold).foregroundColor(colors.mint)
                .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    // MARK: The top

    private var header: some View {
        let stamp = busy ? "Refreshing…" : data.stamp
        let under = large || stamp.count > 14
        return HStack(spacing: 0) {
            Logo("tide", 30)
            VStack(alignment: .leading, spacing: 2) {
                Text("Room Left").type(20, .bold).foregroundColor(colors.ink)
                if under, !stamp.isEmpty { Text(stamp).type(12).foregroundColor(colors.dim) }
            }
            .padding(.leading, 9)
            Spacer(minLength: 8)
            if !under, !stamp.isEmpty { Text(stamp).type(12).foregroundColor(colors.dim) }
            Button(action: actions.refresh) {
                Image(systemName: "arrow.clockwise").font(.system(size: 19, weight: .semibold))
                    .foregroundColor(colors.mint).frame(width: 48, height: 48).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(busy || sample)
            .opacity(busy ? 0.45 : 1)
            .accessibilityLabel("Refresh")
            .padding(.leading, 2)
        }
        .frame(minHeight: 52)
    }

    private var verdict: some View {
        let said = glance.verdict
        var title = AttributedString(said.title)
        if !said.key.isEmpty, let range = title.range(of: said.key) {
            title[range].foregroundColor = colors.tone(said.tone)
        }
        let strip = HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 5) {
                Text(title).type(large ? 19 : 21, .bold).foregroundColor(colors.ink).lineSpacing(2)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
                if !said.detail.isEmpty {
                    Text(said.detail).type(13).foregroundColor(colors.dim).lineSpacing(3)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if let ready = glance.ready {
                Rectangle().fill(colors.border).frame(width: 1)
                VStack(spacing: 3) {
                    Text("\(ready) of \(glance.total)").type(17, .bold).foregroundColor(colors.ink).monospacedDigit()
                    Text("ready now").type(11).foregroundColor(colors.dim)
                }
                .fixedSize()
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(ready) of \(glance.total) ready now")
            }
        }
        .padding(.horizontal, 15).padding(.vertical, 13)
        .frame(maxWidth: .infinity, minHeight: 72, alignment: .leading)
        .card(colors)
        return Button {
            if said.device {
                actions.devices()
            } else if let id = said.id {
                withAnimation(.easeOut(duration: 0.2)) { open = id }
            }
        } label: { strip }
        .buttonStyle(.plain)
        .disabled(!said.device && said.id == nil)
    }

    private func heading(_ title: String, note: String? = nil, columns: [(String, CGFloat)]) -> some View {
        VStack(spacing: 0) {
            HStack(alignment: .lastTextBaseline, spacing: 0) {
                // Large text leaves no room beside the title, so the unit goes under it.
                let name = Group {
                    Text(title).type(16, .bold).foregroundColor(colors.ink).accessibilityAddTraits(.isHeader)
                    if let note {
                        Text(note).type(11).foregroundColor(colors.dim).lineLimit(1).padding(.leading, large ? 0 : 8)
                    }
                }
                if large {
                    VStack(alignment: .leading, spacing: 0) { name }
                } else {
                    HStack(alignment: .lastTextBaseline, spacing: 0) { name }
                }
                Spacer(minLength: 0)
                ForEach(columns, id: \.0) { label, width in
                    Text(label).type(11, .semibold).foregroundColor(colors.dim)
                        .frame(width: width, alignment: .trailing)
                }
            }
            .padding(.top, 14).padding(.bottom, 7)
            rule
        }
    }

    // MARK: Accounts

    private var valueWidth: CGFloat { (large ? 50 : 56) * scale }
    private var resetWidth: CGFloat { (large ? 76 : 84) * scale }

    @ViewBuilder
    private func account(_ item: OverviewAI) -> some View {
        let credits = item.id == higgsfieldId
        let first = item.id == glance.first
        let value = item.out ? "Out" : credits ? String(item.value.dropLast(item.value.hasSuffix(" cr") ? 3 : 0)) : item.value
        let reset = item.out ? item.back ?? item.reset : item.reset
        let tone = item.stale ? colors.dim : item.out || item.low ? colors.coral : colors.ink
        Button {
            withAnimation(.easeOut(duration: 0.2)) { open = open == item.id ? nil : item.id }
        } label: {
            HStack(spacing: 0) {
                Logo(item.id, 26).opacity(item.stale || item.out ? 0.6 : 1)
                VStack(alignment: .leading, spacing: 0) {
                    HStack(spacing: 7) {
                        Text(item.name).type(15, .semibold).foregroundColor(colors.ink).lineLimit(1)
                        if first {
                            Text("Use first").type(11, .semibold).foregroundColor(colors.mint).fixedSize()
                                .padding(.horizontal, 7).padding(.vertical, 3)
                                .background(Capsule().fill(colors.soft))
                        }
                    }
                    if credits {
                        Text("Credits").type(11).foregroundColor(colors.dim).padding(.top, 4)
                    } else if item.out {
                        // While an account is out, the bar is the wait: how much of the window has passed.
                        if let elapsed = item.elapsed { PaceBar(percent: elapsed, fill: colors.action).padding(.top, 7) }
                    } else if let percent = item.percent {
                        PaceBar(percent: percent, fill: item.stale ? colors.dim : item.low ? colors.coral : colors.healthy)
                            .padding(.top, 7)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.leading, 10)
                Text(value).type(value.count > 5 ? 14 : 17, .bold).foregroundColor(tone).monospacedDigit()
                    .lineLimit(1).minimumScaleFactor(0.7)
                    .frame(width: valueWidth - 4, alignment: .trailing).padding(.leading, 4)
                // "Renews Jan 6" breaks after the verb, never in the middle of the date.
                Text(reset.count > 10 ? reset.replacingFirst(" ", with: "\n") : reset)
                    .type(reset.count > 9 ? 12 : 13, item.soon ? .semibold : .regular)
                    .foregroundColor(item.soon ? colors.mint : colors.dim).monospacedDigit()
                    .multilineTextAlignment(.trailing).lineLimit(2)
                    .frame(width: resetWidth - 4, alignment: .trailing).padding(.leading, 4)
            }
            .padding(.vertical, 8)
            .frame(minHeight: 54)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spoken(item, reset: reset, first: first))
        .accessibilityAddTraits(.isButton)
        if open == item.id {
            detail(item.id).padding(.top, 2).padding(.bottom, 10)
        }
    }

    private func spoken(_ item: OverviewAI, reset: String, first: Bool) -> String {
        let credits = item.id == higgsfieldId
        let status = reset == "—" ? "" : item.out ? (item.back == nil ? ", \(reset)" : ", back in \(reset)")
            : item.stale || credits ? ", \(reset)" : ", resets in \(reset)"
        let amount = item.out ? ", out" : item.value == "—" ? "" : ", \(item.value) left"
        return item.name + amount + status + (first ? ", use first" : "")
    }

    @ViewBuilder
    private func detail(_ id: String) -> some View {
        if id == higgsfieldId, let balance = look.balance {
            CreditCard(balance: balance, look: look, editDate: sample ? nil : actions.editDate)
        } else if let reading = look.readings.first(where: { $0.id == id }) {
            AccountCard(reading: reading, look: look, inline: true, editDate: sample ? nil : actions.editDate) { other in
                withAnimation(.easeOut(duration: 0.2)) { open = other }
            }
        }
    }

    // MARK: Devices

    private var cpuWidth: CGFloat { (large ? 38 : 42) * scale }
    private var spaceWidth: CGFloat { (large ? 68 : 78) * scale }

    private func device(_ item: OverviewDevice) -> some View {
        let saved = item.state != nil
        return Button(action: actions.devices) {
            HStack(spacing: 0) {
                Image(systemName: item.symbol).font(.system(size: 17)).foregroundColor(colors.mint)
                    .frame(width: 24, height: 24).opacity(saved ? 0.6 : 1).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 3) {
                    Text(item.name).type(15, .semibold)
                        .foregroundColor(item.state == "Offline" ? colors.dim : colors.ink).lineLimit(large ? 2 : 1)
                    if let state = item.state, item.ram != nil || item.disk != nil {
                        Text(state).type(11).foregroundColor(colors.dim)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.leading, 10)
                if item.ram == nil && item.disk == nil {
                    // Nothing to line up, so the reason takes the place of the three figures.
                    Text(item.state ?? "No reading").type(13).foregroundColor(colors.dim)
                } else {
                    Text(item.cpu.map { "\($0)%" } ?? "—").type(14, item.cpu == nil ? .regular : .semibold)
                        .foregroundColor(item.cpu == nil ? colors.dim : (item.cpu ?? 0) >= 90 ? colors.low : colors.ink)
                        .monospacedDigit().frame(width: cpuWidth, alignment: .trailing)
                        .accessibilityLabel(item.cpu.map { "CPU \($0)% busy" } ?? "CPU unavailable")
                    FreeSpace(space: item.ram, title: "RAM", warning: item.lowRam, saved: saved, locale: look.wall.locale)
                        .frame(width: spaceWidth)
                    FreeSpace(space: item.disk, title: "Disk", warning: item.lowDisk, saved: saved, locale: look.wall.locale)
                        .frame(width: spaceWidth)
                }
            }
            .padding(.vertical, 8)
            .frame(minHeight: 54)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    // MARK: Today

    private var today: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text("Today").type(16, .bold).foregroundColor(colors.ink).accessibilityAddTraits(.isHeader)
                Spacer()
                Text(look.wall.day(look.now).dated).type(12).foregroundColor(colors.dim)
            }
            if glance.today.isEmpty {
                Text("Nothing resets in the next 24 hours.").type(13).foregroundColor(colors.dim).padding(.top, 8)
            } else {
                DayLine(now: look.now, moments: glance.today).frame(height: 58).padding(.top, 12)
                let later = max(0, glance.today.count - shownToday)
                ForEach(glance.today.prefix(allToday ? glance.today.count : shownToday)) { moment in
                    Button {
                        withAnimation(.easeOut(duration: 0.2)) { open = moment.account }
                    } label: { event(moment) }
                    .buttonStyle(.plain)
                    .padding(.top, moment == glance.today.first ? 6 : 0)
                }
                if later > 0, !allToday {
                    Button { allToday = true } label: {
                        Text("\(later) more today  ›").type(13, .semibold).foregroundColor(colors.mint)
                            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(.horizontal, 15).padding(.vertical, 13)
        .frame(maxWidth: .infinity, alignment: .leading)
        .card(colors)
    }

    private func event(_ moment: Moment) -> some View {
        let time = look.wall.time(moment.at)
        let ahead = remaining(moment.at, look.now)
        return HStack(spacing: 0) {
            Text(time).type(13, .bold).foregroundColor(colors.ink).monospacedDigit()
                .frame(width: (time.count > 5 ? 70 : 48) * scale, alignment: .leading)
            Logo(moment.account, 18)
            // Wraps before it is cut: the end of the sentence says what happens.
            Text(moment.text).type(13).foregroundColor(moment.warn ? colors.low : colors.ink).lineLimit(3)
                .frame(maxWidth: .infinity, alignment: .leading).padding(.leading, 8)
            Text(ahead).type(12).foregroundColor(colors.dim).monospacedDigit().padding(.leading, 4)
        }
        .padding(.vertical, 4)
        .frame(minHeight: 44)
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(time), \(moment.text), in \(ahead)")
    }

    // MARK: The week

    private var week: some View {
        let firstBusy = glance.week.firstIndex { !$0.marks.isEmpty }
        let kept = glance.week.firstIndex { $0.date == day && !$0.marks.isEmpty }
        let chosen = kept ?? firstBusy
        return VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .lastTextBaseline) {
                Text("Next 7 days").type(16, .bold).foregroundColor(colors.ink).accessibilityAddTraits(.isHeader)
                Spacer()
                Text("refills and renewals").type(11).foregroundColor(colors.dim)
            }
            HStack(alignment: .top, spacing: 0) {
                ForEach(Array(glance.week.enumerated()), id: \.element.id) { index, date in
                    cell(date, index: index, on: index == chosen)
                }
            }
            .padding(.top, 8)
            Group {
                if let chosen {
                    Text(caption(glance.week[chosen], index: chosen)).foregroundColor(colors.ink)
                } else {
                    Text("No refills or renewals this week.").foregroundColor(colors.dim)
                }
            }
            .type(13).lineSpacing(3).fixedSize(horizontal: false, vertical: true).padding(.top, 6)
        }
    }

    private func caption(_ picked: WeekDay, index: Int) -> AttributedString {
        var title = AttributedString(index == 0 ? "Today" : index == 1 ? "Tomorrow" : picked.date.dated)
        title.inlinePresentationIntent = .stronglyEmphasized
        for mark in picked.marks {
            title += AttributedString("  ·  ")
            var text = AttributedString(mark.text)
            if mark.ends { text.foregroundColor = colors.low }
            title += text
        }
        return title
    }

    private func cell(_ date: WeekDay, index: Int, on: Bool) -> some View {
        let busyDay = !date.marks.isEmpty
        let ids = date.marks.map(\.id).reduce(into: [String]()) { list, id in
            if !list.contains(id) { list.append(id) }
        }
        let weekday = index == 0 ? "Today" : date.date.shortWeekday
        let view = VStack(spacing: 0) {
            HStack(spacing: -5) {
                ForEach(ids.prefix(ids.count > 2 ? 1 : 2), id: \.self) { Logo($0, 18) }
                if ids.count > 2 {
                    Text("+\(ids.count - 1)").type(10, .semibold).foregroundColor(colors.dim).padding(.leading, 7)
                }
            }
            .frame(height: 22)
            RoundedRectangle(cornerRadius: 3).fill(date.marks.contains { $0.ends } ? colors.low : busyDay ? colors.mint : colors.track)
                .frame(width: 6, height: 6).padding(.top, 4)
            Text(weekday).type(10).foregroundColor(colors.dim).lineLimit(1).minimumScaleFactor(0.8).padding(.top, 5)
            Text("\(date.date.day)").type(13, busyDay ? .semibold : .regular)
                .foregroundColor(busyDay ? colors.ink : colors.dim).monospacedDigit().padding(.top, 2)
        }
        .padding(.vertical, 6)
        .frame(maxWidth: .infinity, minHeight: 72)
        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(on ? colors.soft : .clear))
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(weekday) \(date.date.day)" + date.marks.map { ", " + $0.text }.joined())
        return Group {
            if busyDay {
                view.onTapGesture { day = date.date }.accessibilityAddTraits(.isButton)
            } else {
                view
            }
        }
    }
}

private extension String {
    func replacingFirst(_ target: String, with other: String) -> String {
        guard let range = range(of: target) else { return self }
        return replacingCharacters(in: range, with: other)
    }
}

func gib(_ bytes: Int64, locale: Locale = .current) -> String {
    let value = Double(bytes) / Double(1 << 30)
    return bytes > 0 && value < 0.1 ? "<0.1" : String(format: "%.1f", locale: locale, value)
}

/// Free of total, with the free share as a bar: a full bar is an empty machine.
private struct FreeSpace: View {
    @Environment(\.palette) private var colors
    let space: Capacity?
    let title: String
    let warning: Bool
    let saved: Bool
    let locale: Locale

    private func number(_ bytes: Int64) -> String {
        if bytes % (1 << 30) == 0 { return String(bytes >> 30) }
        if bytes >= 100 << 30 { return String((bytes + (1 << 29)) >> 30) }
        return gib(bytes, locale: locale)
    }

    var body: some View {
        if let space {
            let free = number(space.available)
            let total = number(space.total)
            let size: CGFloat = free.count + total.count > 7 ? 12 : 14
            VStack(alignment: .trailing, spacing: 6) {
                HStack(alignment: .lastTextBaseline, spacing: 0) {
                    Text(free).type(size, .semibold)
                    Text(" / \(total)").type(size * 0.82)
                }
                .foregroundColor(saved ? colors.dim : warning ? colors.low : colors.ink)
                .monospacedDigit().lineLimit(1).minimumScaleFactor(0.75)
                PaceBar(percent: space.availablePercent, fill: saved ? colors.dim : warning ? colors.low : colors.healthy,
                        height: 4)
            }
            .padding(.leading, 8)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(title) \(free) of \(total) GiB free")
        } else {
            Text("—").type(14).foregroundColor(colors.dim).frame(maxWidth: .infinity, alignment: .trailing)
                .accessibilityLabel("\(title) unavailable")
        }
    }
}

/// The next 24 hours on one line. The first hours get the most room, because
/// that is where "is it back yet" is decided.
struct DayLine: View {
    @Environment(\.palette) private var colors
    let now: Int64
    let moments: [Moment]

    private static let stops: [(hours: Double, share: CGFloat)] = [(0, 0), (1, 0.18), (3, 0.36), (6, 0.54), (12, 0.76), (24, 1)]

    /// Where a time from now sits along the line, from 0 to 1.
    static func place(_ ahead: Int64) -> CGFloat {
        let hours = min(24, max(0, Double(ahead) / Double(60 * minuteMs)))
        let next = max(1, stops.firstIndex { $0.hours >= hours } ?? stops.count - 1)
        let from = stops[next - 1]
        let to = stops[next]
        return from.share + (to.share - from.share) * CGFloat((hours - from.hours) / (to.hours - from.hours))
    }

    var body: some View {
        GeometryReader { area in
            let pin: CGFloat = 22
            let start = pin / 2
            let span = max(1, area.size.width - pin)
            let line = pin + 9
            let label: CGFloat = 34
            ZStack(alignment: .topLeading) {
                Capsule().fill(colors.track).frame(width: span, height: 3).offset(x: start, y: line - 1.5)
                ForEach(DayLine.stops, id: \.hours) { stop in
                    let x = start + span * stop.share
                    if stop.hours > 0 {
                        Rectangle().fill(colors.dim).frame(width: 1, height: 7).offset(x: x - 0.5, y: line - 3.5)
                    }
                    // The first label starts where the line does and the last one ends with it.
                    Text(stop.hours == 0 ? "now" : "\(Int(stop.hours))h").font(.system(size: 10)).foregroundColor(colors.dim)
                        .lineLimit(1)
                        .frame(width: label, alignment: stop.share == 0 ? .leading : stop.share == 1 ? .trailing : .center)
                        .offset(x: stop.share == 0 ? 0 : stop.share == 1 ? area.size.width - label : x - label / 2,
                                y: line + 9)
                }
                Circle().fill(colors.mint).frame(width: 9, height: 9).offset(x: start - 4.5, y: line - 4.5)
                ForEach(Array(places(start: start, span: span, pin: pin).enumerated()), id: \.offset) { index, x in
                    let moment = moments[index]
                    let ring = moment.warn ? colors.low : colors.mint
                    Rectangle().fill(ring).frame(width: 1.5, height: line - pin + 1).offset(x: x - 0.75, y: pin - 1)
                    Circle().fill(colors.night).frame(width: pin, height: pin)
                        .overlay(Circle().strokeBorder(ring, lineWidth: 1.5))
                        .overlay(Logo(moment.account, 13))
                        .offset(x: x - pin / 2, y: 0)
                }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(moments.count == 1 ? "1 event in the next 24 hours" : "\(moments.count) events in the next 24 hours")
    }

    // Two things at the same minute still get a pin each, side by side.
    private func places(start: CGFloat, span: CGFloat, pin: CGFloat) -> [CGFloat] {
        var last = -CGFloat.infinity
        return moments.map { moment in
            last = min(start + span, max(start + span * DayLine.place(moment.at - now), last + pin + 1))
            return last
        }
    }
}
