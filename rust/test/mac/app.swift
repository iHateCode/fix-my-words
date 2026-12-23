// Drives the full Mac Fix My Words POC app from the outside: section 7 of plan.md (tests 1 to 13,
// questions 3 and 4, and protective-check failure proofs).
//   app <fix-my-words-poc binary> <stub_openrouter binary> <TestPad binary> <log_dir> <mode>
// Modes: controls, t1-fix, t2-keys, t4-refused, t5-clipboard, t6-unsafe-clipboard, t7-errors,
//        t8-keychain, t9-leaks, t10-measure, t11-quit, t12-second-press
// Needs Accessibility permission for the terminal that runs it. Takes over the keyboard only on an
// unlocked Mac after 20 seconds without input. ABORT (exit 3) means not run: neither pass nor fail.
// Saves every clipboard item and type in memory only, verifies byte-for-byte restore on exit
// (including on ABORT, failure, or Ctrl-C), aborts on concealed/unreadable items, and leaves newer
// external clipboard writes alone.
import AppKit
import Foundation

setvbuf(stdout, nil, _IOLBF, 0)

let args = CommandLine.arguments
let validModes = [
    "controls", "t1-fix", "t2-keys", "t4-refused", "t5-clipboard", "t6-unsafe-clipboard",
    "t7-errors", "t8-keychain", "t9-leaks", "t10-measure", "t11-quit", "t12-second-press",
]
guard args.count == 6, validModes.contains(args[5]) else {
    print("usage: app <app-bin> <stub-bin> <testpad-bin> <log-dir> <mode>")
    print("modes: \(validModes.joined(separator: ", "))")
    exit(2)
}

let (appBin, stubBin, testPadBin, logDir, mode) = (args[1], args[2], args[3], args[4], args[5])
let markerKey1 = "sk-or-dummy-poc-marker-774411"
let markerKey2 = "sk-or-dummy-poc-marker-885522"
let markerSentence = "MARKER-TEXT-918273"
let markerTitle = "fmw-marker-title-887766"

let samplePngData = Data([
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D,
    0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00,
    0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00,
    0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
])

var failures = 0
var activeApp: Process?
var activeStub: Process?
var activePad: Process?
var activeOwnerPid: pid_t = 0
var activeDocWindow: AXUIElement?
var startedTextEdit: NSRunningApplication?
var allowSettingsFocus = false
var clipboardVault: ClipboardVault?
var cleanedUpOnce = false
var sigIntSource: DispatchSourceSignal?
var sigTermSource: DispatchSourceSignal?

// MARK: clipboard vault (all items & types, in memory only)

struct SavedItem: Equatable {
    let forms: [(type: String, data: Data)]

    static func == (lhs: SavedItem, rhs: SavedItem) -> Bool {
        guard lhs.forms.count == rhs.forms.count else { return false }
        for (a, b) in zip(lhs.forms, rhs.forms) {
            if a.type != b.type || a.data != b.data { return false }
        }
        return true
    }
}

enum VaultSaveResult {
    case saved(ClipboardVault)
    case concealed
    case unreadable(String)
}

enum VaultRestoreResult {
    case restoredVerified(String)
    case leftNewerAlone(String)
    case failed(String)
}

final class ClipboardVault {
    let board: NSPasteboard
    let items: [SavedItem]
    private(set) var lastExpectedCount: Int
    private var restored = false

    private init(board: NSPasteboard, items: [SavedItem], count: Int) {
        self.board = board
        self.items = items
        self.lastExpectedCount = count
    }

    static func save(from board: NSPasteboard) -> VaultSaveResult {
        let countBefore = board.changeCount
        let pbItems = board.pasteboardItems ?? []
        // Check concealed type BEFORE reading any item bytes.
        for item in pbItems {
            if item.types.contains(where: { $0.rawValue == "org.nspasteboard.ConcealedType" }) {
                return .concealed
            }
        }
        if pbItems.isEmpty, let types = board.types, !types.isEmpty {
            return .unreadable("pasteboard has types without readable items: \(types.map(\.rawValue))")
        }

        var savedItems: [SavedItem] = []
        for item in pbItems {
            var forms: [(type: String, data: Data)] = []
            for t in item.types {
                guard let data = item.data(forType: t) else {
                    return .unreadable("type \(t.rawValue) could not be read in full")
                }
                forms.append((type: t.rawValue, data: data))
            }
            savedItems.append(SavedItem(forms: forms))
        }
        if board.changeCount != countBefore {
            return .unreadable("clipboard changed while reading")
        }
        return .saved(ClipboardVault(board: board, items: savedItems, count: countBefore))
    }

    func noteExpectedCount(_ count: Int) {
        lastExpectedCount = count
    }

    func describe(_ snapshot: [SavedItem]) -> String {
        let parts = snapshot.map { item in
            let forms = item.forms.map { "\($0.type)(\($0.data.count)B)" }.joined(separator: ",")
            return "[\(forms)]"
        }
        return "items=\(snapshot.count) \(parts.joined(separator: " "))"
    }

    func restore() -> VaultRestoreResult {
        if restored { return .restoredVerified("already restored") }
        restored = true

        if board.changeCount != lastExpectedCount {
            return .leftNewerAlone("changeCount moved externally (\(lastExpectedCount) -> \(board.changeCount))")
        }

        board.clearContents()
        if !items.isEmpty {
            var writers: [NSPasteboardItem] = []
            for saved in items {
                let pbItem = NSPasteboardItem()
                for form in saved.forms {
                    if !pbItem.setData(form.data, forType: NSPasteboard.PasteboardType(form.type)) {
                        return .failed("setData failed for \(form.type)(\(form.data.count)B)")
                    }
                }
                writers.append(pbItem)
            }
            guard board.writeObjects(writers) else {
                return .failed("writeObjects failed for \(describe(items))")
            }
        }
        lastExpectedCount = board.changeCount

        // Read back and compare every item, type, and byte (never logging contents).
        guard case .saved(let checkVault) = ClipboardVault.save(from: board) else {
            return .failed("could not read back clipboard after restore")
        }
        if checkVault.items == items {
            return .restoredVerified(describe(items))
        }
        return .failed("mismatch after restore: want \(describe(items)), got \(describe(checkVault.items))")
    }
}

func saveInitialClipboard() {
    switch ClipboardVault.save(from: .general) {
    case .saved(let vault):
        clipboardVault = vault
    case .concealed:
        stop("the clipboard holds a concealed password (org.nspasteboard.ConcealedType)")
    case .unreadable(let why):
        stop("the clipboard could not be read in full: \(why)")
    }
}

func restoreSavedClipboard() {
    guard let vault = clipboardVault else { return }
    switch vault.restore() {
    case .restoredVerified(let info):
        print("PASS clipboard-restore: \(info)")
    case .leftNewerAlone(let info):
        print("PASS clipboard-restore: left newer clipboard alone (\(info))")
    case .failed(let why):
        failures += 1
        print("FAIL clipboard-restore: \(why)")
    }
}

func installSignalHandlers() {
    signal(SIGINT, SIG_IGN)
    signal(SIGTERM, SIG_IGN)
    let intSrc = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
    intSrc.setEventHandler {
        print("ABORT interrupted by Ctrl-C (SIGINT)")
        cleanUp()
        exit(130)
    }
    intSrc.resume()
    sigIntSource = intSrc

    let termSrc = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
    termSrc.setEventHandler {
        print("ABORT terminated (SIGTERM)")
        cleanUp()
        exit(143)
    }
    termSrc.resume()
    sigTermSource = termSrc
}

// MARK: timing, checks, and lifecycle

func now() -> Double { ProcessInfo.processInfo.systemUptime }
func nowUs() -> UInt64 { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000 }
func pause(_ ms: Int) { RunLoop.main.run(until: Date().addingTimeInterval(Double(ms) / 1000)) }

@discardableResult func until(_ ms: Int, _ predicate: () -> Bool) -> Bool {
    let end = Date().addingTimeInterval(Double(ms) / 1000)
    while Date() < end {
        if predicate() { return true }
        pause(10)
    }
    return predicate()
}

func locked() -> Bool {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    return session == nil
        || session?["CGSSessionScreenIsLocked"] as? Bool == true
        || CGDisplayIsAsleep(CGMainDisplayID()) != 0
}

func check(_ name: String, _ ok: Bool, _ detail: String) {
    if mode != "controls" && mode != "t9-leaks" && locked() { stop("the screen locked") }
    if !ok { failures += 1 }
    print("\(ok ? "PASS" : "FAIL") \(name): \(detail)")
}

func stop(_ why: String) -> Never {
    print("ABORT \(why)")
    cleanUp()
    exit(3)
}

func cleanUp() {
    if cleanedUpOnce { return }
    cleanedUpOnce = true
    if let p = activeApp, p.isRunning { p.terminate(); p.waitUntilExit() }
    activeApp = nil
    if let p = activeStub, p.isRunning { p.terminate(); p.waitUntilExit() }
    activeStub = nil
    if let p = activePad, p.isRunning { p.terminate(); p.waitUntilExit() }
    activePad = nil
    if let w = activeDocWindow, let btn = attribute(w, kAXCloseButtonAttribute) {
        AXUIElementPerformAction(btn as! AXUIElement, kAXPressAction as CFString)
        pause(400)
    }
    activeDocWindow = nil
    if let te = startedTextEdit {
        te.terminate()
        startedTextEdit = nil
    }
    restoreSavedClipboard()
}

// MARK: protective predicates (verified by `controls`)

func isQuietCheck(locked: Bool, hidIdle: Double, personIdle: Double, sinceStart: Double) -> Bool {
    !locked && hidIdle >= 20 && personIdle >= 20 && personIdle >= sinceStart
}

func runningBuildProcesses() -> [String] {
    let p = Process()
    let pipe = Pipe()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/pgrep")
    p.arguments = ["-l", "cargo|rustc"]
    p.standardOutput = pipe
    p.standardError = Pipe()
    try? p.run()
    p.waitUntilExit()
    let out = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    return out.split(separator: "\n").map(String.init).filter { !$0.isEmpty }
}

func hasBuildProcess(in lines: [String]) -> Bool {
    lines.contains { $0.contains("cargo") || $0.contains("rustc") }
}

struct LeakScan {
    let filesChecked: Int
    let sawExpected: Bool
    let leaks: [String]
}

func scanLogs(in directory: String, expectedEvent: String, markers: [String]) -> LeakScan {
    let fm = FileManager.default
    let entries = (try? fm.contentsOfDirectory(atPath: directory)) ?? []
    let logFiles = entries.filter { $0.hasSuffix(".log") }.sorted()
    var sawExpected = false
    var leaks: [String] = []
    for name in logFiles {
        let path = (directory as NSString).appendingPathComponent(name)
        guard let content = try? String(contentsOfFile: path, encoding: .utf8) else { continue }
        if content.contains(expectedEvent) { sawExpected = true }
        for m in markers where content.contains(m) {
            leaks.append("\(name):\(m.prefix(12))")
        }
    }
    return LeakScan(filesChecked: logFiles.count, sawExpected: sawExpected, leaks: leaks)
}

final class EmptyProvider: NSObject, NSPasteboardItemDataProvider {
    func pasteboard(_ pasteboard: NSPasteboard?, item: NSPasteboardItem, provideDataForType type: NSPasteboard.PasteboardType) {
        // Intentionally provides no data so `data(forType:)` returns nil.
    }
}

// MARK: quiet / person-idle guards and input synthesis

func hidIdle() -> Double {
    let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOHIDSystem"))
    defer { IOObjectRelease(service) }
    let value = IORegistryEntryCreateCFProperty(service, "HIDIdleTime" as CFString, nil, 0)?.takeRetainedValue()
    return Double((value as? NSNumber)?.uint64Value ?? 0) / 1e9
}

func personIdle() -> Double {
    [CGEventType.keyDown, .mouseMoved, .leftMouseDown, .rightMouseDown, .scrollWheel, .flagsChanged]
        .map { CGEventSource.secondsSinceLastEventType(.hidSystemState, eventType: $0) }.min()!
}

var burstStart = 0.0
var awakeProc: Process?

func waitForQuiet() {
    let limit = now() + 600
    while locked() || hidIdle() < 20 || personIdle() < 20 {
        if now() > limit { stop("the Mac was locked or in use for 10 minutes") }
        pause(1000)
    }
    if awakeProc == nil {
        let tool = Process()
        tool.executableURL = URL(fileURLWithPath: "/usr/bin/caffeinate")
        tool.arguments = ["-d", "-i", "-w", "\(ProcessInfo.processInfo.processIdentifier)"]
        try? tool.run()
        awakeProc = tool
    }
    burstStart = now()
}

func securityPromptVisible() -> Bool {
    let apps = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.SecurityAgent")
    return apps.contains { !$0.isHidden && $0.isActive }
}

func frontPid() -> pid_t {
    pause(5)
    return NSWorkspace.shared.frontmostApplication?.processIdentifier ?? -1
}

func safeToType() -> Bool {
    if securityPromptVisible() { stop("macOS asked for a password or permission") }
    let f = frontPid()
    if let app = activeApp, allowSettingsFocus && f == app.processIdentifier { return true }
    guard f == activeOwnerPid else { return false }
    if let w = activeDocWindow {
        guard let focused = attribute(AXUIElementCreateApplication(f), kAXFocusedWindowAttribute) else { return false }
        return CFEqual(focused, w)
    }
    return true
}

func guardInput() {
    if locked() { stop("the screen locked") }
    if securityPromptVisible() { stop("macOS asked for a password or permission") }
    let (idle, since) = (personIdle(), now() - burstStart)
    if idle < since { stop("a person used the Mac \(String(format: "%.1f", idle)) s ago") }
    if !safeToType() {
        stop("another app came to the front: \(NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "unknown")")
    }
}

let eventSource = CGEventSource(stateID: .privateState)
let keyCodes: [String: CGKeyCode] = [
    "a": 0, "b": 11, "c": 8, "p": 35, "q": 12, "v": 9, "x": 7, "z": 6, "1": 18,
    "return": 36, "esc": 53, "right": 124,
]

@discardableResult func postChord(_ modifiers: [(CGKeyCode, CGEventFlags)], _ code: CGKeyCode, gapMs: Int = 5) -> UInt64 {
    guardInput()
    var flags: CGEventFlags = []
    var steps: [(CGKeyCode, Bool, CGEventFlags)] = []
    for (k, f) in modifiers { flags.insert(f); steps.append((k, true, flags)) }
    steps += [(code, true, flags), (code, false, flags)]
    for (k, f) in modifiers.reversed() { flags.remove(f); steps.append((k, false, flags)) }
    var sent: UInt64 = 0
    for (idx, step) in steps.enumerated() {
        if idx == modifiers.count { sent = nowUs() }
        let ev = CGEvent(keyboardEventSource: eventSource, virtualKey: step.0, keyDown: step.1)!
        ev.flags = step.2
        ev.post(tap: .cgSessionEventTap)
        pause(gapMs)
    }
    burstStart = now()
    return sent
}

@discardableResult func pressShortcut() -> UInt64 {
    postChord([(59, .maskControl), (58, .maskAlternate), (55, .maskCommand)], keyCodes["p"]!)
}

func pressKey(_ name: String, command: Bool = false) {
    let code = keyCodes[name]!
    if command {
        postChord([(55, .maskCommand)], code)
    } else {
        postChord([], code)
    }
    pause(120)
}

func clickPoint(_ point: CGPoint, expectedOwner: pid_t) {
    guardInput()
    var hit: AXUIElement?
    var found: pid_t = 0
    AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y), &hit)
    if let hit { AXUIElementGetPid(hit, &found) }
    guard found == expectedOwner else { stop("another window (\(found)) is over click target (\(expectedOwner))") }
    let old = CGEvent(source: nil)!.location
    for type in [CGEventType.leftMouseDown, .leftMouseUp] {
        let ev = CGEvent(mouseEventSource: eventSource, mouseType: type, mouseCursorPosition: point, mouseButton: .left)!
        ev.flags = []
        ev.post(tap: .cgSessionEventTap)
        pause(30)
    }
    CGWarpMouseCursorPosition(old)
    burstStart = now()
    pause(150)
}

/// Records the clipboard count after an expected test or app clipboard operation.
func syncClipboardCount() {
    clipboardVault?.noteExpectedCount(NSPasteboard.general.changeCount)
}

// MARK: Accessibility helpers

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}

func findRole(_ role: String, in element: AXUIElement, depth: Int = 0) -> AXUIElement? {
    if attribute(element, kAXRoleAttribute) as? String == role { return element }
    guard depth < 8 else { return nil }
    for child in attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
        if let hit = findRole(role, in: child, depth: depth + 1) { return hit }
    }
    return nil
}

func collectStrings(in element: AXUIElement, depth: Int = 0, out: inout [String]) {
    for attr in [kAXTitleAttribute, kAXValueAttribute, kAXDescriptionAttribute] {
        if let s = attribute(element, attr) as? String, !s.isEmpty { out.append(s) }
    }
    guard depth < 12 else { return }
    for child in attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
        collectStrings(in: child, depth: depth + 1, out: &out)
    }
}

func findElement(in root: AXUIElement, depth: Int = 0, where match: (AXUIElement) -> Bool) -> AXUIElement? {
    if match(root) { return root }
    guard depth < 12 else { return nil }
    for child in attribute(root, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
        if let hit = findElement(in: child, depth: depth + 1, where: match) { return hit }
    }
    return nil
}

func appStrings(_ pid: pid_t) -> [String] {
    let axApp = AXUIElementCreateApplication(pid)
    var out: [String] = []
    for win in attribute(axApp, kAXWindowsAttribute) as? [AXUIElement] ?? [] {
        collectStrings(in: win, out: &out)
    }
    return out
}

func panelBounds(_ pid: pid_t) -> CGRect? {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    guard let mine = all.first(where: {
        $0[kCGWindowOwnerPID as String] as? Int32 == pid
            && ($0[kCGWindowLayer as String] as? Int ?? 0) != 0
    }), let bounds = mine[kCGWindowBounds as String] else { return nil }
    return CGRect(dictionaryRepresentation: bounds as! CFDictionary)
}

func settingsWindow(_ pid: pid_t) -> AXUIElement? {
    let axApp = AXUIElementCreateApplication(pid)
    return (attribute(axApp, kAXWindowsAttribute) as? [AXUIElement] ?? []).first {
        (attribute($0, kAXTitleAttribute) as? String ?? "") == "Fix My Words Settings"
    }
}

// MARK: stub and app launchers

func startStub(delayMs: Int = 0) -> String {
    if let p = activeStub, p.isRunning { p.terminate(); p.waitUntilExit() }
    let p = Process()
    let outPipe = Pipe()
    p.executableURL = URL(fileURLWithPath: stubBin)
    p.arguments = delayMs > 0 ? ["--port", "0", "--delay-ms", "\(delayMs)"] : ["--port", "0"]
    p.standardOutput = outPipe
    p.standardError = Pipe()
    try! p.run()
    activeStub = p

    var line = ""
    let fh = outPipe.fileHandleForReading
    let ok = until(5000) {
        let data = fh.availableData
        if !data.isEmpty {
            line += String(decoding: data, as: UTF8.self)
        }
        return line.contains("\n")
    }
    guard ok, let first = line.split(separator: "\n").first, first.hasPrefix("listening ") else {
        stop("stub_openrouter did not print listening URL: \(line)")
    }
    return String(first.dropFirst("listening ".count))
}

func startApp(baseUrl: String?, logName: String) -> Process {
    if let p = activeApp, p.isRunning { p.terminate(); p.waitUntilExit() }
    try? FileManager.default.createDirectory(atPath: logDir, withIntermediateDirectories: true)
    let logPath = (logDir as NSString).appendingPathComponent(logName)
    FileManager.default.createFile(atPath: logPath, contents: Data())
    let errHandle = FileHandle(forWritingAtPath: logPath)!

    let p = Process()
    p.executableURL = URL(fileURLWithPath: appBin)
    var env = ProcessInfo.processInfo.environment
    env["SLINT_BACKEND"] = "winit-software"
    if let baseUrl {
        env["FMW_POC_OPENROUTER_BASE_URL"] = baseUrl
    } else {
        env.removeValue(forKey: "FMW_POC_OPENROUTER_BASE_URL")
    }
    p.environment = env
    p.standardOutput = errHandle
    p.standardError = errHandle
    try! p.run()
    activeApp = p
    pause(600)
    guard p.isRunning else { stop("fix-my-words-poc exited early") }
    return p
}

// MARK: TextEdit and TestPad helpers

func openTextEditDoc(titlePrefix: String, initialText: String) -> (AXUIElement, AXUIElement) {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("fmw-acc-\(UUID().uuidString)")
    try! FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    let file = dir.appendingPathComponent("\(titlePrefix).txt")
    try! initialText.write(to: file, atomically: true, encoding: .utf8)

    let wasRunning = !NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.TextEdit").isEmpty
    let cfg = NSWorkspace.OpenConfiguration()
    cfg.activates = true
    var done = false
    NSWorkspace.shared.open([file], withApplicationAt: URL(fileURLWithPath: "/System/Applications/TextEdit.app"),
                            configuration: cfg) { running, _ in
        activeOwnerPid = running?.processIdentifier ?? 0
        if !wasRunning { startedTextEdit = running }
        done = true
    }
    until(8000) { done }
    var win: AXUIElement?
    var area: AXUIElement?
    let ok = until(8000) {
        let wins = attribute(AXUIElementCreateApplication(activeOwnerPid), kAXWindowsAttribute) as? [AXUIElement] ?? []
        win = wins.first { (attribute($0, kAXTitleAttribute) as? String ?? "").hasPrefix(titlePrefix) }
        area = win.flatMap { findRole(kAXTextAreaRole, in: $0) }
        return area != nil
    }
    guard ok, let w = win, let a = area else { stop("TextEdit document \(titlePrefix) did not open") }
    activeDocWindow = w
    guard until(3000, safeToType) else { stop("TextEdit document did not come to front") }
    return (w, a)
}

func setTextAndSelect(_ area: AXUIElement, text: String, range: CFRange) {
    AXUIElementSetAttributeValue(area, kAXValueAttribute as CFString, text as CFString)
    var r = range
    AXUIElementSetAttributeValue(area, kAXSelectedTextRangeAttribute as CFString, AXValueCreate(.cfRange, &r)!)
    pause(100)
}

func readText(_ area: AXUIElement) -> String {
    attribute(area, kAXValueAttribute) as? String ?? "unreadable"
}

func readSelection(_ area: AXUIElement) -> String {
    attribute(area, kAXSelectedTextAttribute) as? String ?? "unreadable"
}

func openTestPad() -> (AXUIElement, AXUIElement, AXUIElement, [String: AXUIElement]) {
    if let p = activePad, p.isRunning { p.terminate(); p.waitUntilExit() }
    let p = Process()
    p.executableURL = URL(fileURLWithPath: testPadBin)
    try! p.run()
    activePad = p
    activeOwnerPid = p.processIdentifier
    activeDocWindow = nil

    let names = ["Pad", "Second pad", "Copy-only pad"]
    var wins: [String: AXUIElement] = [:]
    var areas: [String: AXUIElement] = [:]
    let ok = until(8000) {
        let axApp = AXUIElementCreateApplication(activeOwnerPid)
        AXUIElementSetAttributeValue(axApp, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
        let list = attribute(axApp, kAXWindowsAttribute) as? [AXUIElement] ?? []
        for n in names {
            if let w = list.first(where: { (attribute($0, kAXTitleAttribute) as? String ?? "") == n }),
               let a = findRole(kAXTextAreaRole, in: w) {
                wins[n] = w
                areas[n] = a
            }
        }
        return areas.count == 3 && frontPid() == activeOwnerPid
    }
    guard ok else { stop("TestPad did not open all three windows") }
    return (areas["Pad"]!, areas["Second pad"]!, areas["Copy-only pad"]!, wins)
}

func focusPadWindow(_ win: AXUIElement, area: AXUIElement) {
    AXUIElementPerformAction(win, kAXRaiseAction as CFString)
    AXUIElementSetAttributeValue(win, kAXMainAttribute as CFString, kCFBooleanTrue)
    AXUIElementSetAttributeValue(area, kAXFocusedAttribute as CFString, kCFBooleanTrue)
    let ok = until(2000) {
        attribute(AXUIElementCreateApplication(activeOwnerPid), kAXFocusedUIElementAttribute)
            .map { CFEqual($0, area) } ?? false
    }
    guard ok else { stop("could not focus TestPad window") }
}

func runFootprintMb(_ pid: pid_t) -> Double? {
    let p = Process()
    let pipe = Pipe()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/footprint")
    p.arguments = ["-p", "\(pid)"]
    p.standardOutput = pipe
    p.standardError = Pipe()
    try? p.run()
    p.waitUntilExit()
    let out = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    for line in out.split(separator: "\n") {
        let s = String(line)
        if s.contains("phys_footprint:") {
            let parts = s.split(separator: " ")
            if let idx = parts.firstIndex(of: "phys_footprint:"), idx + 2 < parts.count,
               let num = Double(parts[idx + 1]) {
                let unit = parts[idx + 2]
                if unit.hasPrefix("KB") { return num / 1024.0 }
                if unit.hasPrefix("MB") { return num }
                if unit.hasPrefix("GB") { return num * 1024.0 }
            }
        }
    }
    return nil
}

func pressTrayQuit(_ pid: pid_t) -> Bool {
    let axApp = AXUIElementCreateApplication(pid)
    guard let bar = attribute(axApp, "AXExtrasMenuBar") else { return false }
    let items = attribute(bar as! AXUIElement, kAXChildrenAttribute) as? [AXUIElement] ?? []
    guard let statusItem = items.first else { return false }
    AXUIElementPerformAction(statusItem, kAXPressAction as CFString)
    pause(150)
    guard let quitItem = findElement(in: statusItem, where: {
        (attribute($0, kAXTitleAttribute) as? String ?? "") == "Quit"
    }) else { return false }
    AXUIElementPerformAction(quitItem, kAXPressAction as CFString)
    return true
}

func openSettingsVia401(_ app: Process, area: AXUIElement) -> AXUIElement {
    setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
    pressShortcut()
    guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("Open Settings") }) else {
        stop("401 panel with Open Settings button did not appear")
    }
    let axApp = AXUIElementCreateApplication(app.processIdentifier)
    guard let btn = findElement(in: axApp, where: {
        (attribute($0, kAXTitleAttribute) as? String ?? "") == "Open Settings"
            || (attribute($0, kAXDescriptionAttribute) as? String ?? "") == "Open Settings"
    }) else {
        stop("Open Settings button not found in AX tree")
    }
    AXUIElementPerformAction(btn, kAXPressAction as CFString)
    guard until(4000, { settingsWindow(app.processIdentifier) != nil }) else {
        stop("Fix My Words Settings window did not open")
    }
    return settingsWindow(app.processIdentifier)!
}

// MARK: modes

installSignalHandlers()

switch mode {
case "controls":
    // 1. Private, named pasteboard tests (never touches NSPasteboard.general).
    let priv = NSPasteboard.withUniqueName()
    defer { priv.releaseGlobally() }

    // 1a. Image + multi-item save and byte-verified restore.
    let imgItem = NSPasteboardItem()
    imgItem.setData(samplePngData, forType: .png)
    let txtItem = NSPasteboardItem()
    txtItem.setData(Data("hello".utf8), forType: .string)
    priv.clearContents()
    priv.writeObjects([imgItem, txtItem])
    if case .saved(let vault) = ClipboardVault.save(from: priv) {
        priv.clearContents()
        priv.setString("overwritten", forType: .string)
        vault.noteExpectedCount(priv.changeCount)
        switch vault.restore() {
        case .restoredVerified(let info):
            let gotPng = priv.pasteboardItems?.first?.data(forType: .png)
            let gotTxt = priv.pasteboardItems?.last?.data(forType: .string)
            check("control-vault-image-and-multi-item-roundtrip",
                  gotPng == samplePngData && gotTxt == Data("hello".utf8), info)
        default:
            check("control-vault-image-and-multi-item-roundtrip", false, "restore did not verify")
        }
    } else {
        check("control-vault-image-and-multi-item-roundtrip", false, "save failed")
    }

    // 1b. Empty pasteboard save and restore.
    priv.clearContents()
    if case .saved(let emptyVault) = ClipboardVault.save(from: priv) {
        priv.clearContents()
        priv.setString("temp", forType: .string)
        emptyVault.noteExpectedCount(priv.changeCount)
        if case .restoredVerified(let info) = emptyVault.restore() {
            check("control-vault-empty-roundtrip", (priv.pasteboardItems ?? []).isEmpty, info)
        } else {
            check("control-vault-empty-roundtrip", false, "empty restore failed")
        }
    } else {
        check("control-vault-empty-roundtrip", false, "empty save failed")
    }

    // 1c. Concealed password refused without reading further.
    let pwItem = NSPasteboardItem()
    pwItem.setData(Data(), forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType"))
    pwItem.setData(Data("secret".utf8), forType: .string)
    priv.clearContents()
    priv.writeObjects([pwItem])
    let concealedRes = ClipboardVault.save(from: priv)
    let isConcealed: Bool = { if case .concealed = concealedRes { return true }; return false }()
    check("control-vault-rejects-concealed", isConcealed, "concealed refused")

    // 1d. Unreadable item refused.
    let provider = EmptyProvider()
    let badItem = NSPasteboardItem()
    badItem.setDataProvider(provider, forTypes: [.png])
    priv.clearContents()
    priv.writeObjects([badItem])
    let unreadableRes = ClipboardVault.save(from: priv)
    let isUnreadable: Bool = { if case .unreadable = unreadableRes { return true }; return false }()
    check("control-vault-rejects-unreadable", isUnreadable, "unreadable item refused")

    // 1e. External write after last expected count is left alone.
    let imgItem2 = NSPasteboardItem()
    imgItem2.setData(samplePngData, forType: .png)
    priv.clearContents()
    priv.writeObjects([imgItem2])
    if case .saved(let extVault) = ClipboardVault.save(from: priv) {
        // Simulate another app writing without updating lastExpectedCount.
        priv.clearContents()
        priv.setString("newer-external", forType: .string)
        if case .leftNewerAlone(let info) = extVault.restore() {
            check("control-vault-leaves-newer-external-alone",
                  priv.string(forType: .string) == "newer-external", info)
        } else {
            check("control-vault-leaves-newer-external-alone", false, "overwrote newer clipboard")
        }
    } else {
        check("control-vault-leaves-newer-external-alone", false, "save failed")
    }

    // 2. Quiet / idle / build / log-leak protective checks can fail.
    check("control-quiet-rejects-locked", !isQuietCheck(locked: true, hidIdle: 60, personIdle: 60, sinceStart: 1), "locked rejected")
    check("control-quiet-rejects-recent-input", !isQuietCheck(locked: false, hidIdle: 5, personIdle: 5, sinceStart: 1), "recent input rejected")
    check("control-quiet-rejects-mid-burst-input", !isQuietCheck(locked: false, hidIdle: 30, personIdle: 2, sinceStart: 5), "mid-burst input rejected")
    check("control-build-guard-catches-cargo", hasBuildProcess(in: ["1234 cargo build"]), "cargo detected")

    let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("fmw-ctrl-\(UUID().uuidString)")
    try! FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
    let emptyScan = scanLogs(in: tmp.path, expectedEvent: "clipboard.unsafe", markers: ["sk-or-stub"])
    check("control-t9-rejects-empty-logs", !emptyScan.sawExpected, "empty log rejected")

    let leakFile = tmp.appendingPathComponent("leak.log")
    try! "1000 clipboard.unsafe\n1001 bad sk-or-stub \(markerSentence) \(markerTitle) \(markerKey1)\n"
        .write(to: leakFile, atomically: true, encoding: .utf8)
    let leakScan = scanLogs(in: tmp.path, expectedEvent: "clipboard.unsafe",
                            markers: [markerKey1, "sk-or-stub", markerSentence, markerTitle])
    check("control-t9-catches-all-markers", leakScan.sawExpected && leakScan.leaks.count == 4, "leaks=\(leakScan.leaks.count)")

    let cleanDir = FileManager.default.temporaryDirectory.appendingPathComponent("fmw-ctrl-ok-\(UUID().uuidString)")
    try! FileManager.default.createDirectory(at: cleanDir, withIntermediateDirectories: true)
    try! "1000 clipboard.unsafe\n".write(to: cleanDir.appendingPathComponent("ok.log"), atomically: true, encoding: .utf8)
    let cleanScan = scanLogs(in: cleanDir.path, expectedEvent: "clipboard.unsafe",
                             markers: [markerKey1, "sk-or-stub", markerSentence, markerTitle])
    check("control-t9-accepts-clean-log", cleanScan.sawExpected && cleanScan.leaks.isEmpty, "clean log passed")

case "t9-leaks":
    let scan = scanLogs(in: logDir, expectedEvent: "clipboard.unsafe",
                        markers: [markerKey1, markerKey2, "sk-or-stub", markerSentence, markerTitle])
    check("test9-expected-log-present", scan.sawExpected, "files=\(scan.filesChecked) saw_clipboard_unsafe=\(scan.sawExpected)")
    check("test9-no-sensitive-leaks", scan.leaks.isEmpty, "leaks=\(scan.leaks)")

default:
    guard AXIsProcessTrusted() else { print("ABORT no Accessibility permission"); exit(3) }
    _ = NSApplication.shared
    saveInitialClipboard()
    waitForQuiet()

    switch mode {
    case "t1-fix":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t1-fix.stderr.log")
        let (_, area) = openTextEditDoc(titlePrefix: "fmw-t1-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")
        setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        pressShortcut()
        let shown = until(5000) { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }
        check("test1-textedit-review-shown", shown, "panel=\(panelBounds(app.processIdentifier) != nil)")
        pressKey("return")
        let closed = until(3000) { panelBounds(app.processIdentifier) == nil }
        pause(750)
        syncClipboardCount()
        check("test1-textedit-replaced", closed && readText(area) == "the cat", "text=\(readText(area))")

        let (_, _, copyOnly, wins) = openTestPad()
        focusPadWindow(wins["Copy-only pad"]!, area: copyOnly)
        AXUIElementSetAttributeValue(copyOnly, kAXValueAttribute as CFString, "teh cat" as CFString)
        pressKey("a", command: true)
        pressShortcut()
        let shownPad = until(5000) { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }
        check("test1-copypad-review-shown", shownPad, "panel=\(panelBounds(app.processIdentifier) != nil)")
        pressKey("return")
        let closedPad = until(3000) { panelBounds(app.processIdentifier) == nil }
        pause(750)
        syncClipboardCount()
        check("test1-copypad-replaced", closedPad && readText(copyOnly) == "the cat", "text=\(readText(copyOnly))")

    case "t2-keys":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t2-keys.stderr.log")
        let (win, area) = openTextEditDoc(titlePrefix: "fmw-t2-\(ProcessInfo.processInfo.processIdentifier)", initialText: "alpha bravo charlie")
        setTextAndSelect(area, text: "alpha bravo charlie", range: CFRange(location: 6, length: 5))
        pressShortcut()
        let shown = until(5000) { panelBounds(app.processIdentifier) != nil }
        check("test2-panel-opens", shown, "panel=\(shown)")
        pause(200)
        pressKey("a")
        pressKey("1")
        check("test2-textedit-active-selection-intact",
              frontPid() == activeOwnerPid && readSelection(area) == "bravo" && readText(area) == "alpha bravo charlie",
              "sel=\(readSelection(area)) text=\(readText(area))")

        var posVal: CFTypeRef?
        var sizeVal: CFTypeRef?
        var pos = CGPoint.zero
        var size = CGSize.zero
        if AXUIElementCopyAttributeValue(win, kAXPositionAttribute as CFString, &posVal) == .success,
           AXUIElementCopyAttributeValue(win, kAXSizeAttribute as CFString, &sizeVal) == .success {
            AXValueGetValue(posVal as! AXValue, .cgPoint, &pos)
            AXValueGetValue(sizeVal as! AXValue, .cgSize, &size)
            clickPoint(CGPoint(x: pos.x + 60, y: pos.y + 60), expectedOwner: activeOwnerPid)
        }
        setTextAndSelect(area, text: "alpha bravo charlie", range: CFRange(location: 6, length: 5))
        pressShortcut()
        let shown2b = until(5000) { panelBounds(app.processIdentifier) != nil }
        pause(200)
        pressKey("q")
        check("test2b-reopen-keys-in-panel", shown2b && readText(area) == "alpha bravo charlie", "text=\(readText(area))")

        pressKey("esc")
        let closed = until(2000) { panelBounds(app.processIdentifier) == nil }
        pause(150)
        pressKey("x")
        check("test3-esc-and-type-no-click", closed && readText(area) == "alpha x charlie", "closed=\(closed) text=\(readText(area))")

    case "t4-refused":
        let origin = startStub(delayMs: 700)
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t4-refused.stderr.log")
        let (pad1, pad2, _, wins) = openTestPad()
        AXUIElementSetAttributeValue(pad1, kAXValueAttribute as CFString, "teh cat" as CFString)
        AXUIElementSetAttributeValue(pad2, kAXValueAttribute as CFString, "second" as CFString)
        focusPadWindow(wins["Pad"]!, area: pad1)
        pressKey("a", command: true)
        pressShortcut()
        guard until(3000, { panelBounds(app.processIdentifier) != nil }) else { stop("panel did not open") }

        pause(200)
        focusPadWindow(wins["Second pad"]!, area: pad2)
        pressKey("right")
        let reviewReady = until(6000) { appStrings(app.processIdentifier).contains("the cat") }
        check("test4-review-ready-after-switch", reviewReady, "ready=\(reviewReady)")
        pressKey("return")
        let copyOffered = until(4000) {
            panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("Copy")
        }
        syncClipboardCount()
        check("test4-second-window-unchanged-copy-offered",
              copyOffered && readText(pad2) == "second" && readText(pad1) == "teh cat",
              "copy=\(copyOffered) pad2=\(readText(pad2)) pad1=\(readText(pad1))")

        pressKey("z")
        check("test13-typing-stays-in-second-pad",
              readText(pad2).contains("z") && panelBounds(app.processIdentifier) != nil,
              "pad2=\(readText(pad2))")
        if let b = panelBounds(app.processIdentifier) {
            clickPoint(CGPoint(x: b.midX, y: b.midY), expectedOwner: app.processIdentifier)
            pressKey("esc")
            let closed = until(2000) { panelBounds(app.processIdentifier) == nil }
            check("test13-click-and-esc-closes", closed, "closed=\(closed)")
        } else {
            check("test13-click-and-esc-closes", false, "panel not visible")
        }

    case "t5-clipboard":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t5-clipboard.stderr.log")
        let (_, area) = openTextEditDoc(titlePrefix: "fmw-t5-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")

        func runFixChecking(_ label: String, type: NSPasteboard.PasteboardType, data: Data) {
            let pb = NSPasteboard.general
            pb.clearContents()
            pb.setData(data, forType: type)
            syncClipboardCount()
            setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
            pressShortcut()
            guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }) else {
                check("test5-\(label)", false, "review did not appear")
                return
            }
            pressKey("return")
            _ = until(3000) { panelBounds(app.processIdentifier) == nil }
            pause(800)
            syncClipboardCount()
            let restored = pb.data(forType: type)
            check("test5-\(label)", readText(area) == "the cat" && restored == data,
                  "text=\(readText(area)) bytes=\(restored?.count ?? -1)/\(data.count)")
        }

        let tmpFile = FileManager.default.temporaryDirectory.appendingPathComponent("fmw-t5-file.txt")
        try! "sample".write(to: tmpFile, atomically: true, encoding: .utf8)
        let fileUrlData = Data(tmpFile.absoluteString.utf8)
        let rtfData = Data("{\\rtf1\\ansi {\\b bold}}".utf8)

        runFixChecking("file", type: .fileURL, data: fileUrlData)
        runFixChecking("image", type: .png, data: samplePngData)
        runFixChecking("rtf", type: .rtf, data: rtfData)

    case "t6-unsafe-clipboard":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t6-unsafe-clipboard.stderr.log")
        let (_, area) = openTextEditDoc(titlePrefix: "fmw-t6-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")

        let hugeSize = 50 * 1024 * 1024 + 1
        let hugePng = Data(repeating: 0x42, count: hugeSize)
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setData(hugePng, forType: .png)
        syncClipboardCount()
        let countBefore = pb.changeCount

        setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        pressShortcut()
        guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }) else {
            stop("review panel did not open for test 6")
        }
        pressKey("return")
        let refused = until(4000) {
            panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("Copy")
        }
        let unchanged = pb.changeCount == countBefore && (pb.data(forType: .png)?.count ?? 0) == hugeSize
        check("test6-huge-image-refuses-paste",
              refused && unchanged && readText(area) == "teh cat",
              "copy=\(refused) clip_unchanged=\(unchanged) text=\(readText(area))")
        pressKey("esc")
        pause(200)

    case "t7-errors":
        let origin = startStub()
        let (_, area) = openTextEditDoc(titlePrefix: markerTitle, initialText: markerSentence)
        let cases: [(String, String, String)] = [
            ("http-401", "OpenRouter didn't accept your key.", "Open Settings"),
            ("http-402", "Your OpenRouter credit or spending limit has run out.", "Open OpenRouter"),
            ("http-429", "OpenRouter didn't answer.", "Retry"),
            ("empty-body", "OpenRouter didn't answer.", "Retry"),
        ]
        for (route, expectedMsg, expectedBtn) in cases {
            let app = startApp(baseUrl: "\(origin)/\(route)/api/v1", logName: "t7-\(route).stderr.log")
            setTextAndSelect(area, text: markerSentence, range: CFRange(location: 0, length: markerSentence.count))
            pressShortcut()
            let ok = until(6000) {
                let strs = appStrings(app.processIdentifier)
                return strs.contains(where: { $0.contains(expectedMsg) }) && strs.contains(expectedBtn)
            }
            check("test7-\(route)", ok, "strings=\(appStrings(app.processIdentifier))")
            pressKey("esc")
            pause(200)
            app.terminate()
            app.waitUntilExit()
        }

    case "t8-keychain":
        let origin = startStub()
        let (_, area) = openTextEditDoc(titlePrefix: "fmw-t8-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")

        func settingsCycle(step: String, expectBefore: String, setKey: String?, remove: Bool, expectAfter: String) {
            allowSettingsFocus = true
            let app = startApp(baseUrl: "\(origin)/http-401/api/v1", logName: "t8-\(step).stderr.log")
            let sw = openSettingsVia401(app, area: area)
            var strs: [String] = []
            collectStrings(in: sw, out: &strs)
            if step == "save" && strs.contains("Key saved") {
                if let rem = findElement(in: sw, where: { (attribute($0, kAXTitleAttribute) as? String ?? "") == "Remove" }) {
                    AXUIElementPerformAction(rem, kAXPressAction as CFString)
                    _ = until(2000) { var s: [String] = []; collectStrings(in: sw, out: &s); return s.contains("No key") }
                    strs = []; collectStrings(in: sw, out: &strs)
                }
            }
            check("test8-\(step)-before", strs.contains(expectBefore), "want=\(expectBefore)")

            if let newKey = setKey {
                guard let field = findElement(in: sw, where: {
                    let r = attribute($0, kAXRoleAttribute) as? String ?? ""
                    return r == kAXTextFieldRole || r == "AXSecureTextField"
                }) else {
                    check("test8-\(step)-field", false, "key field not found")
                    app.terminate(); app.waitUntilExit(); return
                }
                AXUIElementSetAttributeValue(field, kAXFocusedAttribute as CFString, kCFBooleanTrue)
                AXUIElementSetAttributeValue(field, kAXValueAttribute as CFString, newKey as CFString)
                pause(150)
                if let saveBtn = findElement(in: sw, where: { (attribute($0, kAXTitleAttribute) as? String ?? "") == "Save" }) {
                    AXUIElementPerformAction(saveBtn, kAXPressAction as CFString)
                } else {
                    pressKey("return")
                }
            } else if remove {
                if let remBtn = findElement(in: sw, where: { (attribute($0, kAXTitleAttribute) as? String ?? "") == "Remove" }) {
                    AXUIElementPerformAction(remBtn, kAXPressAction as CFString)
                }
            }

            let afterOk = until(3000) {
                var s: [String] = []
                collectStrings(in: sw, out: &s)
                return s.contains(expectAfter)
            }
            check("test8-\(step)-after", afterOk, "want=\(expectAfter)")
            app.terminate()
            app.waitUntilExit()
            allowSettingsFocus = false
            pause(250)
        }

        settingsCycle(step: "save", expectBefore: "No key", setKey: markerKey1, remove: false, expectAfter: "Key saved")
        settingsCycle(step: "replace", expectBefore: "Key saved", setKey: markerKey2, remove: false, expectAfter: "Key saved")
        settingsCycle(step: "remove", expectBefore: "Key saved", setKey: nil, remove: true, expectAfter: "No key")
        settingsCycle(step: "verify-gone", expectBefore: "No key", setKey: nil, remove: false, expectAfter: "No key")

    case "t10-measure":
        let builds = runningBuildProcesses()
        if hasBuildProcess(in: builds) {
            stop("another build is running: \(builds.joined(separator: "; "))")
        }
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t10-measure.stderr.log")
        pause(3000)
        let memIdleBefore = runFootprintMb(app.processIdentifier)
        check("test10-memory-idle-before", (memIdleBefore ?? 999) < 135.0,
              String(format: "phys_footprint=%.2f MB", memIdleBefore ?? -1))

        let (_, area) = openTextEditDoc(titlePrefix: "fmw-t10-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")
        setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        pressShortcut()
        _ = until(5000) { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }
        pause(2000)
        let memOpen = runFootprintMb(app.processIdentifier)
        check("test10-memory-panel-open", memOpen != nil, String(format: "phys_footprint=%.2f MB", memOpen ?? -1))
        pressKey("esc")
        _ = until(2000) { panelBounds(app.processIdentifier) == nil }
        pause(3000)
        let memIdleAfter = runFootprintMb(app.processIdentifier)
        check("test10-memory-idle-after", (memIdleAfter ?? 999) < 135.0,
              String(format: "phys_footprint=%.2f MB", memIdleAfter ?? -1))

        func measureOpenings(_ label: String, prepare: () -> Void) {
            var ms: [Double] = []
            for _ in 0..<20 {
                prepare()
                let t0 = pressShortcut()
                let opened = until(3000) { panelBounds(app.processIdentifier) != nil }
                let elapsed = Double(nowUs() - t0) / 1000.0
                if !opened { stop("panel did not open during \(label)") }
                ms.append(elapsed)
                pause(150)
                pressKey("esc")
                _ = until(2000) { panelBounds(app.processIdentifier) == nil }
                pause(150)
                syncClipboardCount()
            }
            ms.sort()
            let median = (ms[9] + ms[10]) / 2.0
            let worst = ms[19]
            check("test10-timing-\(label)", worst < 300.0,
                  String(format: "rounds=20 median=%.1f ms worst=%.1f ms", median, worst))
        }

        measureOpenings("textedit-ax") {
            setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        }
        let (_, _, copyOnly, wins) = openTestPad()
        measureOpenings("copypad-copy") {
            focusPadWindow(wins["Copy-only pad"]!, area: copyOnly)
            AXUIElementSetAttributeValue(copyOnly, kAXValueAttribute as CFString, "teh cat" as CFString)
            pressKey("a", command: true)
        }

    case "t11-quit":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t11-quit-paste.stderr.log")
        let (_, area) = openTextEditDoc(titlePrefix: "fmw-t11-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")

        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString("BEFORE-QUIT-RESTORE", forType: .string)
        syncClipboardCount()
        setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        pressShortcut()
        guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }) else {
            stop("review panel did not open for test 11")
        }
        pressKey("return")
        pause(150)
        let clickedQuit = pressTrayQuit(app.processIdentifier)
        let exited = until(3000) { !app.isRunning }
        syncClipboardCount()
        let clipBack = pb.string(forType: .string)
        check("test11-quit-during-paste-restores-clipboard",
              clickedQuit && exited && clipBack == "BEFORE-QUIT-RESTORE",
              "tray_quit=\(clickedQuit) exited=\(exited) clip_matches=\(clipBack == "BEFORE-QUIT-RESTORE")")

        allowSettingsFocus = true
        let app2 = startApp(baseUrl: "\(origin)/http-401/api/v1", logName: "t11-cmdq.stderr.log")
        let sw = openSettingsVia401(app2, area: area)
        AXUIElementPerformAction(sw, kAXRaiseAction as CFString)
        pause(200)
        pressKey("q", command: true)
        pause(500)
        check("test11-cmd-q-does-not-quit", app2.isRunning, "running=\(app2.isRunning)")
        _ = pressTrayQuit(app2.processIdentifier)
        let exited2 = until(3000) { !app2.isRunning }
        check("test11-tray-quit-stops-app", exited2, "exited=\(exited2)")
        allowSettingsFocus = false

    case "t12-second-press":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t12-second-press.stderr.log")
        let (_, area) = openTextEditDoc(titlePrefix: "fmw-t12-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")
        setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        pressShortcut()
        guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }) else {
            stop("review panel did not open for test 12")
        }
        pressKey("return")
        pause(120)
        pressShortcut()
        pause(1200)
        syncClipboardCount()
        check("test12-second-press-during-paste-ignored",
              readText(area) == "the cat" && panelBounds(app.processIdentifier) == nil,
              "text=\(readText(area)) panel_visible=\(panelBounds(app.processIdentifier) != nil)")

    default:
        break
    }
}

cleanUp()
print("DONE \(failures) failed")
exit(failures == 0 ? 0 : 1)
