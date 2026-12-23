// Drives the full Mac Fix My Words POC app from the outside: section 7 of plan.md (tests 1 to 13,
// questions 3 and 4, and protective-check failure proofs).
//   app <fix-my-words-poc binary> <stub_openrouter binary> <TestPad binary> <log_dir> <mode>
// Modes: controls, t1-fix, t2-keys, t4-refused, t5-clipboard, t6-unsafe-clipboard, t7-errors,
//        t8-keychain, t9-leaks, t10-measure, t11-quit, t12-second-press
// Exit codes:
//   0   = all checks passed and clipboard verified restored
//   1   = one or more checks failed (clipboard restored)
//   2   = invalid arguments
//   3   = clean ABORT (not run: 0 failures and clipboard verified restored)
//   4   = FAIL: clipboard was NOT put back (never retry)
//   129 = SIGHUP, 130 = SIGINT (Ctrl-C), 143 = SIGTERM (stop whole run)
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

let requiredLogsForT9 = [
    "t1-fix.stderr.log",
    "t2-keys.stderr.log",
    "t4-refused.stderr.log",
    "t5-clipboard.stderr.log",
    "t6-unsafe-clipboard.stderr.log",
    "t7-http-401.stderr.log",
    "t7-http-402.stderr.log",
    "t7-http-429.stderr.log",
    "t7-empty-body.stderr.log",
    "t8-save.stderr.log",
    "t8-replace.stderr.log",
    "t8-remove.stderr.log",
]

var failures = 0
var clipboardRestoreFailed = false
var pasteInFlight = false
var activeApp: Process?
var activeStub: Process?
var activePad: Process?
var activeOwnerPid: pid_t = 0
var activeDocWindow: AXUIElement?
var openedDocWindows: [AXUIElement] = []
var allowSettingsFocus = false
var clipboardVault: ClipboardVault?
var cleanedUpOnce = false
var signalSources: [DispatchSourceSignal] = []

// MARK: unified guard logic (shared by live modes AND `controls`)

enum GuardTarget: Equatable {
    case quietOnly          // before any test window exists: unlocked + quiet only
    case anyAllowedWindow   // front window must be our test doc / TestPad (or Settings when allowed)
    case settingsOnly       // Cmd+Q ONLY: front app MUST be our app AND focused window MUST be Settings
}

struct GuardSnapshot {
    let locked: Bool
    let securityPrompt: Bool
    let hidIdle: Double
    let personIdle: Double
    let burstElapsed: Double
    let frontPid: pid_t
    let appPid: pid_t?
    let ownerPid: pid_t
    let allowSettingsFocus: Bool
    let ownerFocusedWindowMatchesDoc: Bool
    let appFocusedWindowTitle: String?
    let target: GuardTarget
}

enum GuardDecision: Equatable {
    case allow
    case refuse(String)
}

func evaluateGuard(_ s: GuardSnapshot) -> GuardDecision {
    if s.locked { return .refuse("the screen locked") }
    if s.securityPrompt { return .refuse("macOS asked for a password or permission") }
    if s.personIdle < s.burstElapsed {
        return .refuse("a person used the Mac \(String(format: "%.1f", s.personIdle)) s ago")
    }
    switch s.target {
    case .quietOnly:
        if s.hidIdle < 20 || s.personIdle < 20 {
            return .refuse("the Mac is not idle (\(String(format: "%.1f", min(s.hidIdle, s.personIdle))) s)")
        }
        return .allow
    case .settingsOnly:
        guard let appPid = s.appPid, s.frontPid == appPid else {
            return .refuse("Settings app is not frontmost before Cmd+Q (front=\(s.frontPid))")
        }
        guard s.appFocusedWindowTitle == "Fix My Words Settings" else {
            return .refuse("Settings window does not have keyboard before Cmd+Q (focused=\(s.appFocusedWindowTitle ?? "none"))")
        }
        return .allow
    case .anyAllowedWindow:
        if let appPid = s.appPid, s.allowSettingsFocus && s.frontPid == appPid {
            return .allow
        }
        guard s.ownerPid != 0 && s.frontPid == s.ownerPid else {
            return .refuse("another app came to the front (front=\(s.frontPid), expected=\(s.ownerPid))")
        }
        guard s.ownerFocusedWindowMatchesDoc else {
            return .refuse("front window is not this run's document")
        }
        return .allow
    }
}

func evaluateBuildGuard(_ lines: [String]) -> String? {
    let hits = lines.filter { $0.contains("cargo") || $0.contains("rustc") }
    return hits.isEmpty ? nil : "another build is running: \(hits.joined(separator: "; "))"
}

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

enum VaultRestoreResult: Equatable {
    case restoredVerified(String)
    case notPutBackExternal(String)
    case failed(String)

    var isFailure: Bool {
        switch self {
        case .restoredVerified: return false
        case .notPutBackExternal, .failed: return true
        }
    }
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

    func noteOwnWriteCount(_ count: Int) {
        lastExpectedCount = count
    }

    /// Accepts a changed count ONLY when the current clipboard matches what the step expected.
    @discardableResult func acceptCountIfMatchesOriginal() -> Bool {
        guard case .saved(let current) = ClipboardVault.save(from: board), current.items == items else {
            return false
        }
        lastExpectedCount = board.changeCount
        return true
    }

    @discardableResult func acceptCountIfMatches(type: NSPasteboard.PasteboardType, data: Data) -> Bool {
        guard board.data(forType: type) == data else { return false }
        lastExpectedCount = board.changeCount
        return true
    }

    @discardableResult func acceptCountIfMatches(string: String) -> Bool {
        guard board.string(forType: .string) == string else { return false }
        lastExpectedCount = board.changeCount
        return true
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
            // If the bytes still equal the original (e.g. app already put it back), that is verified.
            if case .saved(let current) = ClipboardVault.save(from: board), current.items == items {
                return .restoredVerified(describe(items))
            }
            // Otherwise do NOT overwrite someone else's newer clipboard, and report FAIL.
            let currentDesc: String
            if case .saved(let current) = ClipboardVault.save(from: board) {
                currentDesc = describe(current.items)
            } else {
                currentDesc = "unreadable"
            }
            return .notPutBackExternal("changeCount moved (\(lastExpectedCount) -> \(board.changeCount)); left \(currentDesc) untouched")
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
    let res = vault.restore()
    switch res {
    case .restoredVerified(let info):
        print("PASS clipboard-restore: \(info)")
    case .notPutBackExternal(let info):
        clipboardRestoreFailed = true
        failures += 1
        print("FAIL clipboard-restore: original clipboard was NOT put back (\(info))")
    case .failed(let why):
        clipboardRestoreFailed = true
        failures += 1
        print("FAIL clipboard-restore: \(why)")
    }
}

func writeTestClipboard(type: NSPasteboard.PasteboardType, data: Data) {
    guardAction(.anyAllowedWindow)
    let pb = NSPasteboard.general
    pb.clearContents()
    pb.setData(data, forType: type)
    clipboardVault?.noteOwnWriteCount(pb.changeCount)
}

func writeTestClipboard(string: String) {
    guardAction(.anyAllowedWindow)
    let pb = NSPasteboard.general
    pb.clearContents()
    pb.setString(string, forType: .string)
    clipboardVault?.noteOwnWriteCount(pb.changeCount)
}

func installSignalHandlers() {
    let specs: [(Int32, Int32, String)] = [
        (SIGINT, 130, "interrupted by Ctrl-C (SIGINT)"),
        (SIGTERM, 143, "terminated (SIGTERM)"),
        (SIGHUP, 129, "terminal closed (SIGHUP)"),
    ]
    for (sig, code, label) in specs {
        signal(sig, SIG_IGN)
        let src = DispatchSource.makeSignalSource(signal: sig, queue: .main)
        src.setEventHandler {
            print("ABORT \(label)")
            cleanUp()
            exit(clipboardRestoreFailed ? 4 : code)
        }
        src.resume()
        signalSources.append(src)
    }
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

func exitCodeAfterCleanup(forAbort: Bool) -> Int32 {
    if clipboardRestoreFailed { return 4 }
    if failures > 0 { return 1 }
    return forAbort ? 3 : 0
}

func stop(_ why: String) -> Never {
    print("ABORT \(why)")
    cleanUp()
    exit(exitCodeAfterCleanup(forAbort: true))
}

func cleanUp() {
    if cleanedUpOnce { return }
    cleanedUpOnce = true

    // Never kill the app mid-paste: let an in-flight paste finish and restore the clipboard first.
    if pasteInFlight {
        pause(850)
        pasteInFlight = false
    }

    if let p = activeApp, p.isRunning { p.terminate(); p.waitUntilExit() }
    activeApp = nil
    if let p = activeStub, p.isRunning { p.terminate(); p.waitUntilExit() }
    activeStub = nil
    if let p = activePad, p.isRunning { p.terminate(); p.waitUntilExit() }
    activePad = nil

    // Close ONLY documents this run opened (without saving); NEVER quit TextEdit.
    for w in openedDocWindows {
        if let btn = attribute(w, kAXCloseButtonAttribute) {
            AXUIElementPerformAction(btn as! AXUIElement, kAXPressAction as CFString)
            pause(250)
            // If a save/delete sheet popped up on our own temp document, dismiss without saving.
            if let sheet = findRole(kAXSheetRole, in: w),
               let discard = findElement(in: sheet, where: {
                   let t = attribute($0, kAXTitleAttribute) as? String ?? ""
                   return t == "Delete" || t == "Revert Changes" || t == "Don’t Save" || t == "Don't Save"
               }) {
                AXUIElementPerformAction(discard, kAXPressAction as CFString)
                pause(200)
            }
        }
    }
    openedDocWindows.removeAll()
    activeDocWindow = nil

    restoreSavedClipboard()
}

// MARK: live system queries & unified guardAction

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

func securityPromptVisible() -> Bool {
    let apps = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.SecurityAgent")
    return apps.contains { !$0.isHidden && $0.isActive }
}

func frontPid() -> pid_t {
    pause(5)
    return NSWorkspace.shared.frontmostApplication?.processIdentifier ?? -1
}

var burstStart = 0.0
var awakeProc: Process?

func waitForQuiet() {
    let limit = now() + 600
    while true {
        let snap = GuardSnapshot(
            locked: locked(),
            securityPrompt: securityPromptVisible(),
            hidIdle: hidIdle(),
            personIdle: personIdle(),
            burstElapsed: 0,
            frontPid: 0,
            appPid: nil,
            ownerPid: 0,
            allowSettingsFocus: false,
            ownerFocusedWindowMatchesDoc: true,
            appFocusedWindowTitle: nil,
            target: .quietOnly
        )
        if evaluateGuard(snap) == .allow { break }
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

func guardAction(_ target: GuardTarget = .anyAllowedWindow) {
    let f = frontPid()
    let appPid = activeApp?.processIdentifier
    let docMatches: Bool = {
        guard let w = activeDocWindow else { return true }
        guard f == activeOwnerPid,
              let focused = attribute(AXUIElementCreateApplication(f), kAXFocusedWindowAttribute)
        else { return false }
        return CFEqual(focused, w)
    }()
    let appFocusedTitle: String? = {
        guard let pid = appPid,
              let focused = attribute(AXUIElementCreateApplication(pid), kAXFocusedWindowAttribute)
        else { return nil }
        return attribute(focused as! AXUIElement, kAXTitleAttribute) as? String
    }()
    let snap = GuardSnapshot(
        locked: locked(),
        securityPrompt: securityPromptVisible(),
        hidIdle: hidIdle(),
        personIdle: personIdle(),
        burstElapsed: now() - burstStart,
        frontPid: f,
        appPid: appPid,
        ownerPid: activeOwnerPid,
        allowSettingsFocus: allowSettingsFocus,
        ownerFocusedWindowMatchesDoc: docMatches,
        appFocusedWindowTitle: appFocusedTitle,
        target: target
    )
    if case .refuse(let why) = evaluateGuard(snap) {
        stop(why)
    }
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

func checkNoBuildsRunning() {
    if let reason = evaluateBuildGuard(runningBuildProcesses()) {
        stop(reason)
    }
}

// MARK: input synthesis (every action goes through `guardAction`)

let eventSource = CGEventSource(stateID: .privateState)
let keyCodes: [String: CGKeyCode] = [
    "a": 0, "b": 11, "c": 8, "p": 35, "q": 12, "v": 9, "x": 7, "z": 6, "1": 18,
    "return": 36, "esc": 53, "right": 124,
]

@discardableResult func postChord(
    _ modifiers: [(CGKeyCode, CGEventFlags)],
    _ code: CGKeyCode,
    gapMs: Int = 5,
    guardTarget: GuardTarget = .anyAllowedWindow
) -> UInt64 {
    guardAction(guardTarget)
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

func pressKey(_ name: String, command: Bool = false, guardTarget: GuardTarget = .anyAllowedWindow) {
    let code = keyCodes[name]!
    if command {
        postChord([(55, .maskCommand)], code, guardTarget: guardTarget)
    } else {
        postChord([], code, guardTarget: guardTarget)
    }
    pause(120)
}

func clickPoint(_ point: CGPoint, expectedOwner: pid_t) {
    guardAction(.anyAllowedWindow)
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

// MARK: Accessibility helpers (every mutation/press goes through `guardAction`)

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

func findButton(titled title: String, in root: AXUIElement) -> AXUIElement? {
    findElement(in: root, where: {
        let role = attribute($0, kAXRoleAttribute) as? String ?? ""
        let t = attribute($0, kAXTitleAttribute) as? String ?? ""
        let d = attribute($0, kAXDescriptionAttribute) as? String ?? ""
        return (role == kAXButtonRole || role == kAXMenuItemRole) && (t == title || d == title)
    })
}

func pressAX(_ element: AXUIElement, guardTarget: GuardTarget = .anyAllowedWindow) {
    guardAction(guardTarget)
    AXUIElementPerformAction(element, kAXPressAction as CFString)
    burstStart = now()
}

func raiseAX(_ window: AXUIElement, guardTarget: GuardTarget = .anyAllowedWindow) {
    guardAction(guardTarget)
    AXUIElementPerformAction(window, kAXRaiseAction as CFString)
    burstStart = now()
}

func appStrings(_ pid: pid_t) -> [String] {
    let axApp = AXUIElementCreateApplication(pid)
    var out: [String] = []
    for win in attribute(axApp, kAXWindowsAttribute) as? [AXUIElement] ?? [] {
        collectStrings(in: win, out: &out)
    }
    return out
}

/// Floating panel bounds only: excludes layer-0 windows (Settings/About) and layer-25 menu bar tray icons.
func panelBounds(_ pid: pid_t) -> CGRect? {
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
    for win in all {
        guard win[kCGWindowOwnerPID as String] as? Int32 == pid else { continue }
        let layer = win[kCGWindowLayer as String] as? Int ?? 0
        guard layer > 0 && layer < 20 else { continue }
        guard let dict = win[kCGWindowBounds as String],
              let rect = CGRect(dictionaryRepresentation: dict as! CFDictionary)
        else { continue }
        if rect.width >= 150 && rect.height >= 40 {
            return rect
        }
    }
    return nil
}

func settingsWindow(_ pid: pid_t) -> AXUIElement? {
    let axApp = AXUIElementCreateApplication(pid)
    return (attribute(axApp, kAXWindowsAttribute) as? [AXUIElement] ?? []).first {
        (attribute($0, kAXTitleAttribute) as? String ?? "") == "Fix My Words Settings"
    }
}

func pressPanelButton(_ pid: pid_t, title: String) -> Bool {
    let axApp = AXUIElementCreateApplication(pid)
    guard let btn = findButton(titled: title, in: axApp) else { return false }
    pressAX(btn)
    return true
}

func pressTrayQuit(_ pid: pid_t) -> Bool {
    guardAction(.anyAllowedWindow)
    let axApp = AXUIElementCreateApplication(pid)
    guard let bar = attribute(axApp, "AXExtrasMenuBar") else { return false }
    let items = attribute(bar as! AXUIElement, kAXChildrenAttribute) as? [AXUIElement] ?? []
    guard let statusItem = items.first else { return false }
    pressAX(statusItem)
    pause(150)
    guard let quitItem = findButton(titled: "Quit", in: statusItem) else { return false }
    pressAX(quitItem)
    return true
}

// MARK: log scanning (Test 9 & controls)

struct LeakScan {
    let missingLogs: [String]
    let filesChecked: Int
    let sawExpectedInT6: Bool
    let leaks: [String]
}

func scanLogs(
    in directory: String,
    requiredFiles: [String],
    expectedLogFile: String,
    expectedEvent: String,
    markers: [String]
) -> LeakScan {
    let fm = FileManager.default
    let missing = requiredFiles.filter { !fm.fileExists(atPath: (directory as NSString).appendingPathComponent($0)) }
    var sawExpected = false
    var leaks: [String] = []
    var checked = 0

    for name in requiredFiles {
        let path = (directory as NSString).appendingPathComponent(name)
        guard let content = try? String(contentsOfFile: path, encoding: .utf8) else { continue }
        checked += 1
        if name == expectedLogFile && content.contains(expectedEvent) {
            sawExpected = true
        }
        for m in markers where content.contains(m) {
            leaks.append("\(name):\(m.prefix(12))")
        }
    }
    return LeakScan(missingLogs: missing, filesChecked: checked, sawExpectedInT6: sawExpected, leaks: leaks)
}

final class EmptyProvider: NSObject, NSPasteboardItemDataProvider {
    func pasteboard(_ pasteboard: NSPasteboard?, item: NSPasteboardItem, provideDataForType type: NSPasteboard.PasteboardType) {
        // Intentionally provides nothing so `data(forType:)` returns nil.
    }
}

// MARK: stub, app, and document helpers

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
        if !data.isEmpty { line += String(decoding: data, as: UTF8.self) }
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

/// Opens a new TextEdit document ONLY if TextEdit is not already running; otherwise uses TestPad's "Pad".
func openFreshEditor(titlePrefix: String, initialText: String) -> (AXUIElement, AXUIElement, Bool) {
    let textEditAlreadyRunning = !NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.TextEdit").isEmpty
    if textEditAlreadyRunning {
        print("INFO TextEdit is already running; using TestPad instead of touching the person's TextEdit")
        let (pad1, _, _, wins) = openTestPad()
        focusPadWindow(wins["Pad"]!, area: pad1)
        setTextAndSelect(pad1, text: initialText, range: CFRange(location: 0, length: initialText.count))
        return (wins["Pad"]!, pad1, false)
    }

    guardAction(.quietOnly)
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("fmw-acc-\(UUID().uuidString)")
    try! FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    let file = dir.appendingPathComponent("\(titlePrefix).txt")
    try! initialText.write(to: file, atomically: true, encoding: .utf8)

    let cfg = NSWorkspace.OpenConfiguration()
    cfg.activates = true
    var done = false
    NSWorkspace.shared.open([file], withApplicationAt: URL(fileURLWithPath: "/System/Applications/TextEdit.app"),
                            configuration: cfg) { running, _ in
        activeOwnerPid = running?.processIdentifier ?? 0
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
    openedDocWindows.append(w)
    burstStart = now()
    guard until(3000, {
        frontPid() == activeOwnerPid
            && (attribute(AXUIElementCreateApplication(activeOwnerPid), kAXFocusedWindowAttribute)
                .map { CFEqual($0, w) } ?? false)
    }) else { stop("TextEdit document did not come to front") }
    return (w, a, true)
}

func setTextAndSelect(_ area: AXUIElement, text: String, range: CFRange) {
    guardAction(.anyAllowedWindow)
    AXUIElementSetAttributeValue(area, kAXValueAttribute as CFString, text as CFString)
    var r = range
    AXUIElementSetAttributeValue(area, kAXSelectedTextRangeAttribute as CFString, AXValueCreate(.cfRange, &r)!)
    burstStart = now()
    pause(100)
}

func readText(_ area: AXUIElement) -> String {
    attribute(area, kAXValueAttribute) as? String ?? "unreadable"
}

func readSelection(_ area: AXUIElement) -> String {
    attribute(area, kAXSelectedTextAttribute) as? String ?? "unreadable"
}

func openTestPad() -> (AXUIElement, AXUIElement, AXUIElement, [String: AXUIElement]) {
    guardAction(activeOwnerPid == 0 ? .quietOnly : .anyAllowedWindow)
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
    burstStart = now()
    return (areas["Pad"]!, areas["Second pad"]!, areas["Copy-only pad"]!, wins)
}

func focusPadWindow(_ win: AXUIElement, area: AXUIElement) {
    guardAction(.anyAllowedWindow)
    AXUIElementPerformAction(win, kAXRaiseAction as CFString)
    AXUIElementSetAttributeValue(win, kAXMainAttribute as CFString, kCFBooleanTrue)
    AXUIElementSetAttributeValue(area, kAXFocusedAttribute as CFString, kCFBooleanTrue)
    burstStart = now()
    let ok = until(2000) {
        attribute(AXUIElementCreateApplication(activeOwnerPid), kAXFocusedUIElementAttribute)
            .map { CFEqual($0, area) } ?? false
    }
    guard ok else { stop("could not focus TestPad window") }
}

func runFootprintMb(_ pid: pid_t) -> Double? {
    checkNoBuildsRunning()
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

func openSettingsVia401(_ app: Process, area: AXUIElement) -> AXUIElement {
    setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
    pressShortcut()
    guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("Open Settings") }) else {
        stop("401 panel with Open Settings button did not appear")
    }
    guard pressPanelButton(app.processIdentifier, title: "Open Settings") else {
        stop("Open Settings button not found in AX tree")
    }
    guard until(4000, { settingsWindow(app.processIdentifier) != nil }) else {
        stop("Fix My Words Settings window did not open")
    }
    return settingsWindow(app.processIdentifier)!
}

// MARK: modes

installSignalHandlers()

switch mode {
case "controls":
    // 1. Unified guard controls (uses the exact `evaluateGuard` function called by every real mode).
    let baseSnap = GuardSnapshot(
        locked: false, securityPrompt: false, hidIdle: 60, personIdle: 60, burstElapsed: 1,
        frontPid: 100, appPid: 200, ownerPid: 100, allowSettingsFocus: false,
        ownerFocusedWindowMatchesDoc: true, appFocusedWindowTitle: nil, target: .anyAllowedWindow
    )
    check("control-guard-allows-valid-window", evaluateGuard(baseSnap) == .allow, "allowed")

    // Wrong front app
    let wrongApp = GuardSnapshot(
        locked: false, securityPrompt: false, hidIdle: 60, personIdle: 60, burstElapsed: 1,
        frontPid: 999, appPid: 200, ownerPid: 100, allowSettingsFocus: false,
        ownerFocusedWindowMatchesDoc: true, appFocusedWindowTitle: nil, target: .anyAllowedWindow
    )
    check("control-guard-refuses-wrong-front-app", evaluateGuard(wrongApp) != .allow, "\(evaluateGuard(wrongApp))")

    // Wrong focused window inside TextEdit
    let wrongDoc = GuardSnapshot(
        locked: false, securityPrompt: false, hidIdle: 60, personIdle: 60, burstElapsed: 1,
        frontPid: 100, appPid: 200, ownerPid: 100, allowSettingsFocus: false,
        ownerFocusedWindowMatchesDoc: false, appFocusedWindowTitle: nil, target: .anyAllowedWindow
    )
    check("control-guard-refuses-wrong-doc-window", evaluateGuard(wrongDoc) != .allow, "\(evaluateGuard(wrongDoc))")

    // Cmd+Q without Settings in front (TextEdit in front)
    let cmdQTextEdit = GuardSnapshot(
        locked: false, securityPrompt: false, hidIdle: 60, personIdle: 60, burstElapsed: 1,
        frontPid: 100, appPid: 200, ownerPid: 100, allowSettingsFocus: true,
        ownerFocusedWindowMatchesDoc: true, appFocusedWindowTitle: "Fix My Words Settings", target: .settingsOnly
    )
    check("control-guard-refuses-cmdq-when-textedit-front", evaluateGuard(cmdQTextEdit) != .allow, "\(evaluateGuard(cmdQTextEdit))")

    // Cmd+Q when our app is front but About/Panel (not Settings) has focus
    let cmdQWrongTitle = GuardSnapshot(
        locked: false, securityPrompt: false, hidIdle: 60, personIdle: 60, burstElapsed: 1,
        frontPid: 200, appPid: 200, ownerPid: 100, allowSettingsFocus: true,
        ownerFocusedWindowMatchesDoc: true, appFocusedWindowTitle: "About Fix My Words", target: .settingsOnly
    )
    check("control-guard-refuses-cmdq-without-settings-focused", evaluateGuard(cmdQWrongTitle) != .allow, "\(evaluateGuard(cmdQWrongTitle))")

    // Cmd+Q allowed ONLY when our app is front and Settings is focused
    let cmdQOk = GuardSnapshot(
        locked: false, securityPrompt: false, hidIdle: 60, personIdle: 60, burstElapsed: 1,
        frontPid: 200, appPid: 200, ownerPid: 100, allowSettingsFocus: true,
        ownerFocusedWindowMatchesDoc: true, appFocusedWindowTitle: "Fix My Words Settings", target: .settingsOnly
    )
    check("control-guard-allows-cmdq-on-settings", evaluateGuard(cmdQOk) == .allow, "allowed")

    // Input during a burst, screen locked, not idle
    let midBurst = GuardSnapshot(
        locked: false, securityPrompt: false, hidIdle: 30, personIdle: 2, burstElapsed: 5,
        frontPid: 100, appPid: 200, ownerPid: 100, allowSettingsFocus: false,
        ownerFocusedWindowMatchesDoc: true, appFocusedWindowTitle: nil, target: .anyAllowedWindow
    )
    check("control-guard-refuses-input-during-burst", evaluateGuard(midBurst) != .allow, "\(evaluateGuard(midBurst))")

    let lockedSnap = GuardSnapshot(
        locked: true, securityPrompt: false, hidIdle: 60, personIdle: 60, burstElapsed: 0,
        frontPid: 0, appPid: nil, ownerPid: 0, allowSettingsFocus: false,
        ownerFocusedWindowMatchesDoc: true, appFocusedWindowTitle: nil, target: .quietOnly
    )
    check("control-guard-refuses-locked", evaluateGuard(lockedSnap) != .allow, "\(evaluateGuard(lockedSnap))")

    let notIdleSnap = GuardSnapshot(
        locked: false, securityPrompt: false, hidIdle: 5, personIdle: 5, burstElapsed: 0,
        frontPid: 0, appPid: nil, ownerPid: 0, allowSettingsFocus: false,
        ownerFocusedWindowMatchesDoc: true, appFocusedWindowTitle: nil, target: .quietOnly
    )
    check("control-guard-refuses-not-idle", evaluateGuard(notIdleSnap) != .allow, "\(evaluateGuard(notIdleSnap))")

    check("control-build-guard-catches-cargo", evaluateBuildGuard(["1234 cargo build"]) != nil, "cargo caught")

    // 2. Private, named pasteboard controls (never touches NSPasteboard.general).
    let priv = NSPasteboard.withUniqueName()
    defer { priv.releaseGlobally() }

    // 2a. Image + multi-item save and byte-verified restore.
    let imgItem = NSPasteboardItem()
    imgItem.setData(samplePngData, forType: .png)
    let txtItem = NSPasteboardItem()
    txtItem.setData(Data("hello".utf8), forType: .string)
    priv.clearContents()
    priv.writeObjects([imgItem, txtItem])
    if case .saved(let vault) = ClipboardVault.save(from: priv) {
        priv.clearContents()
        priv.setString("overwritten", forType: .string)
        vault.noteOwnWriteCount(priv.changeCount)
        let res = vault.restore()
        let gotPng = priv.pasteboardItems?.first?.data(forType: .png)
        let gotTxt = priv.pasteboardItems?.last?.data(forType: .string)
        check("control-vault-image-and-multi-item-roundtrip",
              !res.isFailure && gotPng == samplePngData && gotTxt == Data("hello".utf8), "\(res)")
    } else {
        check("control-vault-image-and-multi-item-roundtrip", false, "save failed")
    }

    // 2b. Empty pasteboard round-trip.
    priv.clearContents()
    if case .saved(let emptyVault) = ClipboardVault.save(from: priv) {
        priv.clearContents()
        priv.setString("temp", forType: .string)
        emptyVault.noteOwnWriteCount(priv.changeCount)
        let res = emptyVault.restore()
        check("control-vault-empty-roundtrip", !res.isFailure && (priv.pasteboardItems ?? []).isEmpty, "\(res)")
    } else {
        check("control-vault-empty-roundtrip", false, "empty save failed")
    }

    // 2c. Concealed password refused without reading further.
    let pwItem = NSPasteboardItem()
    pwItem.setData(Data(), forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType"))
    pwItem.setData(Data("secret".utf8), forType: .string)
    priv.clearContents()
    priv.writeObjects([pwItem])
    let isConcealed: Bool = { if case .concealed = ClipboardVault.save(from: priv) { return true }; return false }()
    check("control-vault-rejects-concealed", isConcealed, "concealed refused")

    // 2d. Unreadable item refused.
    let provider = EmptyProvider()
    let badItem = NSPasteboardItem()
    badItem.setDataProvider(provider, forTypes: [.png])
    priv.clearContents()
    priv.writeObjects([badItem])
    let isUnreadable: Bool = { if case .unreadable = ClipboardVault.save(from: priv) { return true }; return false }()
    check("control-vault-rejects-unreadable", isUnreadable, "unreadable refused")

    // 2e. Clipboard changed by someone else -> left untouched AND reported as FAIL (`isFailure == true`).
    let imgItem2 = NSPasteboardItem()
    imgItem2.setData(samplePngData, forType: .png)
    priv.clearContents()
    priv.writeObjects([imgItem2])
    if case .saved(let extVault) = ClipboardVault.save(from: priv) {
        priv.clearContents()
        priv.setString("newer-external", forType: .string)
        let res = extVault.restore()
        let leftAlone = priv.string(forType: .string) == "newer-external"
        check("control-vault-external-change-left-alone-and-is-fail",
              res.isFailure && leftAlone, "\(res)")
    } else {
        check("control-vault-external-change-left-alone-and-is-fail", false, "save failed")
    }

    // 2f. Failed put-back is reported as FAIL.
    check("control-vault-failed-restore-is-fail",
          VaultRestoreResult.failed("simulated").isFailure, "failed restore isFailure=true")

    // 3. Test 9 log completeness & leak scanner controls.
    let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("fmw-ctrl-\(UUID().uuidString)")
    try! FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
    let missingScan = scanLogs(
        in: tmp.path, requiredFiles: requiredLogsForT9,
        expectedLogFile: "t6-unsafe-clipboard.stderr.log", expectedEvent: "clipboard.unsafe",
        markers: ["sk-or-stub"]
    )
    check("control-t9-rejects-missing-logs", !missingScan.missingLogs.isEmpty && !missingScan.sawExpectedInT6,
          "missing=\(missingScan.missingLogs.count)")

    for name in requiredLogsForT9 {
        let content = name == "t6-unsafe-clipboard.stderr.log"
            ? "1000 clipboard.unsafe\n1001 leak sk-or-stub \(markerSentence) \(markerTitle) \(markerKey1)\n"
            : "1000 ok\n"
        try! content.write(to: tmp.appendingPathComponent(name), atomically: true, encoding: .utf8)
    }
    let leakScan = scanLogs(
        in: tmp.path, requiredFiles: requiredLogsForT9,
        expectedLogFile: "t6-unsafe-clipboard.stderr.log", expectedEvent: "clipboard.unsafe",
        markers: [markerKey1, "sk-or-stub", markerSentence, markerTitle]
    )
    check("control-t9-catches-all-markers",
          leakScan.missingLogs.isEmpty && leakScan.sawExpectedInT6 && leakScan.leaks.count == 4,
          "leaks=\(leakScan.leaks.count)")

    // 4. Ctrl-C (SIGINT) and failed restore (exit 4) end the whole `run-app.sh` script without starting mode 2.
    let runAppSh = URL(fileURLWithPath: logDir).appendingPathComponent("run-app-path.txt")
    let scriptPath: String? = {
        if let p = try? String(contentsOf: runAppSh, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines),
           FileManager.default.fileExists(atPath: p) { return p }
        let envPath = ProcessInfo.processInfo.environment["FMW_RUN_APP_SH"]
        if let p = envPath, FileManager.default.fileExists(atPath: p) { return p }
        return nil
    }()
    if let scriptPath {
        // 4a. Stand-in exits 130 (Ctrl-C) on mode1 -> run-app.sh must exit 130 and NEVER run mode2.
        let ctrlDir = FileManager.default.temporaryDirectory.appendingPathComponent("fmw-ctrl-sh-\(UUID().uuidString)")
        try! FileManager.default.createDirectory(at: ctrlDir, withIntermediateDirectories: true)
        let standIn = ctrlDir.appendingPathComponent("standin.sh")
        let ranLog = ctrlDir.appendingPathComponent("ran.txt")
        let standInBody = """
        #!/bin/sh
        echo "$5" >> "\(ranLog.path)"
        if [ "$5" = "mode1" ]; then
            echo "ABORT interrupted by Ctrl-C (SIGINT)"
            exit 130
        fi
        exit 0
        """
        try! standInBody.write(to: standIn, atomically: true, encoding: .utf8)
        try! FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: standIn.path)

        let out1 = ctrlDir.appendingPathComponent("out-sigint")
        let sh1 = Process()
        sh1.executableURL = URL(fileURLWithPath: "/bin/sh")
        sh1.arguments = [scriptPath, out1.path, "mode1", "mode2"]
        var env1 = ProcessInfo.processInfo.environment
        env1["FMW_TEST_STANDIN_DRIVER"] = standIn.path
        sh1.environment = env1
        sh1.standardOutput = Pipe()
        sh1.standardError = Pipe()
        try! sh1.run()
        sh1.waitUntilExit()
        let ran1 = (try? String(contentsOf: ranLog, encoding: .utf8)) ?? ""
        check("control-ctrl-c-stops-whole-runner",
              sh1.terminationStatus == 130 && ran1.trimmingCharacters(in: .whitespacesAndNewlines) == "mode1",
              "exit=\(sh1.terminationStatus) ran=\(ran1.trimmingCharacters(in: .whitespacesAndNewlines))")

        // 4b. Stand-in exits 4 (clipboard not put back) on mode1 -> run-app.sh must NOT retry and must stop before mode2.
        let ranLog2 = ctrlDir.appendingPathComponent("ran2.txt")
        let standIn2 = ctrlDir.appendingPathComponent("standin-clipfail.sh")
        let standInBody2 = """
        #!/bin/sh
        echo "$5" >> "\(ranLog2.path)"
        echo "FAIL clipboard-restore: original clipboard was NOT put back"
        exit 4
        """
        try! standInBody2.write(to: standIn2, atomically: true, encoding: .utf8)
        try! FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: standIn2.path)

        let out2 = ctrlDir.appendingPathComponent("out-clipfail")
        let sh2 = Process()
        sh2.executableURL = URL(fileURLWithPath: "/bin/sh")
        sh2.arguments = [scriptPath, out2.path, "mode1", "mode2"]
        var env2 = ProcessInfo.processInfo.environment
        env2["FMW_TEST_STANDIN_DRIVER"] = standIn2.path
        sh2.environment = env2
        sh2.standardOutput = Pipe()
        sh2.standardError = Pipe()
        try! sh2.run()
        sh2.waitUntilExit()
        let ran2 = (try? String(contentsOf: ranLog2, encoding: .utf8)) ?? ""
        check("control-failed-restore-never-retries-and-stops-runner",
              sh2.terminationStatus != 0 && ran2.trimmingCharacters(in: .whitespacesAndNewlines) == "mode1",
              "exit=\(sh2.terminationStatus) ran=\(ran2.trimmingCharacters(in: .whitespacesAndNewlines))")
    } else {
        check("control-ctrl-c-stops-whole-runner", false, "FMW_RUN_APP_SH not provided")
    }

case "t9-leaks":
    let scan = scanLogs(
        in: logDir,
        requiredFiles: requiredLogsForT9,
        expectedLogFile: "t6-unsafe-clipboard.stderr.log",
        expectedEvent: "clipboard.unsafe",
        markers: [markerKey1, markerKey2, "sk-or-stub", markerSentence, markerTitle]
    )
    check("test9-all-required-logs-present", scan.missingLogs.isEmpty, "missing=\(scan.missingLogs)")
    check("test9-expected-log-present", scan.sawExpectedInT6, "files=\(scan.filesChecked) saw_clipboard_unsafe=\(scan.sawExpectedInT6)")
    check("test9-no-sensitive-leaks", scan.leaks.isEmpty, "leaks=\(scan.leaks)")

default:
    guard AXIsProcessTrusted() else { print("ABORT no Accessibility permission"); exit(3) }
    _ = NSApplication.shared
    // High 1: wait for a quiet Mac FIRST, then save the clipboard!
    waitForQuiet()
    saveInitialClipboard()

    switch mode {
    case "t1-fix":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t1-fix.stderr.log")
        let (_, area, _) = openFreshEditor(titlePrefix: "fmw-t1-\(ProcessInfo.processInfo.processIdentifier)", initialText: "alpha teh cat omega")
        setTextAndSelect(area, text: "alpha teh cat omega", range: CFRange(location: 6, length: 7))
        pressShortcut()
        let shown = until(5000) { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }
        check("test1-editor-review-shown", shown, "panel=\(panelBounds(app.processIdentifier) != nil)")
        pasteInFlight = true
        pressKey("return")
        let closed = until(3000) { panelBounds(app.processIdentifier) == nil }
        pause(800)
        pasteInFlight = false
        clipboardVault?.acceptCountIfMatchesOriginal()
        check("test1-editor-replaced-only-selection", closed && readText(area) == "alpha the cat omega", "text=\(readText(area))")

        let (_, _, copyOnly, wins) = openTestPad()
        focusPadWindow(wins["Copy-only pad"]!, area: copyOnly)
        setTextAndSelect(copyOnly, text: "alpha teh cat omega", range: CFRange(location: 6, length: 7))
        pressShortcut()
        let shownPad = until(5000) { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }
        check("test1-copypad-review-shown", shownPad, "panel=\(panelBounds(app.processIdentifier) != nil)")
        pasteInFlight = true
        pressKey("return")
        let closedPad = until(3000) { panelBounds(app.processIdentifier) == nil }
        pause(800)
        pasteInFlight = false
        clipboardVault?.acceptCountIfMatchesOriginal()
        check("test1-copypad-replaced-only-selection", closedPad && readText(copyOnly) == "alpha the cat omega", "text=\(readText(copyOnly))")

    case "t2-keys":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t2-keys.stderr.log")
        let (win, area, _) = openFreshEditor(titlePrefix: "fmw-t2-\(ProcessInfo.processInfo.processIdentifier)", initialText: "alpha teh cat omega")
        setTextAndSelect(area, text: "alpha teh cat omega", range: CFRange(location: 6, length: 7))
        pressShortcut()
        let shown = until(5000) { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }
        check("test2-panel-opens", shown, "panel=\(shown)")
        pause(200)
        pressKey("a")
        pressKey("1")
        check("test2-editor-active-selection-intact",
              frontPid() == activeOwnerPid && readSelection(area) == "teh cat" && readText(area) == "alpha teh cat omega",
              "sel=\(readSelection(area)) text=\(readText(area))")
        // Prove keys reach the panel (not the editor): Cmd+C in panel copies "the cat" (fixed) and closes panel.
        pressKey("c", command: true)
        let closedByCopy = until(2000) { panelBounds(app.processIdentifier) == nil }
        let copiedByPanel = NSPasteboard.general.string(forType: .string)
        let matchedPanelCopy = clipboardVault?.acceptCountIfMatches(string: "the cat") ?? false
        check("test2-keys-reached-panel", closedByCopy && matchedPanelCopy, "closed=\(closedByCopy) got_fixed=\(copiedByPanel == "the cat")")

        // Test 2b: click document (fail loudly if window geometry unavailable), reopen, prove keys reach panel only.
        var posVal: CFTypeRef?
        var sizeVal: CFTypeRef?
        var pos = CGPoint.zero
        var size = CGSize.zero
        guard AXUIElementCopyAttributeValue(win, kAXPositionAttribute as CFString, &posVal) == .success,
              AXUIElementCopyAttributeValue(win, kAXSizeAttribute as CFString, &sizeVal) == .success,
              AXValueGetValue(posVal as! AXValue, .cgPoint, &pos),
              AXValueGetValue(sizeVal as! AXValue, .cgSize, &size)
        else { stop("could not read document window bounds for test 2b click") }
        clickPoint(CGPoint(x: pos.x + 60, y: pos.y + 60), expectedOwner: activeOwnerPid)
        setTextAndSelect(area, text: "alpha teh cat omega", range: CFRange(location: 6, length: 7))
        pressShortcut()
        let shown2b = until(5000) { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }
        pause(200)
        pressKey("q")
        check("test2b-reopen-doc-unchanged", shown2b && readText(area) == "alpha teh cat omega", "text=\(readText(area))")
        pressKey("c", command: true)
        let closed2b = until(2000) { panelBounds(app.processIdentifier) == nil }
        let copied2b = clipboardVault?.acceptCountIfMatches(string: "the cat") ?? false
        check("test2b-keys-reached-panel", closed2b && copied2b, "closed=\(closed2b) got_fixed=\(copied2b)")

        // Test 3: reopen, Esc closes panel, typing x replaces selection with no click.
        setTextAndSelect(area, text: "alpha teh cat omega", range: CFRange(location: 6, length: 7))
        pressShortcut()
        _ = until(5000) { panelBounds(app.processIdentifier) != nil }
        pause(200)
        pressKey("esc")
        let closed3 = until(2000) { panelBounds(app.processIdentifier) == nil }
        pause(150)
        pressKey("x")
        check("test3-esc-and-type-no-click", closed3 && readText(area) == "alpha x omega", "closed=\(closed3) text=\(readText(area))")

    case "t4-refused":
        let origin = startStub(delayMs: 700)
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t4-refused.stderr.log")
        let (pad1, pad2, _, wins) = openTestPad()
        focusPadWindow(wins["Pad"]!, area: pad1)
        setTextAndSelect(pad1, text: "teh cat", range: CFRange(location: 0, length: 7))
        focusPadWindow(wins["Second pad"]!, area: pad2)
        setTextAndSelect(pad2, text: "second", range: CFRange(location: 6, length: 0))
        focusPadWindow(wins["Pad"]!, area: pad1)
        pressKey("a", command: true)
        pressShortcut()
        guard until(3000, { panelBounds(app.processIdentifier) != nil }) else { stop("panel did not open") }

        // Move to Second pad while fix is streaming.
        pause(200)
        focusPadWindow(wins["Second pad"]!, area: pad2)
        pressKey("right")
        let reviewReady = until(6000) { appStrings(app.processIdentifier).contains("Replace") }
        check("test4-review-ready-after-switch", reviewReady, "has_replace=\(reviewReady)")

        // High 4: accept by pressing the Replace button (not Return in Second pad), then wait for Replace to go
        // and "Nothing was pasted" to appear.
        pasteInFlight = true
        let pressedReplace = pressPanelButton(app.processIdentifier, title: "Replace")
        let refusedShown = until(4000) {
            let strs = appStrings(app.processIdentifier)
            return panelBounds(app.processIdentifier) != nil
                && !strs.contains("Replace")
                && strs.contains(where: { $0.contains("Nothing was pasted") })
                && strs.contains("Copy")
        }
        pause(250)
        pasteInFlight = false
        clipboardVault?.acceptCountIfMatchesOriginal()
        check("test4-second-window-unchanged-refusal-shown",
              pressedReplace && refusedShown && readText(pad2) == "second" && readText(pad1) == "teh cat",
              "pressed=\(pressedReplace) refused=\(refusedShown) pad2=\(readText(pad2)) pad1=\(readText(pad1))")

        // Test 13: refused panel did not take keyboard -> typing stays in Second pad; click panel + Esc closes it.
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
        let (_, area, _) = openFreshEditor(titlePrefix: "fmw-t5-\(ProcessInfo.processInfo.processIdentifier)", initialText: "alpha teh cat omega")

        func runFixChecking(_ label: String, type: NSPasteboard.PasteboardType, data: Data) {
            writeTestClipboard(type: type, data: data)
            setTextAndSelect(area, text: "alpha teh cat omega", range: CFRange(location: 6, length: 7))
            pressShortcut()
            guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("Replace") }) else {
                check("test5-\(label)", false, "review did not appear")
                return
            }
            pasteInFlight = true
            pressKey("return")
            _ = until(3000) { panelBounds(app.processIdentifier) == nil }
            pause(850)
            pasteInFlight = false
            let restored = NSPasteboard.general.data(forType: type)
            let matched = clipboardVault?.acceptCountIfMatches(type: type, data: data) ?? false
            check("test5-\(label)", readText(area) == "alpha the cat omega" && restored == data && matched,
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
        let (_, area, _) = openFreshEditor(titlePrefix: "fmw-t6-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")

        let hugeSize = 50 * 1024 * 1024 + 1
        let hugePng = Data(repeating: 0x42, count: hugeSize)
        writeTestClipboard(type: .png, data: hugePng)
        let countBefore = NSPasteboard.general.changeCount

        setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        pressShortcut()
        guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("Replace") }) else {
            stop("review panel did not open for test 6")
        }
        // High 4: click Replace, wait for Replace to go AND "Nothing was pasted" to appear, then pause to ensure no late paste.
        let pressedReplace = pressPanelButton(app.processIdentifier, title: "Replace")
        let refusedShown = until(4000) {
            let strs = appStrings(app.processIdentifier)
            return panelBounds(app.processIdentifier) != nil
                && !strs.contains("Replace")
                && strs.contains(where: { $0.contains("Nothing was pasted") })
                && strs.contains("Copy")
        }
        pause(400)
        let pb = NSPasteboard.general
        let unchanged = pb.changeCount == countBefore && (pb.data(forType: .png)?.count ?? 0) == hugeSize
        check("test6-huge-image-refuses-paste",
              pressedReplace && refusedShown && unchanged && readText(area) == "teh cat",
              "pressed=\(pressedReplace) refused=\(refusedShown) clip_unchanged=\(unchanged) text=\(readText(area))")
        pressKey("esc")
        pause(200)

    case "t7-errors":
        let origin = startStub()
        let (_, area, _) = openFreshEditor(titlePrefix: markerTitle, initialText: markerSentence)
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
            check("test7-\(route)", ok, "matched=\(ok)")
            pressKey("esc")
            pause(200)
            app.terminate()
            app.waitUntilExit()
        }

    case "t8-keychain":
        let origin = startStub()
        let (_, area, _) = openFreshEditor(titlePrefix: "fmw-t8-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")

        func settingsCycle(step: String, expectBefore: String, setKey: String?, remove: Bool, expectAfter: String) {
            allowSettingsFocus = true
            let app = startApp(baseUrl: "\(origin)/http-401/api/v1", logName: "t8-\(step).stderr.log")
            let sw = openSettingsVia401(app, area: area)
            var strs: [String] = []
            collectStrings(in: sw, out: &strs)
            // Low finding: stop if a key is already saved for the test app; never delete an existing key.
            if step == "save" && strs.contains("Key saved") {
                stop("a key is already saved for Fix My Words POC; refusing to overwrite or remove it")
            }
            check("test8-\(step)-before", strs.contains(expectBefore), "want=\(expectBefore)")

            if let newKey = setKey {
                guard let field = findElement(in: sw, where: {
                    let r = attribute($0, kAXRoleAttribute) as? String ?? ""
                    return r == kAXTextFieldRole || r == "AXSecureTextField"
                }) else {
                    check("test8-\(step)-field", false, "key field not found")
                    app.terminate(); app.waitUntilExit(); allowSettingsFocus = false; return
                }
                guardAction(.anyAllowedWindow)
                AXUIElementSetAttributeValue(field, kAXFocusedAttribute as CFString, kCFBooleanTrue)
                AXUIElementSetAttributeValue(field, kAXValueAttribute as CFString, newKey as CFString)
                burstStart = now()
                pause(150)
                if let saveBtn = findButton(titled: "Save", in: sw) {
                    pressAX(saveBtn)
                } else {
                    pressKey("return")
                }
                // Medium 6: prove Save actually ran and succeeded (field cleared + Save disabled + Key saved).
                let savedCleared = until(3000) {
                    let val = attribute(field, kAXValueAttribute) as? String ?? ""
                    let btnEnabled = findButton(titled: "Save", in: sw)
                        .flatMap { attribute($0, kAXEnabledAttribute) as? Bool } ?? false
                    var s: [String] = []
                    collectStrings(in: sw, out: &s)
                    return val.isEmpty && !btnEnabled && s.contains(expectAfter)
                }
                check("test8-\(step)-after", savedCleared, "want=\(expectAfter) field_cleared=\(savedCleared)")
            } else if remove {
                guard let remBtn = findButton(titled: "Remove", in: sw) else {
                    check("test8-\(step)-remove-btn", false, "Remove button not found")
                    app.terminate(); app.waitUntilExit(); allowSettingsFocus = false; return
                }
                pressAX(remBtn)
                let afterOk = until(3000) {
                    var s: [String] = []
                    collectStrings(in: sw, out: &s)
                    return s.contains(expectAfter)
                }
                check("test8-\(step)-after", afterOk, "want=\(expectAfter)")
            } else {
                let afterOk = until(2000) {
                    var s: [String] = []
                    collectStrings(in: sw, out: &s)
                    return s.contains(expectAfter)
                }
                check("test8-\(step)-after", afterOk, "want=\(expectAfter)")
            }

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
        checkNoBuildsRunning()
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t10-measure.stderr.log")
        pause(3000)
        let memIdleBefore = runFootprintMb(app.processIdentifier)
        check("test10-memory-idle-before", (memIdleBefore ?? 999) < 135.0,
              String(format: "phys_footprint=%.2f MB", memIdleBefore ?? -1))

        let (_, area, _) = openFreshEditor(titlePrefix: "fmw-t10-\(ProcessInfo.processInfo.processIdentifier)", initialText: "teh cat")
        setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        pressShortcut()
        let openedReview = until(5000) { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("the cat") }
        pause(2000)
        let memOpen = runFootprintMb(app.processIdentifier)
        check("test10-memory-panel-open", openedReview && memOpen != nil, String(format: "phys_footprint=%.2f MB", memOpen ?? -1))
        pressKey("esc")
        let closedReview = until(2000) { panelBounds(app.processIdentifier) == nil }
        check("test10-memory-panel-closed", closedReview, "closed=\(closedReview)")
        pause(3000)
        let memIdleAfter = runFootprintMb(app.processIdentifier)
        check("test10-memory-idle-after", (memIdleAfter ?? 999) < 135.0,
              String(format: "phys_footprint=%.2f MB", memIdleAfter ?? -1))

        func measureOpenings(_ label: String, prepare: () -> Void) {
            var ms: [Double] = []
            for round in 1...20 {
                checkNoBuildsRunning()
                guard panelBounds(app.processIdentifier) == nil else {
                    check("test10-timing-\(label)", false, "panel still visible before round \(round)")
                    return
                }
                prepare()
                let t0 = pressShortcut()
                let opened = until(3000) { panelBounds(app.processIdentifier) != nil }
                let elapsed = Double(nowUs() - t0) / 1000.0
                if !opened {
                    check("test10-timing-\(label)", false, "panel did not open on round \(round)")
                    return
                }
                ms.append(elapsed)
                pause(150)
                pressKey("esc")
                // Medium 6: if Esc fails to close the panel, fail loudly instead of timing next round at ~0 ms.
                guard until(2000, { panelBounds(app.processIdentifier) == nil }) else {
                    check("test10-timing-\(label)", false, "Esc did not close panel on round \(round)")
                    return
                }
                pause(150)
                clipboardVault?.acceptCountIfMatchesOriginal()
            }
            ms.sort()
            let median = (ms[9] + ms[10]) / 2.0
            let worst = ms[19]
            check("test10-timing-\(label)", worst < 300.0,
                  String(format: "rounds=20 median=%.1f ms worst=%.1f ms", median, worst))
        }

        measureOpenings("editor-ax") {
            setTextAndSelect(area, text: "teh cat", range: CFRange(location: 0, length: 7))
        }
        let (_, _, copyOnly, wins) = openTestPad()
        measureOpenings("copypad-copy") {
            focusPadWindow(wins["Copy-only pad"]!, area: copyOnly)
            setTextAndSelect(copyOnly, text: "teh cat", range: CFRange(location: 0, length: 7))
            pressKey("a", command: true)
        }

    case "t11-quit":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t11-quit-paste.stderr.log")
        let (_, area, _) = openFreshEditor(titlePrefix: "fmw-t11-\(ProcessInfo.processInfo.processIdentifier)", initialText: "alpha teh cat omega")

        writeTestClipboard(string: "BEFORE-QUIT-RESTORE")
        setTextAndSelect(area, text: "alpha teh cat omega", range: CFRange(location: 6, length: 7))
        pressShortcut()
        guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("Replace") }) else {
            stop("review panel did not open for test 11")
        }
        pasteInFlight = true
        pressKey("return")
        pause(150)
        let clickedQuit = pressTrayQuit(app.processIdentifier)
        let exited = until(3000) { !app.isRunning }
        pasteInFlight = false
        let clipMatched = clipboardVault?.acceptCountIfMatches(string: "BEFORE-QUIT-RESTORE") ?? false
        let pastedOk = readText(area) == "alpha the cat omega"
        // Medium 6: confirm the paste ACTUALLY happened AND the clipboard was restored AND the process exited.
        check("test11-quit-during-paste-restores-clipboard",
              clickedQuit && exited && pastedOk && clipMatched,
              "tray_quit=\(clickedQuit) exited=\(exited) pasted=\(pastedOk) clip_restored=\(clipMatched)")

        // Part B (High 2): Cmd+Q sent ONLY when our app is frontmost AND Settings has the keyboard.
        allowSettingsFocus = true
        let app2 = startApp(baseUrl: "\(origin)/http-401/api/v1", logName: "t11-cmdq.stderr.log")
        let sw = openSettingsVia401(app2, area: area)
        raiseAX(sw)
        let settingsFocused = until(2000) {
            frontPid() == app2.processIdentifier
                && (attribute(AXUIElementCreateApplication(app2.processIdentifier), kAXFocusedWindowAttribute)
                    .flatMap { attribute($0 as! AXUIElement, kAXTitleAttribute) as? String } == "Fix My Words Settings")
        }
        guard settingsFocused else { stop("Settings did not take focus before Cmd+Q") }
        pressKey("q", command: true, guardTarget: .settingsOnly)
        pause(500)
        check("test11-cmd-q-does-not-quit", app2.isRunning, "running=\(app2.isRunning)")
        _ = pressTrayQuit(app2.processIdentifier)
        let exited2 = until(3000) { !app2.isRunning }
        check("test11-tray-quit-stops-app", exited2, "exited=\(exited2)")
        allowSettingsFocus = false

    case "t12-second-press":
        let origin = startStub()
        let app = startApp(baseUrl: "\(origin)/echo/api/v1", logName: "t12-second-press.stderr.log")
        let (_, area, _) = openFreshEditor(titlePrefix: "fmw-t12-\(ProcessInfo.processInfo.processIdentifier)", initialText: "alpha teh cat omega")
        setTextAndSelect(area, text: "alpha teh cat omega", range: CFRange(location: 6, length: 7))
        pressShortcut()
        guard until(5000, { panelBounds(app.processIdentifier) != nil && appStrings(app.processIdentifier).contains("Replace") }) else {
            stop("review panel did not open for test 12")
        }
        pasteInFlight = true
        let tAccept = nowUs()
        pressKey("return")
        let hidForPaste = until(400) { panelBounds(app.processIdentifier) == nil }
        let tSecond = pressShortcut()
        let gapMs = Double(tSecond - tAccept) / 1000.0
        pause(1200)
        pasteInFlight = false
        clipboardVault?.acceptCountIfMatchesOriginal()
        check("test12-second-press-during-paste-ignored",
              hidForPaste && gapMs < 550.0 && readText(area) == "alpha the cat omega" && panelBounds(app.processIdentifier) == nil,
              String(format: "hid=%@ gap=%.0fms text=%@ panel_visible=%@",
                     "\(hidForPaste)", gapMs, readText(area), "\(panelBounds(app.processIdentifier) != nil)"))

    default:
        break
    }
}

cleanUp()
print("DONE \(failures) failed")
exit(exitCodeAfterCleanup(forAbort: false))
