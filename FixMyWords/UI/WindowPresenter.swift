import AppKit
import SwiftUI

/// Owns the Settings and History windows. A menu-bar-only app has to bring itself forward,
/// or its windows open behind the app the user is in.
@MainActor
final class WindowPresenter {
    private unowned let coordinator: AppCoordinator
    private var settingsWindow: NSWindow?
    private var historyWindow: NSWindow?

    init(coordinator: AppCoordinator) { self.coordinator = coordinator }

    func showSettings() {
        let size = NSSize(width: 620, height: 520)
        settingsWindow = show(settingsWindow, title: "Fix My Words Settings", identifier: "settings", size: size) {
            makeSettingsTabs(coordinator: coordinator, size: size)
        }
    }

    func showHistory() {
        historyWindow = show(historyWindow, title: "History", identifier: "history") {
            NSHostingController(rootView: HistoryView(store: coordinator.history))
        }
    }

    /// `size` is for content that doesn't size the window itself; the window can't shrink below it.
    private func show(_ existing: NSWindow?, title: String, identifier: String, size: NSSize? = nil,
                      content: () -> NSViewController) -> NSWindow {
        let window = existing ?? {
            let window = NSWindow(contentViewController: content())
            window.title = title
            window.identifier = NSUserInterfaceItemIdentifier(identifier)
            window.styleMask.insert(.resizable)
            window.toolbarStyle = .preference   // only Settings has a toolbar: its tabs
            if let size {
                window.contentMinSize = size
                window.setContentSize(size)
            }
            window.isReleasedWhenClosed = false
            window.center()
            return window
        }()
        NSApp.activate()
        window.makeKeyAndOrderFront(nil)
        return window
    }
}
