// Drives panel_test against a TextEdit document this script creates, and prints one PASS or FAIL per check.
//   swiftc -O test/driver.swift -o <temp folder>/driver
//   <driver> <panel_test binary> <kind> <software|femtovg> <keys|reopen|cycles|fullscreen|memory>
// Needs Accessibility permission for the terminal that runs it. It takes over the keyboard for a few
// seconds, only on an unlocked Mac after 20 seconds without input. If a person touches the keyboard or
// mouse, or the screen locks, it prints ABORT: treat that run as not run, neither a pass nor a fail.
import AppKit

setvbuf(stdout, nil, _IOLBF, 0)
let args = CommandLine.arguments
guard args.count == 5, ["keys", "reopen", "cycles", "fullscreen", "memory"].contains(args[4]) else {
    print("usage: driver <binary> <kind> <renderer> <keys|reopen|cycles|fullscreen|memory>"); exit(2)
}
let (binary, kind, renderer, mode) = (args[1], args[2], args[3], args[4])
let original = "alpha bravo charlie delta"
let selected = "bravo"
var failures = 0

func nowUs() -> UInt64 { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000 }
func pause(_ ms: UInt32) { usleep(ms * 1000) }
func locked() -> Bool {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    return session == nil || session?["CGSSessionScreenIsLocked"] as? Bool == true || CGDisplayIsAsleep(CGMainDisplayID()) != 0
}
func check(_ name: String, _ ok: Bool, _ detail: String) {
    if locked() { stop("the screen locked") }
    if !ok { failures += 1 }
    print("\(ok ? "PASS" : "FAIL") \(name): \(detail)")
}
@discardableResult func until(_ ms: Int, _ test: () -> Bool) -> Bool {
    let end = nowUs() + UInt64(ms) * 1000
    while nowUs() < end { if test() { return true }; usleep(500) }
    return test()
}
func stop(_ why: String) -> Never { print("ABORT \(why)"); cleanUp(); exit(3) }

// MARK: the panel app

let app = Process()
let toApp = Pipe(), fromApp = Pipe()
var log: [String] = []
let lock = NSLock()
var pending = Data()
app.executableURL = URL(fileURLWithPath: binary)
app.arguments = [kind]
app.environment = ProcessInfo.processInfo.environment.merging(["SLINT_BACKEND": "winit-\(renderer)"]) { $1 }
app.standardInput = toApp
app.standardOutput = fromApp
fromApp.fileHandleForReading.readabilityHandler = { handle in
    lock.lock(); defer { lock.unlock() }
    pending.append(handle.availableData)
    while let end = pending.firstIndex(of: 10) {
        log.append(String(decoding: pending[pending.startIndex..<end], as: UTF8.self))
        pending.removeSubrange(pending.startIndex...end)
    }
}
func lines() -> [String] { lock.lock(); defer { lock.unlock() }; return log }
func tell(_ command: String) { toApp.fileHandleForWriting.write(Data((command + "\n").utf8)) }
func ask() -> String {
    let count = lines().count
    tell("state")
    until(1000) { lines().dropFirst(count).contains { $0.contains(" state ") } }
    return lines().dropFirst(count).last { $0.contains(" state ") } ?? "no answer"
}
/// The value of one `name=value` in a `state` line.
func value(_ name: String, in state: String) -> String {
    state.split(separator: " ").first { $0.hasPrefix(name + "=") }.map { String($0.dropFirst(name.count + 1)) } ?? "missing"
}
/// Whether the style mask has the non-activating bit, and which renderer Slint is really using.
func checkState(_ step: String) {
    let state = ask()
    print("INFO \(state)")
    let mask = Int(value("mask", in: state).dropFirst(2), radix: 16) ?? 0
    let bit = Int(NSWindow.StyleMask.nonactivatingPanel.rawValue)
    check("\(step) window has the non-activating style", mask & bit != 0, "mask=\(value("mask", in: state))")
    check("\(step) Slint uses the renderer asked for", value("renderer", in: state) == renderer, value("renderer", in: state))
}
func keysSeen(since count: Int) -> [String] {
    lines().dropFirst(count).compactMap { line in line.range(of: " key ").map { String(line[$0.upperBound...]) } }
}
/// The panel's bounds, when the window server has it on screen.
func panelOnScreen() -> CGRect? {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    guard let mine = all.first(where: { $0[kCGWindowOwnerPID as String] as? Int32 == app.processIdentifier }),
          let bounds = mine[kCGWindowBounds as String] else { return nil }
    return CGRect(dictionaryRepresentation: bounds as! CFDictionary)
}

// MARK: the TextEdit document

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}
func find(_ role: String, in element: AXUIElement, depth: Int = 0) -> AXUIElement? {
    if attribute(element, kAXRoleAttribute) as? String == role { return element }
    guard depth < 6 else { return nil }
    for child in attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
        if let hit = find(role, in: child, depth: depth + 1) { return hit }
    }
    return nil
}
let document = "panel-test-\(ProcessInfo.processInfo.processIdentifier).txt"
let folder = FileManager.default.temporaryDirectory.appendingPathComponent("panel-test-\(UUID().uuidString)")
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
let file = folder.appendingPathComponent(document)
try original.write(to: file, atomically: true, encoding: .utf8)

var textEdit: NSRunningApplication!
var window: AXUIElement!
var textArea: AXUIElement!
func front() -> pid_t {
    // NSWorkspace only updates its answer while the run loop turns.
    RunLoop.main.run(until: Date().addingTimeInterval(0.005))
    return NSWorkspace.shared.frontmostApplication?.processIdentifier ?? -1
}
func text() -> String { attribute(textArea, kAXValueAttribute) as? String ?? "unreadable" }
func selection() -> String { attribute(textArea, kAXSelectedTextAttribute) as? String ?? "unreadable" }
func resetText() {
    AXUIElementSetAttributeValue(textArea, kAXValueAttribute as CFString, original as CFString)
    var range = CFRange(location: 6, length: 5)
    AXUIElementSetAttributeValue(textArea, kAXSelectedTextRangeAttribute as CFString, AXValueCreate(.cfRange, &range)!)
    until(1000) { selection() == selected }
}
/// The front app must be TextEdit with this script's document in front, or the panel app.
func safeToType() -> Bool {
    if front() == app.processIdentifier { return true }
    guard front() == textEdit.processIdentifier,
          let focused = attribute(AXUIElementCreateApplication(front()), kAXFocusedWindowAttribute) else { return false }
    return CFEqual(focused, window)
}
func openDocument() {
    let config = NSWorkspace.OpenConfiguration()
    config.activates = true
    let done = DispatchSemaphore(value: 0)
    let editor = URL(fileURLWithPath: "/System/Applications/TextEdit.app")
    NSWorkspace.shared.open([file], withApplicationAt: editor, configuration: config) { running, error in
        textEdit = running
        if let error { print("open: \(error)") }
        done.signal()
    }
    done.wait()
    guard textEdit != nil else { stop("TextEdit did not open") }
    let element = AXUIElementCreateApplication(textEdit.processIdentifier)
    let found = until(8000) {
        for candidate in attribute(element, kAXWindowsAttribute) as? [AXUIElement] ?? []
        where (attribute(candidate, kAXTitleAttribute) as? String ?? "").hasPrefix("panel-test-\(ProcessInfo.processInfo.processIdentifier)") {
            window = candidate
            textArea = find(kAXTextAreaRole, in: candidate)
        }
        return textArea != nil
    }
    guard found else { stop("the document window did not appear") }
    until(3000) { safeToType() }
}
func cleanUp() {
    if app.isRunning { app.terminate() }
    // Close only this script's window. TextEdit saves the document in the temp folder by itself.
    if let window, let button = attribute(window, kAXCloseButtonAttribute) {
        AXUIElementPerformAction(button as! AXUIElement, kAXPressAction as CFString)
    }
}

// MARK: simulated input

/// Seconds since a person last used the keyboard or mouse. Input this script posts to the session does not count.
func personIdle() -> Double {
    [CGEventType.keyDown, .mouseMoved, .leftMouseDown, .rightMouseDown, .scrollWheel, .flagsChanged]
        .map { CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: $0) }.min()!
}
var burstStart = 0.0
var awake: Process?
func waitForQuiet() {
    let limit = Date().addingTimeInterval(8 * 3600)
    while locked() || hidIdle() < 20 || personIdle() < 20 {
        if Date() > limit { stop("the Mac was locked or in use for 8 hours") }
        sleep(1)
    }
    if awake == nil {
        // Keep the display on until this run ends.
        let tool = Process()
        tool.executableURL = URL(fileURLWithPath: "/usr/bin/caffeinate")
        tool.arguments = ["-d", "-i", "-w", "\(ProcessInfo.processInfo.processIdentifier)"]
        try? tool.run()
        awake = tool
    }
    burstStart = ProcessInfo.processInfo.systemUptime
}
/// HIDIdleTime from the IORegistry, as `ioreg -c IOHIDSystem` prints it.
func hidIdle() -> Double {
    let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOHIDSystem"))
    defer { IOObjectRelease(service) }
    let value = IORegistryEntryCreateCFProperty(service, "HIDIdleTime" as CFString, nil, 0)?.takeRetainedValue()
    return Double((value as? NSNumber)?.uint64Value ?? 0) / 1e9
}
func guardInput() {
    if locked() { stop("the screen locked") }
    if personIdle() < ProcessInfo.processInfo.systemUptime - burstStart { stop("a person used the Mac") }
    if !safeToType() { stop("another app came to the front") }
}
let source = CGEventSource(stateID: .privateState)
let codes: [Character: CGKeyCode] = ["a": 0, "b": 11, "z": 6, "x": 7, "y": 16, "1": 18, "5": 23, "9": 25, "c": 8, "p": 35]
let (returnKey, escKey, commandKey): (CGKeyCode, CGKeyCode, CGKeyCode) = (36, 53, 55)
/// Holds the modifiers, presses the key and lets go, as a person does. Slint learns that Command is down
/// from the Command key's own event, and a modifier left down would turn a later click into a Control-click.
/// Nothing between the first key down and the last key up can stop the driver, so none can be left held.
/// Returns the time just before the key itself went down.
@discardableResult func chord(_ modifiers: [(CGKeyCode, CGEventFlags)], _ code: CGKeyCode, gap: UInt32) -> UInt64 {
    guardInput()
    var flags: CGEventFlags = []
    var steps: [(CGKeyCode, Bool, CGEventFlags)] = []
    for (key, flag) in modifiers { flags.insert(flag); steps.append((key, true, flags)) }
    steps += [(code, true, flags), (code, false, flags)]
    for (key, flag) in modifiers.reversed() { flags.remove(flag); steps.append((key, false, flags)) }
    let events = steps.map { key, down, flags in
        let event = CGEvent(keyboardEventSource: source, virtualKey: key, keyDown: down)!
        event.flags = flags
        return event
    }
    var sent: UInt64 = 0
    for (index, event) in events.enumerated() {
        if index == modifiers.count { sent = nowUs() }
        event.post(tap: .cgSessionEventTap)
        pause(gap)
    }
    return sent
}
func modifiersHeld() -> Bool {
    !CGEventSource.flagsState(.combinedSessionState).isDisjoint(with: [.maskControl, .maskAlternate, .maskCommand, .maskShift])
}
/// Clicks a point, only if `owner` has the window on top there, and puts the pointer back.
func click(_ point: CGPoint, ownedBy owner: pid_t) {
    guardInput()
    var hit: AXUIElement?, found: pid_t = 0
    AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y), &hit)
    if let hit { AXUIElementGetPid(hit, &found) }
    guard found == owner else { stop("another window is over the place to click") }
    let old = CGEvent(source: nil)!.location
    for type in [CGEventType.leftMouseDown, .leftMouseUp] {
        let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: point, mouseButton: .left)!
        event.flags = []
        event.post(tap: .cgSessionEventTap)
        pause(30)
    }
    CGWarpMouseCursorPosition(old)
}
@discardableResult func press(_ code: CGKeyCode, _ flags: CGEventFlags = []) -> UInt64 {
    guardInput()
    let sent = nowUs()
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)!
        event.flags = flags
        event.post(tap: .cgSessionEventTap)
    }
    pause(25)
    return sent
}
/// Presses the shortcut. Returns the microseconds until the window server lists the panel on screen.
func openPanel() -> UInt64? {
    let sent = chord([(59, .maskControl), (58, .maskAlternate), (commandKey, .maskCommand)], codes["p"]!, gap: 0)
    guard until(2000, { panelOnScreen() != nil }) else { return nil }
    return nowUs() - sent
}
func stillActive(_ step: String) {
    pause(100)
    let ok = front() == textEdit.processIdentifier && textEdit.isActive && selection() == selected
    check(step, ok, "front=\(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "panel-poc") selected=\"\(selection())\"")
}
func stats(_ name: String, _ values: [UInt64]) {
    let sorted = values.sorted().map { Double($0) / 1000 }
    guard !sorted.isEmpty else { return print("READING \(name): not run") }
    let median = (sorted[(sorted.count - 1) / 2] + sorted[sorted.count / 2]) / 2
    print(String(format: "READING %@: n=%d median=%.1f ms worst=%.1f ms", name, sorted.count, median, sorted.last!))
}
func footprint(_ when: String) {
    let tool = Process(), out = Pipe()
    tool.executableURL = URL(fileURLWithPath: "/usr/bin/footprint")
    tool.arguments = ["\(app.processIdentifier)"]
    tool.standardOutput = out
    tool.standardError = out
    try? tool.run()
    let text = String(decoding: out.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    let line = text.split(separator: "\n").first { $0.contains("Footprint:") } ?? "not read"
    print("READING footprint \(when): \(line.trimmingCharacters(in: .whitespaces))")
}

// MARK: the run

print("RUN kind=\(kind) renderer=\(renderer) mode=\(mode)")
guard AXIsProcessTrusted() else { print("ABORT no Accessibility permission"); exit(3) }
_ = NSApplication.shared      // the window-at-a-point check answers 0 without it
waitForQuiet()
try app.run()
guard until(5000, { lines().contains { $0.hasSuffix(" ready") } }) else { stop("the panel app did not start") }
openDocument()
resetText()
guard selection() == selected, front() == textEdit.processIdentifier else { stop("could not set up the document") }

if mode == "memory" {
    sleep(3)
    footprint("hidden, never opened")
    guard openPanel() != nil else { stop("the panel did not open") }
    sleep(3)
    footprint("open")
    press(escKey)
    sleep(3)
    footprint("hidden again")
    let used = value("renderer", in: ask())
    check("Slint uses the renderer asked for", used == renderer, used)
} else if mode == "fullscreen" {
    AXUIElementSetAttributeValue(window, "AXFullScreen" as CFString, kCFBooleanTrue)
    pause(2500)
    resetText()
    check("5 TextEdit is full screen", attribute(window, "AXFullScreen") as? Bool == true, "AXFullScreen")
    let opened = openPanel() != nil
    check("5 panel is on the full-screen space", opened, "bounds=\(panelOnScreen().map { "\($0)" } ?? "not on screen")")
    // TextEdit's toolbar and title strip are separate windows, so compare with the one that fills the screen.
    let screen = CGDisplayBounds(CGMainDisplayID())
    let listed = (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []).map { info in
        (id: info[kCGWindowNumber as String] as? Int ?? 0,
         pid: info[kCGWindowOwnerPID as String] as? Int32 ?? 0,
         layer: info[kCGWindowLayer as String] as? Int ?? 0,
         bounds: info[kCGWindowBounds as String].flatMap { CGRect(dictionaryRepresentation: $0 as! CFDictionary) } ?? .zero)
    }
    for item in listed where item.pid == app.processIdentifier || item.pid == textEdit.processIdentifier {
        print("INFO window \(item.pid == app.processIdentifier ? "panel" : "TextEdit") layer=\(item.layer) \(item.bounds)")
    }
    let mine = listed.firstIndex { $0.pid == app.processIdentifier }
    // At least 90% of the height: on a Mac with a notch the full-screen window starts below it.
    let full = listed.firstIndex { $0.pid == textEdit.processIdentifier && $0.bounds.width == screen.width && $0.bounds.height > screen.height * 0.9 }
    check("5 panel is above the full-screen window", mine != nil && full != nil && mine! < full!, "place in the window server's front-to-back list: panel \(mine ?? -1), full-screen window \(full ?? -1)")
    if let mine {
        let centre = CGPoint(x: listed[mine].bounds.midX, y: listed[mine].bounds.midY)
        var hit: AXUIElement?, owner: pid_t = 0
        AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(centre.x), Float(centre.y), &hit)
        if let hit { AXUIElementGetPid(hit, &owner) }
        let top = NSWindow.windowNumber(at: NSPoint(x: centre.x, y: screen.height - centre.y), belowWindowWithWindowNumber: 0)
        check("5 panel is the topmost window at its own centre", top == listed[mine].id && owner == app.processIdentifier, "window \(top), panel \(listed[mine].id); Accessibility finds \(owner == app.processIdentifier ? "the panel" : "pid \(owner)")")
    }
    stillActive("5 TextEdit still active")
    if opened {
        let mark = lines().count
        press(codes["a"]!)
        check("5 key reaches the panel", keysSeen(since: mark) == ["a"], "\(keysSeen(since: mark))")
        press(escKey)
    }
    check("5 document unchanged", text() == original, "\"\(text())\"")
    AXUIElementSetAttributeValue(window, "AXFullScreen" as CFString, kCFBooleanFalse)
    pause(2000)
} else if mode == "keys" {
    // 1 and 2
    print("INFO before opening:\(ask())")
    guard openPanel() != nil else { stop("the panel did not open") }
    pause(150)
    checkState("1")
    stillActive("1 TextEdit active, selection kept")
    let isPanel = kind == "panel"
    let clipboard = NSPasteboard.general.changeCount
    var mark = lines().count
    for key in "abz159" { press(codes[key]!) }
    press(returnKey)
    var expected = ["a", "b", "z", "1", "5", "9", "Return"]
    // Cmd+C goes out only when the panel is the one expected to get it, so a control run cannot touch the clipboard.
    if isPanel {
        chord([(commandKey, .maskCommand)], codes["c"]!, gap: 25)
        expected.append("Cmd+c")
    }
    pause(100)
    check("2 keys reach the panel", keysSeen(since: mark) == expected, "\(keysSeen(since: mark))")
    check("2 document unchanged", text() == original, "\"\(text().replacingOccurrences(of: "\n", with: "\\n"))\"")
    if isPanel {
        check("2 Cmd+C did not reach TextEdit", NSPasteboard.general.changeCount == clipboard, "clipboard change count \(clipboard) to \(NSPasteboard.general.changeCount)")
        mark = lines().count
        press(escKey)
        check("2 Esc reaches the panel", keysSeen(since: mark) == ["Esc"] && until(500) { panelOnScreen() == nil }, "\(keysSeen(since: mark)), panel off screen")
        check("2 no modifier key is left held", !modifiersHeld(), "session modifier flags")
        // 3
        stillActive("3 TextEdit still active after Esc")
        for key in "xyz" { press(codes[key]!) }
        pause(100)
        check("3 typing goes to TextEdit without a click", text() == "alpha xyz charlie delta", "\"\(text())\"")
    }
} else if mode == "reopen" {
    // 7: the shortcut on an open panel that has lost the keyboard to the document
    var corner = CGPoint(x: 60, y: 480), size = CGSize(width: 500, height: 300)
    AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, AXValueCreate(.cgPoint, &corner)!)
    AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &size)!)
    guard openPanel() != nil else { stop("the panel did not open") }
    pause(150)
    checkState("7")
    click(CGPoint(x: corner.x + 250, y: corner.y + 200), ownedBy: textEdit.processIdentifier)
    pause(150)
    let lost = ask()
    check("7 a click in the document takes the keyboard from the panel", value("key", in: lost) == "false" && panelOnScreen() != nil, "key=\(value("key", in: lost)), panel still on screen: \(panelOnScreen() != nil)")
    resetText()
    press(codes["x"]!)
    until(1000) { text() != original }
    check("7 typing then goes to the document", text() == "alpha x charlie delta", "\"\(text())\"")
    resetText()
    let mark = lines().count
    _ = openPanel()
    pause(150)
    stillActive("7 TextEdit still active after the second shortcut")
    press(codes["b"]!)
    until(1000) { text() != original }      // long enough for a key that goes to the document to show there
    check("7 the second shortcut gives the panel the keyboard", keysSeen(since: mark) == ["b"], "\(keysSeen(since: mark))")
    check("7 document unchanged", text() == original, "\"\(text())\"")
} else {
    // 4: cycles
    var mark = 0
    var visible: [UInt64] = [], good = 0
    for _ in 0..<20 {
        mark = lines().count
        guard let time = openPanel() else { break }
        visible.append(time)
        pause(60)
        let active = front() == textEdit.processIdentifier && selection() == selected
        press(codes["a"]!)
        press(escKey)
        let hidden = until(500) { panelOnScreen() == nil }
        if active && hidden && keysSeen(since: mark) == ["a", "Esc"] && text() == original { good += 1 }
    }
    check("4 show and hide cycles", good == 20, "\(good) of 20 kept TextEdit active, the selection, the text and the keys")
    stats("shortcut sent to panel on screen", visible)
    func times(_ event: String) -> [UInt64] { lines().filter { $0.hasSuffix(" " + event) }.compactMap { UInt64($0.split(separator: " ")[0]) } }
    stats("inside the app, shortcut received to show() returned", zip(times("shortcut"), times("shown")).map { $1 - $0 })
    stats("one look at the window list (the error of the first reading)", (0..<20).map { _ in let start = nowUs(); _ = panelOnScreen(); return nowUs() - start })
    // 4: resize while open, then a click on the panel
    guard openPanel() != nil else { stop("the panel did not open") }
    pause(100)
    let before = panelOnScreen()?.size ?? .zero
    tell("grow")
    let grew = until(1000) { (panelOnScreen()?.height ?? 0) > before.height + 100 }
    checkState("4 after resize:")
    check("4 panel resized while open", grew, "\(before) to \(panelOnScreen()?.size ?? .zero)")
    mark = lines().count
    press(codes["b"]!)
    stillActive("4 TextEdit still active after resize")
    if let bounds = panelOnScreen() {
        click(CGPoint(x: bounds.midX, y: bounds.midY), ownedBy: app.processIdentifier)
    }
    stillActive("4 TextEdit still active after a click on the panel")
    press(codes["z"]!)
    pause(50)
    check("4 keys still reach the panel", keysSeen(since: mark) == ["b", "z"] && text() == original, "\(keysSeen(since: mark))")
    press(escKey)
    // 4: quit with the panel open
    guard openPanel() != nil else { stop("the panel did not open") }
    pause(100)
    tell("quit")
    let ended = until(3000) { !app.isRunning }
    check("4 app quits cleanly", ended && app.terminationReason == .exit && app.terminationStatus == 0, ended ? "exit status \(app.terminationStatus)" : "still running")
    stillActive("4 TextEdit still active after the app quits")
    press(codes["x"]!)
    pause(100)
    check("4 typing goes to TextEdit after the app quits", text() == "alpha x charlie delta", "\"\(text())\"")
}
cleanUp()
print("END \(failures) failed")
exit(failures == 0 ? 0 : 1)
