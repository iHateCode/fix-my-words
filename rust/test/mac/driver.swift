// Drives the app's real Mac code (text_access.rs) against a new TextEdit document or the copy-only pad.
// Prints one PASS or FAIL per check. Use test/mac/run.sh, which builds everything first.
//   <driver> <text_access binary> textedit
//   <driver> <text_access binary> pad <TestPad binary>
// Needs Accessibility permission for the terminal that runs it. It takes over the keyboard for some seconds,
// only on an unlocked Mac after 20 seconds without input. ABORT means not run: neither a pass nor a fail.
// It never writes to the clipboard itself: the person's own clipboard must come back the same each time.
import AppKit

setvbuf(stdout, nil, _IOLBF, 0)
let args = CommandLine.arguments
guard (args.count == 3 && args[2] == "textedit") || (args.count == 4 && args[2] == "pad") else {
    print("usage: driver <text_access> textedit | driver <text_access> pad <TestPad>"); exit(2)
}
let original = "alpha bravo charlie delta"
var failures = 0

func pause(_ ms: Int) { RunLoop.main.run(until: Date().addingTimeInterval(Double(ms) / 1000)) }
@discardableResult func until(_ ms: Int, _ test: () -> Bool) -> Bool {
    let end = Date().addingTimeInterval(Double(ms) / 1000)
    while Date() < end { if test() { return true }; pause(5) }
    return test()
}
func locked() -> Bool {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    return session == nil || session?["CGSSessionScreenIsLocked"] as? Bool == true || CGDisplayIsAsleep(CGMainDisplayID()) != 0
}
func check(_ name: String, _ ok: Bool, _ detail: String) {
    if locked() { stop("the screen locked") }
    if !ok { failures += 1 }
    print("\(ok ? "PASS" : "FAIL") \(name): \(detail)")
}
func stop(_ why: String) -> Never { print("ABORT \(why)"); cleanUp(); exit(3) }

// MARK: the program under test

let app = Process()
let toApp = Pipe(), fromApp = Pipe()
let lock = NSLock()
var log: [String] = [], pending = Data()
app.executableURL = URL(fileURLWithPath: args[1])
app.environment = ProcessInfo.processInfo.environment.merging(["SLINT_BACKEND": "winit-software"]) { $1 }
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
/// Sends a command and returns the line that starts with `answer`.
@discardableResult func ask(_ command: String, _ answer: String) -> String {
    let count = lines().count
    toApp.fileHandleForWriting.write(Data((command + "\n").utf8))
    let found = { lines().dropFirst(count).first { $0.hasPrefix(answer) } }
    until(6000) { found() != nil }
    return found() ?? "no answer"
}
/// macOS fades a closed window out, so it stays on the window server's list for a moment.
func checkClosed(_ step: String) {
    let start = now()
    let gone = until(1000) { panelOnScreen() == nil }
    let state = ask("state", "state")
    check("\(step) Esc closes the panel", gone && state == "state keyboard=false visible=false",
          "\(state), off the screen after \(Int((now() - start) * 1000)) ms more")
}
func keysSeen(since count: Int) -> [String] { lines().dropFirst(count).filter { $0.hasPrefix("key ") } }
func panelOnScreen() -> CGRect? {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    guard let mine = all.first(where: {
        $0[kCGWindowOwnerPID as String] as? Int32 == app.processIdentifier && $0[kCGWindowLayer as String] as? Int != 0
    }), let bounds = mine[kCGWindowBounds as String] else { return nil }
    return CGRect(dictionaryRepresentation: bounds as! CFDictionary)
}

// MARK: the document

var owner: pid_t = 0            // the app with the test document
var window: AXUIElement!        // in TextEdit, the only window that may get keys
var startedTextEdit: NSRunningApplication?
let pad = Process()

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
func windowTitled(_ start: String) -> AXUIElement? {
    (attribute(AXUIElementCreateApplication(owner), kAXWindowsAttribute) as? [AXUIElement] ?? [])
        .first { (attribute($0, kAXTitleAttribute) as? String ?? "").hasPrefix(start) }
}
func text(_ area: AXUIElement) -> String { attribute(area, kAXValueAttribute) as? String ?? "unreadable" }
func front() -> pid_t { pause(5); return NSWorkspace.shared.frontmostApplication?.processIdentifier ?? -1 }
func safeToType() -> Bool {
    guard front() == owner else { return false }
    if args[2] == "pad" { return true }     // every window of the pad belongs to this test
    guard let focused = attribute(AXUIElementCreateApplication(owner), kAXFocusedWindowAttribute) else { return false }
    return CFEqual(focused, window)
}
func cleanUp() {
    if app.isRunning { app.terminate() }
    if pad.isRunning { pad.terminate() }
    if args[2] == "textedit", let window, let button = attribute(window, kAXCloseButtonAttribute) {
        AXUIElementPerformAction(button as! AXUIElement, kAXPressAction as CFString)
        pause(500)
        startedTextEdit?.terminate()        // only when this run started it
    }
}

// MARK: simulated input

var burstStart = 0.0
func now() -> Double { ProcessInfo.processInfo.systemUptime }
func personIdle() -> Double {
    [CGEventType.keyDown, .mouseMoved, .leftMouseDown, .rightMouseDown, .scrollWheel, .flagsChanged]
        .map { CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: $0) }.min()!
}
func waitForQuiet() {
    let limit = now() + 600
    while locked() || personIdle() < 20 {
        if now() > limit { stop("the Mac was locked or in use for 10 minutes") }
        pause(1000)
    }
    burstStart = now()
}
func guardInput() {
    if locked() { stop("the screen locked") }
    let (idle, since) = (personIdle(), now() - burstStart)
    if idle < since { stop("a person used the Mac \(idle) s ago, \(since) s into this part") }
    if !safeToType() { stop("another app came to the front: \(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "unknown")") }
}
/// A command after which the program itself may press keys. They look like a person's, so start counting again.
func askAndLetItType(_ command: String, _ answer: String) -> String {
    guardInput()
    let result = ask(command, answer)
    burstStart = now()
    return result
}
let source = CGEventSource(stateID: .privateState)
let (a, x, z, right, esc): (CGKeyCode, CGKeyCode, CGKeyCode, CGKeyCode, CGKeyCode) = (0, 7, 6, 124, 53)
func press(_ code: CGKeyCode, command: Bool = false) {
    guardInput()
    var steps: [(CGKeyCode, Bool, CGEventFlags)] = [(code, true, command ? .maskCommand : []), (code, false, command ? .maskCommand : [])]
    if command { steps = [(55, true, .maskCommand)] + steps + [(55, false, [])] }
    for (key, down, flags) in steps {
        let event = CGEvent(keyboardEventSource: source, virtualKey: key, keyDown: down)!
        event.flags = flags
        event.post(tap: .cgSessionEventTap)
    }
    pause(150)
}
/// Clicks the middle of the panel, if nothing covers it, and puts the pointer back.
func clickPanel() {
    guardInput()
    guard let bounds = panelOnScreen() else { stop("there is no panel to click") }
    let point = CGPoint(x: bounds.midX, y: bounds.midY)
    var hit: AXUIElement?, found: pid_t = 0
    AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y), &hit)
    if let hit { AXUIElementGetPid(hit, &found) }
    guard found == app.processIdentifier else { stop("another window is over the panel") }
    let old = CGEvent(source: nil)!.location
    for type in [CGEventType.leftMouseDown, .leftMouseUp] {
        let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: point, mouseButton: .left)!
        event.flags = []
        event.post(tap: .cgSessionEventTap)
        pause(30)
    }
    CGWarpMouseCursorPosition(old)
    pause(150)
}

// MARK: the person's clipboard, compared and never printed

func clipboard() -> [[String: Data]] {
    (NSPasteboard.general.pasteboardItems ?? []).map { item in
        Dictionary(item.types.map { ($0.rawValue, item.data(forType: $0) ?? Data()) }) { first, _ in first }
    }
}
let before = clipboard()
func checkClipboard(_ step: String) {
    check("\(step) the clipboard is as it was", clipboard() == before, "\(before.count) items")
}
func checkUnwritten(_ step: String, since count: Int) {
    check("\(step) nothing was written to the clipboard", NSPasteboard.general.changeCount == count, "count")
}

// MARK: the run

guard AXIsProcessTrusted() else { print("ABORT no Accessibility permission"); exit(3) }
_ = NSApplication.shared
if before.contains(where: { $0.keys.contains("org.nspasteboard.ConcealedType") }) {
    stop("the clipboard holds a password, which a paste would not put back")
}
waitForQuiet()
try app.run()
guard until(5000, { lines().contains("ready") }) else { stop("the program did not start") }

if args[2] == "textedit" {
    let name = "text-access-\(ProcessInfo.processInfo.processIdentifier)"
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("text-access-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    let file = folder.appendingPathComponent(name + ".txt")
    try original.write(to: file, atomically: true, encoding: .utf8)
    let wasRunning = !NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.TextEdit").isEmpty
    let config = NSWorkspace.OpenConfiguration()
    config.activates = true
    var opened = false
    NSWorkspace.shared.open([file], withApplicationAt: URL(fileURLWithPath: "/System/Applications/TextEdit.app"),
                            configuration: config) { running, _ in
        owner = running?.processIdentifier ?? 0
        if !wasRunning { startedTextEdit = running }
        opened = true
    }
    until(8000) { opened }
    var area: AXUIElement!
    guard until(8000, { window = windowTitled(name); area = window.flatMap { find(kAXTextAreaRole, in: $0) }; return area != nil }),
          until(3000, safeToType) else { stop("the document did not open") }
    var range = CFRange(location: 6, length: 5)
    AXUIElementSetAttributeValue(area, kAXSelectedTextRangeAttribute as CFString, AXValueCreate(.cfRange, &range)!)
    func selection() -> String { attribute(area, kAXSelectedTextAttribute) as? String ?? "unreadable" }
    guard until(1000, { selection() == "bravo" }) else { stop("could not select the word") }

    let target = ask("target", "target")
    check("1 the document is found, with the place of the selection",
          target.contains("found=true access=Allowed") && !target.contains("width: 1,"), target)
    print("INFO \(lines().last { $0.hasPrefix("area") } ?? "no area")")
    let count = NSPasteboard.general.changeCount
    let read = askAndLetItType("read", "read")
    check("1 the selection is read directly", read == "read direct=true back=true text=bravo", read)
    checkUnwritten("1", since: count)

    ask("show", "shown")
    pause(150)
    var state = ask("state", "state")
    check("2 the panel has the keyboard", state == "state keyboard=true visible=true", state)
    var seen = lines().count
    press(a)
    check("2 the key reaches the panel only", keysSeen(since: seen) == ["key a"] && text(area) == original, "\(keysSeen(since: seen))")
    check("2 TextEdit stays active and keeps its selection", front() == owner && selection() == "bravo", selection())
    press(esc)
    checkClosed("2")

    let pasted = askAndLetItType("paste BRAVO", "paste")
    check("3 the paste is reported as done", pasted.contains("result: Pasted, clipboard_back: true"), pasted)
    check("3 only the selection is replaced", text(area) == "alpha BRAVO charlie delta", text(area))
    checkClipboard("3")

    ask("show-quietly", "shown")
    pause(150)
    state = ask("state", "state")
    check("4 the panel is shown without the keyboard", state == "state keyboard=false visible=true" && panelOnScreen() != nil, state)
    seen = lines().count
    press(x)
    check("4 typing stays in the document", keysSeen(since: seen).isEmpty && text(area) == "alpha BRAVOx charlie delta", text(area))
    clickPanel()
    state = ask("state", "state")
    check("4 a click gives the panel the keyboard", state == "state keyboard=true visible=true", state)
    check("4 the click does not activate the app", front() == owner, "")
    seen = lines().count
    press(a)
    press(esc)
    check("4 keys then reach the panel", keysSeen(since: seen) == ["key a", "key Esc"], "\(keysSeen(since: seen))")
    checkClosed("4")
    ask("show-quietly", "shown")
    pause(150)
    state = ask("state", "state")
    check("4 the next quiet panel has no keyboard again", state == "state keyboard=false visible=true", state)
    press(z)
    check("4 typing stays in the document again", text(area) == "alpha BRAVOxz charlie delta", text(area))
    // macOS puts this in front of the class name of a window that it watches.
    let kinds = ask("ordinary", "ordinary").replacingOccurrences(of: "NSKVONotifying_", with: "")
    check("8 only the window made as a panel is one", kinds == "ordinary ok=true windows=WinitPanel,WinitWindow", kinds)
} else {
    pad.executableURL = URL(fileURLWithPath: args[3])
    try pad.run()
    owner = pad.processIdentifier
    var areas: [String: AXUIElement] = [:]
    let names = ["Copy-only pad", "Second pad"]
    guard until(8000, {
        for name in names { areas[name] = windowTitled(name).flatMap { find(kAXTextAreaRole, in: $0) } }
        // A program started from a terminal does not come to the front by itself.
        AXUIElementSetAttributeValue(AXUIElementCreateApplication(owner), kAXFrontmostAttribute as CFString, kCFBooleanTrue)
        return areas.count == 2 && front() == owner
    }) else { stop("the pad did not open: \(areas.keys.sorted()) front=\(front() == owner)") }
    let (copyOnly, second) = (areas[names[0]]!, areas[names[1]]!)
    func goTo(_ name: String) {
        AXUIElementPerformAction(windowTitled(name)!, kAXRaiseAction as CFString)
        AXUIElementSetAttributeValue(windowTitled(name)!, kAXMainAttribute as CFString, kCFBooleanTrue)
        AXUIElementSetAttributeValue(areas[name]!, kAXFocusedAttribute as CFString, kCFBooleanTrue)
        guard until(2000, {
            attribute(AXUIElementCreateApplication(owner), kAXFocusedUIElementAttribute).map { CFEqual($0, areas[name]!) } ?? false
        }) else { stop("could not go to \(name)") }
    }
    AXUIElementSetAttributeValue(copyOnly, kAXValueAttribute as CFString, "bravo" as CFString)
    AXUIElementSetAttributeValue(second, kAXValueAttribute as CFString, "second" as CFString)
    goTo(names[0])
    press(a, command: true)
    let target = ask("target", "target")
    check("5 the pad is found", target.contains("found=true access=Allowed"), target)
    let read = askAndLetItType("read", "read")
    check("5 the selection is read by Copy", read == "read direct=false back=true text=bravo", read)
    checkClipboard("5")
    let pasted = askAndLetItType("paste BRAVO", "paste")
    check("5 the paste replaces the selection", pasted.contains("result: Pasted, clipboard_back: true") && text(copyOnly) == "BRAVO",
          "\(pasted) \(text(copyOnly))")
    checkClipboard("5 after the paste")

    press(right)
    var count = NSPasteboard.general.changeCount
    let none = askAndLetItType("read", "read")
    check("6 with nothing selected, nothing is read", none == "read direct=false back=true nothing-selected", none)
    checkUnwritten("6", since: count)

    goTo(names[1])
    count = NSPasteboard.general.changeCount
    let refused = askAndLetItType("paste WRONG", "paste")
    check("7 a paste is refused in another window", refused.contains("Refused(TargetChanged)"), refused)
    check("7 both texts are unchanged", text(copyOnly) == "BRAVO" && text(second) == "second", "\(text(copyOnly)) \(text(second))")
    checkUnwritten("7", since: count)
}
cleanUp()
print("DONE \(failures) failed")
exit(failures == 0 ? 0 : 1)
