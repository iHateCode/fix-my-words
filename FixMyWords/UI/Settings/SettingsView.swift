import AppKit
import SwiftUI
import KeyboardShortcuts
import FixMyWordsCore

/// The Settings tabs, as icons in the window's toolbar. SwiftUI only draws them that way inside a `Settings` scene;
/// in our own window a `TabView` falls back to a boxed tab control pressed against the title bar.
@MainActor
func makeSettingsTabs(coordinator: AppCoordinator, size: NSSize) -> NSTabViewController {
    let tabs = NSTabViewController()
    tabs.tabStyle = .toolbar
    tabs.canPropagateSelectedChildViewControllerTitle = false   // keep the window's own title
    func add(_ label: String, _ symbol: String, _ view: some View) {
        let host = NSHostingController(rootView: view)
        host.sizingOptions = []     // the window sets the size, so it stays resizable and doesn't jump between tabs
        host.view.setFrameSize(size)
        let item = NSTabViewItem(viewController: host)
        item.label = label
        item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)
        tabs.addTabViewItem(item)
    }
    add("General", "gearshape", GeneralSettingsView(coordinator: coordinator))
    add("AI", "sparkles", AISettingsView(keychain: coordinator.keychain))
    add("Commands", "list.bullet", CommandsSettingsView(coordinator: coordinator))
    return tabs
}

/// Every recorder refuses a shortcut already used by the main hotkey or by another command.
@MainActor
func hotkeyClashCheck(for name: KeyboardShortcuts.Name, commands: [Command])
    -> (KeyboardShortcuts.Shortcut) -> KeyboardShortcuts.ValidationResult {
    { shortcut in
        if name != .openCommandList, KeyboardShortcuts.getShortcut(for: .openCommandList) == shortcut {
            return .disallow(reason: "This shortcut already opens the command list.")
        }
        if let other = commands.first(where: {
            KeyboardShortcuts.Name.command($0.id) != name && KeyboardShortcuts.getShortcut(for: .command($0.id)) == shortcut
        }) {
            return .disallow(reason: "This shortcut is already used by “\(other.name)”.")
        }
        return .allow
    }
}
