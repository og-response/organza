// What `live.py` needs of macOS: where the windows of a program are, and the events of a mouse and a keyboard.
import AppKit

let words = Array(CommandLine.arguments.dropFirst())
func part(_ of: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(of, name as CFString, &value) == .success ? value : nil
}
func number(_ at: Int) -> Double { at < words.count ? Double(words[at]) ?? 0 : 0 }
func send(_ event: CGEvent?) {
    event?.post(tap: .cghidEventTap)
    usleep(20_000)
}
func mouse(_ type: CGEventType, _ at: CGPoint, _ button: CGMouseButton, _ count: Int = 1, _ held: Double = 0) {
    let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)
    event?.setIntegerValueField(.mouseEventClickState, value: Int64(count))
    event?.flags = CGEventFlags(rawValue: UInt64(held))
    send(event)
}

switch words.first {
case "windows":
    // Each window from the front to the back: its number, its place, the height of its title bar and its title.
    let content = NSRect(x: 0, y: 0, width: 400, height: 300)
    let bar = NSWindow.frameRect(forContentRect: content, styleMask: [.titled, .closable, .resizable]).height - 300
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
    for window in all as? [[String: Any]] ?? [] {
        guard let pid = window[kCGWindowOwnerPID as String] as? Int, words.dropFirst().contains(String(pid)),
            window[kCGWindowLayer as String] as? Int == 0,
            let bounds = window[kCGWindowBounds as String] as? NSDictionary, let at = CGRect(dictionaryRepresentation: bounds)
        else { continue }
        let title = window[kCGWindowName as String] as? String ?? ""
        let id = window[kCGWindowNumber as String] as? Int ?? 0
        print("\(id)\t\(at.minX)\t\(at.minY)\t\(at.width)\t\(at.height)\t\(bar)\t\(title)")
    }
case "trusted":
    let reduces = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    print(AXIsProcessTrusted(), CGPreflightScreenCaptureAccess(), reduces)
case "front":
    // As the Dock does it: a program that is not in front itself may not activate another one.
    let app = AXUIElementCreateApplication(Int32(number(1)))
    AXUIElementSetAttributeValue(app, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
case "active":
    print(NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0)
case "move":
    mouse(.mouseMoved, CGPoint(x: number(1), y: number(2)), .left)
case "click":
    let (at, count, isRight) = (CGPoint(x: number(1), y: number(2)), Int(number(3)), words[4] == "right")
    mouse(.mouseMoved, at, .left)
    for turn in 1...max(count, 1) {
        mouse(isRight ? .rightMouseDown : .leftMouseDown, at, isRight ? .right : .left, turn, number(5))
        mouse(isRight ? .rightMouseUp : .leftMouseUp, at, isRight ? .right : .left, turn, number(5))
    }
case "drag":
    let (from, to) = (CGPoint(x: number(1), y: number(2)), CGPoint(x: number(3), y: number(4)))
    mouse(.mouseMoved, from, .left)
    mouse(.leftMouseDown, from, .left)
    for step in 1...20 {
        let part = Double(step) / 20
        mouse(.leftMouseDragged, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part), .left)
    }
case "drop":
    mouse(.leftMouseUp, CGPoint(x: number(1), y: number(2)), .left)
case "bar":
    // The box of an item of the menu bar, by the titles on the way to it, and its mark.
    guard var at = part(AXUIElementCreateApplication(Int32(number(1))), "AXMenuBar") else { exit(3) }
    for title in words.dropFirst(2) {
        var items = part(at as! AXUIElement, "AXChildren") as? [AXUIElement] ?? []
        if items.count == 1, part(items[0], "AXRole") as? String == "AXMenu" {
            items = part(items[0], "AXChildren") as? [AXUIElement] ?? []
        }
        let titles = items.map { part($0, "AXTitle") as? String ?? "" }
        guard let found = titles.firstIndex(of: title) else {
            FileHandle.standardError.write("no \(title) in \(titles)".data(using: .utf8)!)
            exit(4)
        }
        at = items[found]
    }
    var (place, size) = (CGPoint.zero, CGSize.zero)
    if let value = part(at as! AXUIElement, "AXPosition") { AXValueGetValue(value as! AXValue, .cgPoint, &place) }
    if let value = part(at as! AXUIElement, "AXSize") { AXValueGetValue(value as! AXValue, .cgSize, &size) }
    let mark = part(at as! AXUIElement, "AXMenuItemMarkChar") as? String ?? ""
    print("\(place.x)\t\(place.y)\t\(size.width)\t\(size.height)\t\(mark)")
case "scroll":
    // Down and to the right are positive for the caller, and negative here.
    for _ in 0..<10 {
        send(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: Int32(-number(2) / 10),
            wheel2: Int32(-number(1) / 10), wheel3: 0))
    }
case "key":
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(number(1)), keyDown: down)
        event?.flags = CGEventFlags(rawValue: UInt64(number(2)))
        send(event)
    }
case "type":
    for letter in words[1] {
        let units = Array(String(letter).utf16)
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)
            // Else the system may count the Command of an earlier key as held.
            event?.flags = []
            event?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
            send(event)
        }
    }
default:
    exit(2)
}
