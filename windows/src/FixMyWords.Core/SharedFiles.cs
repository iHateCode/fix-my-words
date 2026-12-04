using System.Text;

namespace FixMyWords.Core;

/// Reads the files from the repo's shared/ folder, which the csproj copies next to the assembly.
/// The Mac app loads the same files.
public static class SharedFiles
{
    /// Folder holding the copies. Tests may point it elsewhere.
    public static string Folder { get; set; } = Path.Combine(AppContext.BaseDirectory, "shared");

    public static string ReadText(string fileName) =>
        File.ReadAllText(Path.Combine(Folder, fileName), new UTF8Encoding(false));

    public static byte[] ReadBytes(string fileName) => File.ReadAllBytes(Path.Combine(Folder, fileName));
}
