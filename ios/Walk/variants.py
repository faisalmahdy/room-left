"""Changes the app's source into one of a few trial builds, for `run.sh`'s
comparison of how busy the Devices tab keeps the app. `git checkout` undoes it.

    variants.py <name> <ios folder>     variants.py --list
"""
import pathlib
import sys

TIMELINE = """            TimelineView(.explicit([received, expiry])) { context in
                card(live: context.date < expiry)
            }
"""
BAR = "            ProgressView(value: fraction).tint(meterColor).accessibilityHidden(true)\n"
GROUND = """            .scrollContentBackground(.hidden)
            .background(colors.night.ignoresSafeArea())
"""
MINUTE = "        TimelineView(.everyMinute) { _ in\n"
STATE = "    let isHub: Bool\n\n    var body: some View {\n        if let sample = device.sample, device.isLive"

no_timeline = ("RoomLeft/DevicesScreen.swift", TIMELINE, "            card(live: expiry > received)\n")
no_bar = ("RoomLeft/DevicesScreen.swift", BAR,
          "            Capsule().fill(meterColor).frame(height: 4).accessibilityHidden(true)\n")
plain_list = ("RoomLeft/DevicesScreen.swift", GROUND, "")
no_minute = ("RoomLeft/RoomLeftApp.swift", MINUTE, "        Group {\n")

VARIANTS = {
    "as-is": [],
    "no-timeline": [no_timeline],
    "no-bar": [no_bar],
    "plain-list": [plain_list],
    "no-minute": [no_minute],
    "bare": [no_timeline, no_bar, plain_list],
    "timer": [
        ("RoomLeft/DevicesScreen.swift", STATE,
         "    let isHub: Bool\n    @State private var expired: Date?\n\n    var body: some View {\n"
         "        if let sample = device.sample, device.isLive"),
        ("RoomLeft/DevicesScreen.swift", TIMELINE, """            card(live: expired != received)
                .task(id: received) {
                    let wait = expiry.timeIntervalSinceNow
                    if wait > 0 {
                        try? await Task.sleep(until: .now + .seconds(wait), clock: .continuous)
                    }
                    if !Task.isCancelled { expired = received }
                }
"""),
    ],
}


def main():
    if sys.argv[1] == "--list":
        print(" ".join(VARIANTS))
        return
    name, ios = sys.argv[1], pathlib.Path(sys.argv[2])
    for file, old, new in VARIANTS[name]:
        path = ios / file
        text = path.read_text()
        if text.count(old) != 1:
            sys.exit("error: " + name + " no longer fits " + file)
        path.write_text(text.replace(old, new))


main()
