using System.Net.Http;
using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// A small local log of errors only, in the user's private folder. It records when, where and what kind of
/// error, never the selected text, the result, the key or any exception message (messages can echo text).
/// </summary>
public static class Log
{
    private const long MaxBytes = 256 * 1024;
    private static readonly object Gate = new();

    public static string Folder => PrivateFolder.Path;
    private static string FilePath => Path.Combine(Folder, "log.txt");

    /// <param name="where">A fixed label from our own code, such as "fix" or "history write".</param>
    public static void Error(string where, Exception? e = null) => Write(where + (e is null ? "" : "  " + Describe(e)));

    /// <summary>A line with no free text: type names, numeric codes and enum names only.</summary>
    public static void Note(string where, string fixedText) => Write(where + "  " + fixedText);

    internal static string Describe(Exception e) => e switch
    {
        Core.AiException ai => $"AiException kind={ai.Kind} code={ai.Code}",
        HttpRequestException h => $"HttpRequestException error={h.HttpRequestError} status={(int?)h.StatusCode}",
        _ => $"{e.GetType().Name} hresult=0x{e.HResult:X8}",
    };

    /// <summary>The last <paramref name="count"/> lines of the log, oldest first; empty when there is none.</summary>
    public static IReadOnlyList<string> LastLines(int count)
    {
        try { lock (Gate) return File.Exists(FilePath) ? File.ReadLines(FilePath).TakeLast(count).ToList() : new List<string>(); }
        catch { return new List<string>(); }
    }

    private static void Write(string line)
    {
        try
        {
            lock (Gate)
            {
                var file = new FileInfo(FilePath);
                // Over the cap: keep the old file as log.old.txt (replacing the last one) and start again.
                if (file.Exists && file.Length > MaxBytes) File.Move(FilePath, Path.Combine(Folder, "log.old.txt"), overwrite: true);
                File.AppendAllText(FilePath, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss") + "  " + line + Environment.NewLine);
            }
        }
        catch { /* logging must never break the app */ }
    }
}
