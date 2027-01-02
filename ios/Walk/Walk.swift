import XCTest

/// Uses Room Left on a simulator the way a person would, and keeps a picture
/// of every screen on the way. `run.sh` starts it and collects the pictures.
final class Walk: XCTestCase {
    private static var taken = 0
    private let given = ProcessInfo.processInfo.environment

    @MainActor private var app: XCUIApplication { XCUIApplication(bundleIdentifier: "org.example.RoomLeftCapacity") }

    // MARK: Pictures

    @MainActor
    private func picture() -> Data {
        // Let a tap's animation and the scroll bar settle first.
        Thread.sleep(forTimeInterval: 0.9)
        return XCUIScreen.main.screenshot().pngRepresentation
    }

    @MainActor
    private func keep(_ png: Data, _ name: String) {
        Walk.taken += 1
        let title = String(format: "%02d-", Walk.taken) + name
        if let folder = given["SHOTS"] {
            let file = URL(fileURLWithPath: folder, isDirectory: true).appendingPathComponent(title + ".png")
            do {
                try FileManager.default.createDirectory(at: file.deletingLastPathComponent(),
                                                        withIntermediateDirectories: true)
                try png.write(to: file)
            } catch {
                print("Could not save \(title): \(error)")
            }
        }
        let attachment = XCTAttachment(data: png, uniformTypeIdentifier: "public.png")
        attachment.name = title
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    @MainActor
    @discardableResult
    private func shot(_ name: String) -> Data {
        let png = picture()
        keep(png, name)
        return png
    }

    /// One picture, then one for each further screenful until the page stops moving.
    @MainActor
    private func page(_ name: String, most: Int = 6) {
        var last = shot(name)
        var part = 2
        while part <= most {
            drag(from: 0.78, to: 0.3)
            let next = picture()
            if next == last { break }
            keep(next, "\(name)-\(part)")
            last = next
            part += 1
        }
    }

    // MARK: Hands

    @MainActor
    private func drag(from: CGFloat, to: CGFloat) {
        let start = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: from))
        let end = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: to))
        start.press(forDuration: 0.05, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.4)
    }

    @MainActor
    private func begin(dark: Bool = false) {
        continueAfterFailure = true
        app.terminate()
        XCUIDevice.shared.orientation = .portrait
        XCUIDevice.shared.appearance = dark ? .dark : .light
        app.launch()
    }

    @MainActor
    private func tab(_ name: String) {
        let inBar = app.tabBars.buttons[name]
        let button = inBar.waitForExistence(timeout: 5) ? inBar : app.buttons[name].firstMatch
        guard button.waitForExistence(timeout: 5) else { return XCTFail("There is no \(name) tab") }
        button.tap()
    }

    @MainActor
    private func button(startingWith text: String) -> XCUIElement {
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", text)).firstMatch
    }

    @MainActor
    private func button(containing text: String) -> XCUIElement {
        app.buttons.matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
    }

    @MainActor
    private func words(_ text: String) -> XCUIElement {
        app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
    }

    @MainActor
    @discardableResult
    private func press(_ element: XCUIElement, _ what: String, wait: TimeInterval = 10) -> Bool {
        guard element.waitForExistence(timeout: wait) else {
            XCTFail("Could not find \(what)")
            shot("missing-" + what.lowercased().replacingOccurrences(of: " ", with: "-"))
            return false
        }
        element.tap()
        return true
    }

    @MainActor
    private func flip(_ label: String) {
        let toggle = app.switches[label].firstMatch
        guard toggle.waitForExistence(timeout: 5) else { return XCTFail("There is no \(label) switch") }
        let inner = toggle.switches.firstMatch
        if inner.exists {
            inner.tap()
        } else {
            toggle.coordinate(withNormalizedOffset: CGVector(dx: 0.93, dy: 0.5)).tap()
        }
    }

    @MainActor
    private func explore() {
        press(app.buttons["Explore sample readings"], "Explore sample readings", wait: 30)
        XCTAssertTrue(app.buttons["Refresh"].waitForExistence(timeout: 15), "The sample readings did not open")
    }

    // MARK: Walks

    /// Everything a person can see before connecting a server.
    @MainActor
    func testSample() {
        begin()
        XCTAssertTrue(app.buttons["Explore sample readings"].waitForExistence(timeout: 30), "No welcome screen")
        shot("welcome")
        explore()
        page("sample-glance")
        for place in ["Limits", "Devices", "Dates", "Settings"] {
            tab(place)
            page("sample-" + place.lowercased())
        }

        // An account opened in place, and the app held sideways.
        begin()
        explore()
        if press(button(startingWith: "Claude"), "Claude row") { page("sample-glance-claude-open", most: 3) }
        begin()
        explore()
        XCUIDevice.shared.orientation = .landscapeLeft
        shot("sample-glance-sideways")
        tab("Limits")
        shot("sample-limits-sideways")
        XCUIDevice.shared.orientation = .portrait

        begin(dark: true)
        shot("dark-welcome")
        explore()
        page("dark-sample-glance", most: 4)
        tab("Limits")
        page("dark-sample-limits", most: 4)
        for place in ["Devices", "Dates", "Settings"] {
            tab(place)
            shot("dark-sample-" + place.lowercased())
        }

        // Leaving the sample: the tabs as they are with no server.
        press(button(startingWith: "Sample readings"), "Exit preview")
        shot("dark-settings-no-server")
        XCUIDevice.shared.appearance = .light
        shot("settings-no-server")
        flip("Claude weekly limit")
        shot("settings-weekly-off")
        flip("Claude weekly limit")
        for place in ["Limits", "Devices", "Dates", "Glance"] {
            tab(place)
            shot("no-server-" + place.lowercased())
        }
        app.terminate()
    }

    /// The same screens with the system's text size turned up, which `run.sh` does.
    @MainActor
    func testLargeText() {
        let size = given["TEXT"] ?? "large"
        begin()
        XCTAssertTrue(app.buttons["Explore sample readings"].waitForExistence(timeout: 30), "No welcome screen")
        shot("text-\(size)-welcome")
        explore()
        page("text-\(size)-glance", most: 5)
        tab("Limits")
        page("text-\(size)-limits", most: 4)
        for place in ["Devices", "Dates", "Settings"] {
            tab(place)
            shot("text-\(size)-" + place.lowercased())
        }
        app.terminate()
    }

    /// From the welcome screen to the first readings of the stand-in server.
    @MainActor
    private func connect(_ host: String, pictures: Bool) {
        begin()
        press(app.buttons["Connect server"], "Connect server", wait: 30)
        let field = app.textFields.firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 10), "The server sheet did not open")
        if pictures { shot("server-sheet") }
        field.tap()
        Thread.sleep(forTimeInterval: 1)
        field.typeText(host)
        if pictures { shot("server-sheet-filled") }
        let bar = app.navigationBars.buttons["Connect"]
        press(bar.exists ? bar : app.buttons["Connect"].firstMatch, "Connect")

        // iOS may ask about the local network before the first request.
        let board = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        if board.alerts.firstMatch.waitForExistence(timeout: 3) {
            shot("system-question")
            for answer in ["Allow", "OK"] where board.alerts.buttons[answer].exists {
                board.alerts.buttons[answer].tap()
                break
            }
        }
        if pictures { shot("live-just-connected") }
        let synced = button(startingWith: "Codex 1").waitForExistence(timeout: 60)
        XCTAssertTrue(synced, "The first sync showed no accounts")
    }

    /// Connect to the stand-in server, sync, set a date, lose the server and leave it.
    @MainActor
    func testLive() throws {
        guard let host = given["HOST"], !host.isEmpty else { throw XCTSkip("No stand-in server to connect to") }
        connect(host, pictures: true)
        page("live-glance")
        tab("Limits")
        page("live-limits", most: 12)
        tab("Dates")
        page("live-dates")

        // Set a date for a plan that has none.
        begin()
        tab("Dates")
        if press(button(containing: "Set date"), "a plan without a date") {
            XCTAssertTrue(app.buttons["Save"].waitForExistence(timeout: 10), "The date sheet did not open")
            shot("live-date-sheet")
            drag(from: 0.78, to: 0.3)
            shot("live-date-sheet-2")
            press(app.buttons["Save"].firstMatch, "Save")
            shot("live-dates-after-save")
        }
        tab("Settings")
        page("live-settings", most: 2)
        flip("Auto-refresh subscriptions")
        shot("live-settings-auto-refresh")
        if press(button(startingWith: "box"), "the server's entry") {
            XCTAssertTrue(app.textFields.firstMatch.waitForExistence(timeout: 10), "The server sheet did not open")
            shot("live-server-sheet")
            press(app.buttons["Cancel"].firstMatch, "Cancel")
        }

        // One account opened in place on the home screen.
        begin()
        if press(button(startingWith: "Codex 1"), "Codex 1 row", wait: 30) { page("live-glance-codex-open", most: 3) }

        // The server goes away: the saved readings stay, with the reason on top.
        begin()
        if let flag = given["OFFLINE"], FileManager.default.createFile(atPath: flag, contents: nil) {
            press(app.buttons["Refresh"], "Refresh", wait: 30)
            XCTAssertTrue(words("Server unavailable").waitForExistence(timeout: 30), "No notice while the server is away")
            shot("offline-glance")
            tab("Limits")
            shot("offline-limits")
            try? FileManager.default.removeItem(atPath: flag)
            press(app.buttons["Sync now"], "Sync now")
            XCTAssertTrue(words("Synced").waitForExistence(timeout: 30), "The app did not recover when the server came back")
            shot("back-online-limits")
        } else {
            XCTFail("Could not take the stand-in server away")
        }

        begin(dark: true)
        XCTAssertTrue(button(startingWith: "Codex 1").waitForExistence(timeout: 30), "Saved readings were not shown")
        page("dark-live-glance", most: 4)
        tab("Limits")
        page("dark-live-limits", most: 5)
        for place in ["Dates", "Settings"] {
            tab(place)
            shot("dark-live-" + place.lowercased())
        }

        // Leave the server: the readings go with it.
        if press(button(startingWith: "box"), "the server's entry") {
            press(app.buttons["Disconnect and clear readings"], "Disconnect and clear readings")
            shot("dark-disconnect-question")
            press(app.alerts.buttons["Disconnect"].firstMatch, "Disconnect")
            tab("Glance")
            XCTAssertTrue(app.buttons["Explore sample readings"].waitForExistence(timeout: 15),
                          "The welcome screen did not return")
            shot("dark-after-disconnect")
        }
        XCUIDevice.shared.appearance = .light
        app.terminate()
    }

    /// The Devices tab with the server's machines on it, then without the server.
    @MainActor
    func testLiveDevices() throws {
        guard let host = given["HOST"], !host.isEmpty else { throw XCTSkip("No stand-in server to connect to") }
        connect(host, pictures: false)
        tab("Devices")
        shot("live-devices")
        // Long enough for one machine's reading to go stale and for two more polls.
        Thread.sleep(forTimeInterval: 30)
        shot("live-devices-half-a-minute-later")
        page("live-devices-scrolled", most: 5)
        if let flag = given["OFFLINE"], FileManager.default.createFile(atPath: flag, contents: nil) {
            Thread.sleep(forTimeInterval: 16)
            shot("offline-devices")
            try? FileManager.default.removeItem(atPath: flag)
        }
        XCUIDevice.shared.appearance = .dark
        Thread.sleep(forTimeInterval: 14)
        shot("dark-live-devices")
        XCUIDevice.shared.appearance = .light
        app.terminate()
    }
}
