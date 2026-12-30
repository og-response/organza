// What `live.py` needs of macOS: where the windows of a program are, and the events of a mouse and a keyboard.
import AppKit

let words = Array(CommandLine.arguments.dropFirst())
func number(_ at: Int) -> Double { at < words.count ? Double(words[at]) ?? 0 : 0 }
func send(_ event: CGEvent?) {
    event?.post(tap: .cghidEventTap)
    usleep(20_000)
}
func mouse(_ type: CGEventType, _ at: CGPoint, _ button: CGMouseButton, _ count: Int = 1) {
    let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: at, mouseButton: button)
    event?.setIntegerValueField(.mouseEventClickState, value: Int64(count))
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
    print(AXIsProcessTrusted(), CGPreflightScreenCaptureAccess())
case "front":
    print(NSRunningApplication(processIdentifier: Int32(number(1)))?.activate(options: .activateAllWindows) ?? false)
case "move":
    mouse(.mouseMoved, CGPoint(x: number(1), y: number(2)), .left)
case "click":
    let (at, count, isRight) = (CGPoint(x: number(1), y: number(2)), Int(number(3)), words.last == "right")
    mouse(.mouseMoved, at, .left)
    for turn in 1...max(count, 1) {
        mouse(isRight ? .rightMouseDown : .leftMouseDown, at, isRight ? .right : .left, turn)
        mouse(isRight ? .rightMouseUp : .leftMouseUp, at, isRight ? .right : .left, turn)
    }
case "drag":
    let (from, to) = (CGPoint(x: number(1), y: number(2)), CGPoint(x: number(3), y: number(4)))
    mouse(.mouseMoved, from, .left)
    mouse(.leftMouseDown, from, .left)
    for step in 1...20 {
        let part = Double(step) / 20
        mouse(.leftMouseDragged, CGPoint(x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part), .left)
    }
    mouse(.leftMouseUp, to, .left)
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
            event?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
            send(event)
        }
    }
default:
    exit(2)
}
