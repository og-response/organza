// Uses the widgets page on the screen of a simulator as a person does: with fingers and the keyboard. What is there is
// read from pictures of the screen, which `PICTURES` names a folder for.

import XCTest

final class PhoneTests: XCTestCase {
    private var app: XCUIApplication!

    override func setUp() {
        continueAfterFailure = true
        XCUIDevice.shared.orientation = .portrait
        app = XCUIApplication(bundleIdentifier: "org.organza.phone")
        app.launch()
        XCTAssert(app.wait(for: .runningForeground, timeout: 60))
        sleep(2)
    }

    func testThePageIsUsedWithFingersAndTheKeyboard() throws {
        // The place of the page: under the clock, as far as the edge at the bottom.
        let first = try shot("1-page") { $0.ink(rows: 0.10..<0.95) > 5_000 }
        XCTAssertGreaterThan(first.ink(rows: 0.10..<0.95), 5_000, "the page is there")

        // The first field is empty. A tap brings the keyboard.
        point(100, 230).tap()
        XCTAssert(app.keyboards.element.waitForExistence(timeout: 20), "the field brings the keyboard")
        // The system may first show over the keys what they can do.
        let tutorial = app.buttons["Continue"]
        if tutorial.waitForExistence(timeout: 10) { tutorial.tap() }
        XCTAssert(tutorial.waitForNonExistence(timeout: 10))
        sleep(1)
        let empty = try shot("2-keyboard")
        for key in ["H", "i", "delete", "e", "y"] { press(key) }
        let typed = try shot("3-typed") { $0.differing(from: empty, rows: 0.24..<0.30) > 200 }
        XCTAssertGreaterThan(typed.differing(from: empty, rows: 0.24..<0.30), 200, "letters are typed")

        // A tap beside the field sends the keyboard away.
        point(330, 160).tap()
        XCTAssert(app.keyboards.element.waitForNonExistence(timeout: 10), "the keyboard goes")

        // A finger scrolls the list, and a page at rest stays as it is.
        let before = try shot("4-before") { $0.differing(from: typed, rows: 0.7..<0.95) > 5_000 }
        point(200, 760).press(forDuration: 0.05, thenDragTo: point(200, 700))
        let scrolled = try shot("5-scrolled") { $0.differing(from: before, rows: 0.7..<0.95) > 300 }
        XCTAssertGreaterThan(scrolled.differing(from: before, rows: 0.7..<0.95), 300, "a finger scrolls")
        var (last, rests) = (scrolled, false)
        let still = try shot("6-still") {
            rests = $0.differing(from: last, rows: 0.10..<0.95) == 0
            last = $0
            return rests
        }
        XCTAssert(rests, "a page at rest stays as it is")

        // The other way up, and away and back.
        XCUIDevice.shared.orientation = .landscapeLeft
        let wide = try shot("7-wide") { $0.width > $0.height && $0.ink(rows: 0.05..<0.95) > 5_000 }
        XCTAssertGreaterThan(wide.width, wide.height)
        XCTAssertGreaterThan(wide.ink(rows: 0.05..<0.95), 5_000, "the page is there")
        XCUIDevice.shared.orientation = .portrait
        sleep(3)
        XCUIDevice.shared.press(.home)
        sleep(3)
        app.activate()
        let back = try shot("8-back") { $0.differing(from: still, rows: 0.10..<0.95) < 500 }
        XCTAssertLessThan(back.differing(from: still, rows: 0.10..<0.95), 500, "the page is there again")
    }

    /// What the system tells VoiceOver, and also a test, of the page.
    func testAScreenReaderFindsThePage() throws {
        let save = app.buttons["Save"]
        XCTAssert(save.waitForExistence(timeout: 20), "there is a button")
        XCTAssert(app.staticTexts["Buttons"].exists, "there is a text")
        XCTAssert(app.staticTexts["Row 1"].exists, "there is a row of the list")
        let any = app.descendants(matching: .any)
        for value in ["0%", "40%", "100%"] {
            XCTAssertEqual(any.matching(NSPredicate(format: "value == %@", value)).count, 1, "a slider is at \(value)")
        }
        XCTAssert(any["Name"].exists, "a field has its name")
        XCTAssertEqual(any.matching(NSPredicate(format: "value == 'Ada Lovelace'")).count, 1, "and its text")

        let letters = any["Newsletter"]
        XCTAssertEqual(letters.value as? String, "0")
        // It taps the middle of where the element is.
        letters.tap()
        sleep(1)
        XCTAssertEqual(letters.value as? String, "1", "it is on now")

        let picture = try shot("9-reader")
        let scale = CGFloat(picture.width) / app.frame.width
        let (x, y) = (Int((save.frame.minX + 6) * scale), Int(save.frame.midY * scale))
        XCTAssert(picture.at(x, y).allSatisfy { $0 < 70 }, "the element is where the dark button is: \(save.frame)")

        any["Name"].tap()
        XCTAssert(app.keyboards.element.waitForExistence(timeout: 20), "a tap on the element of the field reaches it")
    }

    /// Presses a key of the keyboard, which shows small letters or large ones.
    private func press(_ key: String) {
        let shown = [key, key.lowercased(), key.uppercased()].map { app.keyboards.keys[$0] }.first { $0.exists }
        XCTAssertNotNil(shown, "the keyboard has \(key)")
        shown?.tap()
    }

    /// A place on the screen, in points from the top left corner.
    private func point(_ x: CGFloat, _ y: CGFloat) -> XCUICoordinate {
        app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x, dy: y))
    }

    /// A picture of the screen once it is as `there` says, or the last one of half a minute. A busy simulator takes long to
    /// show a frame, and to move a page to its place when the phone turns or the app comes back.
    private func shot(_ name: String, there: (Picture) -> Bool) throws -> Picture {
        let end = Date(timeIntervalSinceNow: 30)
        while true {
            sleep(1)
            let picture = try shot(name)
            if there(picture) || Date() > end { return picture }
        }
    }

    private func shot(_ name: String) throws -> Picture {
        let png = XCUIScreen.main.screenshot().pngRepresentation
        if let folder = ProcessInfo.processInfo.environment["PICTURES"] {
            try png.write(to: URL(filePath: folder).appending(path: name + ".png"))
        }
        return try Picture(XCTUnwrap(UIImage(data: png)))
    }
}

/// The pixels of the screen, four bytes each.
private struct Picture {
    let width: Int
    let height: Int
    private var bytes: [UInt8]

    init(_ image: UIImage) throws {
        // What the picture says of its own way up is drawn, not read.
        let size = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        (width, height) = (Int(size.width), Int(size.height))
        bytes = [UInt8](repeating: 0, count: width * height * 4)
        let space = CGColorSpaceCreateDeviceRGB()
        let (width, height) = (width, height)
        try bytes.withUnsafeMutableBytes { bytes in
            let context = try XCTUnwrap(CGContext(data: bytes.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4, space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
            context.translateBy(x: 0, y: size.height)
            context.scaleBy(x: 1, y: -1)
            UIGraphicsPushContext(context)
            image.draw(in: CGRect(origin: .zero, size: size))
            UIGraphicsPopContext()
        }
    }

    func at(_ x: Int, _ y: Int) -> [UInt8] {
        Array(bytes[(y * width + x) * 4 ..< (y * width + x) * 4 + 3])
    }

    /// The pixels in some rows, as parts of the height, for which `counts` says so.
    private func count(_ rows: Range<Double>, _ counts: (Int) -> Bool) -> Int {
        let range = Int(rows.lowerBound * Double(height)) * width ..< Int(rows.upperBound * Double(height)) * width
        return range.reduce(0) { $0 + (counts($1 * 4) ? 1 : 0) }
    }

    /// The pixels that are not of the colour at the left edge in the middle, which is the page's.
    func ink(rows: Range<Double>) -> Int {
        let page = height / 2 * width * 4
        return count(rows) { at in (0..<3).contains { abs(Int(bytes[at + $0]) - Int(bytes[page + $0])) > 40 } }
    }

    func differing(from other: Picture, rows: Range<Double>) -> Int {
        guard (other.width, other.height) == (width, height) else { return .max }
        return count(rows) { at in (0..<3).contains { abs(Int(bytes[at + $0]) - Int(other.bytes[at + $0])) > 24 } }
    }
}
