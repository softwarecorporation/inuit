import XCTest

final class AccessibilityTests: XCTestCase {
    @MainActor
    func testPairing() throws {
        try audit("Pairing", title: "Tea and dessert", fields: ["Tea", "Dessert"], buttons: [
            "Pair Add to the menu",
            "Cancel Discard this pairing",
        ])
    }

    @MainActor
    func testCompanion() throws {
        try audit("Companion", title: "Atlas", buttons: [
            "Lake trail day_hike",
            "Ridge map day_hike",
            "Read the trail guide open_url",
            "Save the route marker copy",
            "Where is the next hut? trail_tip",
        ], sections: ["Activity log"])
    }

    @MainActor
    private func audit(_ screen: String, title: String, fields: [String] = [], buttons: [String], sections: [String] = []) throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launch()

        // The segmented picker exists only when the host shows one screen at a time.
        let segment = app.segmentedControls.buttons[screen]
        XCTAssertTrue(segment.waitForExistence(timeout: 10), "Expected the narrow host layout")
        segment.tap()

        let heading = app.staticTexts.matching(NSPredicate(format: "label == %@", title))
        XCTAssertTrue(heading.firstMatch.waitForExistence(timeout: 10), "Missing \(title)")
        XCTAssertEqual(heading.count, 1, title)
        for section in sections {
            XCTAssertEqual(app.staticTexts.matching(NSPredicate(format: "label == %@", section)).count, 1, section)
        }
        for label in fields {
            let matches = app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", label))
            XCTAssertEqual(matches.count, 1, label)
        }
        let matches = app.buttons.matching(NSPredicate(format: "label IN %@", buttons as NSArray))
        XCTAssertEqual(matches.allElementsBoundByIndex.map(\.label), buttons)
        let capture = XCTAttachment(screenshot: app.screenshot())
        capture.name = screen
        capture.lifetime = .keepAlways
        add(capture)
        try app.performAccessibilityAudit()
    }
}
