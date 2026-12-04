import Foundation

/// Reads the files kept in the repo's `shared/` folder, which the Windows app loads too.
/// The package can only bundle files inside its own folder, so `Resources/` holds committed copies;
/// `SharedFilesTests` fails if a copy differs from `shared/`.
enum SharedResources {
    static func text(_ name: String) -> String {
        guard let url = Bundle.module.url(forResource: name, withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8)
        else { fatalError("Missing bundled file \(name).txt") }
        return text
    }
}
