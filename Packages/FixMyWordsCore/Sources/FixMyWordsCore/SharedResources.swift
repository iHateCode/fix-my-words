import Foundation

/// Reads the files kept in the repo's `shared/` folder, which the Windows app loads too.
/// The package can only bundle files inside its own folder, so `Resources/` holds committed copies;
/// `SharedFilesTests` fails if a copy differs from `shared/`.
enum SharedResources {
    static func data(_ name: String, _ ext: String) -> Data {
        guard let url = Bundle.module.url(forResource: name, withExtension: ext),
              let data = try? Data(contentsOf: url)
        else { fatalError("Missing bundled file \(name).\(ext)") }
        return data
    }

    static func text(_ name: String) -> String {
        guard let text = String(data: data(name, "txt"), encoding: .utf8)
        else { fatalError("\(name).txt is not UTF-8") }
        return text
    }
}
