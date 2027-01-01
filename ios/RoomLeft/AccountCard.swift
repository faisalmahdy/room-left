import SwiftUI

/// One account: its state, every limit, and on request the history of one of them.
struct AccountCard: View {
    @Environment(\.palette) private var colors
    let reading: Reading
    let look: Look
    /// Shown under the account's own row on the home screen, which already names it.
    var inline = false
    /// Nil while the dates cannot be changed, as in the sample.
    var editDate: ((String, String) -> Void)? = nil
    /// Show another account instead.
    var go: (String) -> Void = { _ in }
    @State private var expanded = false
    @State private var limitId: String?

    private var now: Int64 { look.now }

    var body: some View {
        let fresh = reading.fresh(now)
        let status = reading.condition(now, look.weekly)
        let featured = reading.featured(now, look.weekly)
        let quotas = reading.usesWeekly(look.weekly)
            ? reading.limits.filter(\.accountWeek) + reading.limits.filter { !$0.accountWeek } : reading.limits
        let selected = quotas.first { expanded && $0.id == limitId } ?? featured ?? quotas.first
        let hidden = expanded ? [] : quotas.filter { $0.left == 100 && $0.resetAt == nil && $0 != selected }
        let toggle = { (q: Quota?) in
            withAnimation(.easeOut(duration: 0.2)) {
                expanded = !(expanded && selected == q)
                limitId = q?.id
            }
        }
        VStack(alignment: .leading, spacing: 0) {
            header(status: status).contentShape(Rectangle()).onTapGesture { toggle(selected) }
            let credits = reading.resets(now)
            let extra = [reading.balance, credits.map { "\($0) reset" + ($0 == 1 ? "" : "s") }].compactMap { $0 }
            if !extra.isEmpty {
                Text(extra.joined(separator: "  ·  ")).type(14, .semibold).foregroundColor(fresh ? colors.mint : colors.dim)
                    .padding(.top, 7)
            }
            if let expiry = reading.expiries.first(where: { $0 > now }) {
                Text("Next credit expires \(look.wall.short(expiry, now: now))").type(13).foregroundColor(colors.dim)
                    .padding(.top, 4)
            }
            ForEach(reading.spend.filter(\.notable), id: \.label) { item in
                Text("\(item.label)  ·  \(item.value)").type(14, .semibold).foregroundColor(fresh ? colors.low : colors.dim)
                    .padding(.top, 7)
            }
            ForEach(quotas.filter { !hidden.contains($0) }, id: \.id) { q in
                QuotaRow(quota: q, now: now, live: fresh).padding(.top, 3)
                    .contentShape(Rectangle()).onTapGesture { toggle(q) }
            }
            if let issue = reading.issue, issue != look.outage {
                Text(explanation(issue)).type(14).foregroundColor(colors.low).padding(.top, 10)
            }
            let other = status == "At limit" ? alternative : nil
            // With a date to set, the way out gets a line of its own. Without one it shares the last line.
            if let other, editDate != nil {
                action("Try \(other.shortName)  ›") { go(other.id) }
            }
            if !quotas.isEmpty || !reading.spend.isEmpty {
                if expanded { details(selected) }
                let pace = selected.flatMap { fresh && !expanded && $0.active(now) ? $0.pace : nil }
                if let pace, editDate != nil {
                    Text(pace).type(12).foregroundColor(colors.dim).padding(.top, 6)
                }
                HStack(spacing: 8) {
                    if editDate != nil {
                        dateLink
                    } else if let other {
                        action("Try \(other.shortName)  ›") { go(other.id) }
                    } else {
                        Text(pace ?? "").type(12).foregroundColor(colors.dim)
                    }
                    Spacer(minLength: 0)
                    action(expanded ? "Close details  ⌃" : hidden.isEmpty ? "History  ›" : "\(hidden.count) full  ·  History  ›") {
                        toggle(selected)
                    }
                }
            } else if editDate != nil {
                dateLink
            }
        }
        .padding(.horizontal, 15).padding(.vertical, 11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .card(colors, corner: inline ? 16 : 19)
    }

    private var alternative: Reading? {
        look.readings.filter { $0.ready(now) }
            .max { ($0.featured(now, look.weekly)?.left ?? 0) < ($1.featured(now, look.weekly)?.left ?? 0) }
    }

    private func header(status: String) -> some View {
        let tint: Color
        switch status {
        case "Ready": tint = colors.mint
        case "At limit", "Nearly out": tint = colors.coral
        case "Saved", "Unknown": tint = colors.dim
        default: tint = colors.low
        }
        let checked = reading.checkedAt > 0 ? "Checked \(look.wall.short(reading.checkedAt, now: now))" : nil
        let subtitle = [reading.plan, checked].compactMap { $0 }.joined(separator: "  ·  ")
        return HStack(spacing: 0) {
            if !inline { Logo(reading.id, 30).padding(.trailing, 10) }
            VStack(alignment: .leading, spacing: 3) {
                if !inline { Text(reading.name).type(17, .semibold).foregroundColor(colors.ink) }
                if !subtitle.isEmpty { Text(subtitle).type(12).foregroundColor(colors.dim) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Text(status).type(12, .semibold).foregroundColor(tint).fixedSize()
                .padding(.horizontal, 8).padding(.vertical, 5)
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(tint.opacity(0.1)))
                .padding(.leading, 6)
        }
        .frame(minHeight: inline ? 36 : 48)
    }

    private func action(_ title: String, run: @escaping () -> Void) -> some View {
        Button(action: run) {
            Text(title).type(14, .semibold).foregroundColor(colors.mint)
                .frame(minHeight: 44).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private var dateLink: some View {
        let event = look.plans(reading.id)
        return DateLink(event: event, name: reading.name) { editDate?(reading.id, reading.name) }
    }

    @ViewBuilder
    private func details(_ selected: Quota?) -> some View {
        Rectangle().fill(colors.border).frame(height: 1).padding(.top, 12)
        if let q = selected {
            let live = reading.fresh(now) && q.active(now)
            let forecast = live ? q.projection(checked: reading.checkedAt, zone: look.wall.zone, forecast: Core.forecast) : nil
            Text("\(q.label)  ·  History").type(15, .semibold).foregroundColor(colors.ink).padding(.top, 14)
            if !q.history.isEmpty, let start = q.startAt, let end = q.resetAt {
                HistoryPlot(limit: q, forecast: forecast).frame(height: 112).padding(.top, 10)
                HStack {
                    Text(look.wall.short(start, now: now))
                    Spacer()
                    Text(look.wall.short(end, now: now))
                }
                .type(11).foregroundColor(colors.dim).padding(.top, 3)
                Text("Dashed line · even pace" + (forecast == nil ? "" : "     Shading · forecast"))
                    .type(12).foregroundColor(colors.dim).padding(.top, 8)
            }
            Text(guidance(q, live: live, forecast: forecast)).type(14, .semibold)
                .foregroundColor(forecast == nil ? colors.dim : colors.mint)
                .fixedSize(horizontal: false, vertical: true).padding(.top, 10)
            if live {
                ForEach([q.pace, q.budget].compactMap { $0 }, id: \.self) { line in
                    Text(line).type(13).foregroundColor(colors.dim).padding(.top, 5)
                }
            }
        }
        ForEach(reading.spend, id: \.label) { item in
            if !item.notable {
                Text("\(item.label)  ·  \(item.value)").type(14, .semibold).foregroundColor(colors.ink).padding(.top, 12)
            }
            ForEach(item.lines, id: \.self) { line in
                Text(line).type(13).foregroundColor(colors.dim).padding(.top, 5)
            }
        }
        if reading.limits.count > 1 {
            Text("Tap a quota above to view its history.").type(12).foregroundColor(colors.dim).padding(.top, 12)
        }
    }

    private func guidance(_ q: Quota, live: Bool, forecast: Projection?) -> String {
        if !live { return "Waiting for a fresh reading." }
        if q.reached { return "This limit is reached. Check again after the reset." }
        if q.startAt == nil || q.resetAt == nil { return "The provider hasn’t reported a full reset window." }
        return forecast?.text ?? "Learning your pace. The forecast appears after enough readings in this window."
    }
}

/// A plan's next date, or the invitation to set one.
struct DateLink: View {
    @Environment(\.palette) private var colors
    let event: PlanEvent?
    let name: String
    let edit: () -> Void

    var body: some View {
        Button(action: edit) {
            Text("\(event?.label ?? "Set date")  ›").type(13, .semibold)
                .foregroundColor((event?.days ?? 9) <= 3 ? colors.low : colors.mint)
                .multilineTextAlignment(.leading)
                .frame(minHeight: 44, alignment: .leading).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(name), \(event?.label ?? "Set subscription date")")
    }
}

/// One limit: what is left, when it resets and, once it is reached, the wait.
private struct QuotaRow: View {
    @Environment(\.palette) private var colors
    let quota: Quota
    let now: Int64
    let live: Bool

    var body: some View {
        let q = quota
        let reset = q.resetAt.map { remaining($0, now) }
        let window = q.startAt.flatMap { start in q.resetAt.map { (start, $0) } }
        let waiting = live && q.reached && (window.map { $0.0 < now && $0.1 > $0.0 } ?? false)
        let percent = waiting ? Int(Double(now - window!.0) * 100 / Double(window!.1 - window!.0)) : q.left
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline, spacing: 0) {
                Text(q.label).type(14).foregroundColor(colors.ink).frame(maxWidth: .infinity, alignment: .leading)
                if !q.active(now) {
                    Text("Awaiting update").type(13).foregroundColor(colors.dim).padding(.leading, 4)
                } else {
                    Text("\(q.percentText) left").type(14, .semibold).foregroundColor(live ? colors.shade(q.left) : colors.dim)
                        .monospacedDigit().padding(.leading, 6)
                    if let reset, reset.count <= 9 {
                        Text(reset).type(13).foregroundColor(colors.dim).monospacedDigit().padding(.leading, 11)
                    }
                }
            }
            if q.active(now) {
                PaceBar(percent: percent, fill: !live ? colors.dim : waiting ? colors.action : colors.meter(q.left),
                        tick: live && !waiting ? q.tick : nil, height: 6)
                    .padding(.top, 6)
                if let reset, reset.count > 9 || waiting {
                    let caption = [waiting ? "\(percent)% of window elapsed" : "", reset.count > 9 ? "Resets in \(reset)" : ""]
                    Text(caption.filter { !$0.isEmpty }.joined(separator: "  ·  ")).type(12).foregroundColor(colors.dim)
                        .padding(.top, 4)
                }
            }
        }
        .padding(.vertical, 4)
        .frame(minHeight: 48)
        .accessibilityElement(children: .combine)
    }
}

/// Recorded points and the range between recent and full-window usage rates.
private struct HistoryPlot: View {
    @Environment(\.palette) private var colors
    let limit: Quota
    let forecast: Projection?

    var body: some View {
        Canvas { context, size in
            guard let start = limit.startAt, let end = limit.resetAt, end > start, let last = limit.history.last else { return }
            let edge: CGFloat = 5
            func x(_ at: Int64) -> CGFloat { edge + (size.width - edge * 2) * CGFloat(at - start) / CGFloat(end - start) }
            func y(_ left: Double) -> CGFloat { edge + (size.height - edge * 2) * CGFloat(1 - left / 100) }
            for step in 0...4 {
                var grid = Path()
                grid.move(to: CGPoint(x: edge, y: y(Double(step) * 25)))
                grid.addLine(to: CGPoint(x: size.width - edge, y: y(Double(step) * 25)))
                context.stroke(grid, with: .color(colors.border), lineWidth: 1)
            }
            var even = Path()
            even.move(to: CGPoint(x: edge, y: edge))
            even.addLine(to: CGPoint(x: size.width - edge, y: size.height - edge))
            context.stroke(even, with: .color(colors.dim), style: StrokeStyle(lineWidth: 1, dash: [4, 4]))
            let current = CGPoint(x: x(last.at), y: y(Double(last.left)))
            if let forecast {
                var range = Path()
                range.move(to: current)
                range.addLine(to: CGPoint(x: x(forecast.first ?? end), y: y(forecast.low)))
                if forecast.first != nil, forecast.last == nil { range.addLine(to: CGPoint(x: x(end), y: y(0))) }
                range.addLine(to: CGPoint(x: x(forecast.last ?? end), y: y(forecast.high)))
                range.closeSubpath()
                let tint = forecast.first == nil ? colors.mint : colors.low
                context.fill(range, with: .color(tint.opacity(0.22)))
                context.stroke(range, with: .color(tint.opacity(0.82)), lineWidth: 1)
            }
            var line = Path()
            for (index, point) in limit.history.enumerated() {
                let spot = CGPoint(x: x(point.at), y: y(Double(point.left)))
                if index == 0 { line.move(to: spot) } else { line.addLine(to: spot) }
            }
            context.stroke(line, with: .color(colors.mint), style: StrokeStyle(lineWidth: 2, lineJoin: .round))
            let dot = edge * 0.85
            context.fill(Path(ellipseIn: CGRect(x: current.x - dot, y: current.y - dot, width: dot * 2, height: dot * 2)),
                         with: .color(colors.mint))
        }
        .accessibilityLabel("From \(limit.history.first?.left ?? limit.left)% to \(limit.left)% left across \(limit.history.count) readings")
    }
}

/// Higgsfield is a balance of credits, with no windows to wait for.
struct CreditCard: View {
    @Environment(\.palette) private var colors
    let balance: Higgsfield
    let look: Look
    var editDate: ((String, String) -> Void)? = nil

    var body: some View {
        let fresh = balance.fresh(look.now)
        let stamp = balance.checkedAt > 0
            ? (fresh ? "Checked " : "Saved ") + look.wall.short(balance.checkedAt, now: look.now) : nil
        let detail = [balance.plan, stamp].compactMap { $0 }.joined(separator: "  ·  ")
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Logo(higgsfieldId, 30)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Higgsfield").type(17, .semibold).foregroundColor(colors.ink)
                    if !detail.isEmpty { Text(detail).type(12).foregroundColor(colors.dim) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.leading, 10)
                if let value = balance.credits {
                    VStack(alignment: .trailing, spacing: 2) {
                        Text(creditAmount(value, locale: look.wall.locale)).type(21, .bold)
                            .foregroundColor(!fresh ? colors.dim : value == 0 ? colors.coral : colors.mint)
                            .monospacedDigit().lineLimit(1).minimumScaleFactor(0.6)
                        Text("credits left").type(12).foregroundColor(colors.dim)
                    }
                    .padding(.leading, 8)
                }
            }
            .frame(minHeight: 48)
            if let hint {
                Text(hint).type(13).foregroundColor(colors.dim).padding(.top, 8)
            }
            if let editDate {
                DateLink(event: look.plans(higgsfieldId), name: "Higgsfield") { editDate(higgsfieldId, "Higgsfield") }
            }
        }
        .padding(.horizontal, 15).padding(.vertical, 11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .card(colors, corner: 19)
    }

    private var hint: String? {
        switch balance.issue {
        case nil: return nil
        case "signed_out": return "Sign in to Higgsfield on your server."
        case "choose_workspace": return "Choose a Higgsfield workspace on your server."
        case "missing": return "Install the Higgsfield CLI on your server."
        case "pending": return "Waiting for the server to check your credits…"
        default: return "Couldn’t update your credit balance."
        }
    }
}
