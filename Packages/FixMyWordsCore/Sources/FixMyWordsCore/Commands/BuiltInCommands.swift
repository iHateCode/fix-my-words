import Foundation

public enum BuiltInCommands {
    // Fixed ids, so a built-in's hotkey ("command-<uuid>") survives a relaunch before the list is first saved.
    // The commands live in shared/commands.json, which the Windows app loads too.
    public static let all: [Command] = {
        guard let file = try? JSONDecoder().decode(CommandFile.self, from: SharedResources.data("commands", "json"))
        else { fatalError("commands.json is not a valid command file") }
        return file.commands
    }()

    public static func defaultCommand(for builtInID: String) -> Command? {
        all.first { $0.builtInID == builtInID }
    }
}
