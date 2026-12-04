using System.Net.Http;
using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// A small local log in the user's private folder, one line per step: when, INFO, NOTE or ERROR, the fix's run id,
/// where and what. Privacy rule: never the selected text, the result, the key, a prompt or any exception message
/// (messages can echo text). Only fixed labels, numbers, enum names, type names, process names and model ids.
/// </summary>
public static class Log
{
    private const long MaxBytes = 1024 * 1024;
    private const long HardMaxBytes = 4L * 1024 * 1024;
    private static bool _stopped; // set under Gate
    private const string NoRun = "------";
    private static readonly object Gate = new();
    private static readonly AsyncLocal<string?> CurrentRun = new();

    public static string Folder => PrivateFolder.Path;
    private static string FilePath => Path.Combine(Folder, "log.txt");

    /// <summary>
    /// Starts a run: every line written by this flow (and the tasks it awaits) carries the returned id, so the lines of
    /// one fix can be grouped. Call it at the top of an async method; it ends with that method's flow.
    /// </summary>
    public static string BeginRun()
    {
        var id = Convert.ToHexString(System.Security.Cryptography.RandomNumberGenerator.GetBytes(3)).ToLowerInvariant();
        CurrentRun.Value = id;
        return id;
    }

    /// <summary>A normal step. Free text is not allowed: fixed labels, numbers, enum and type names only.</summary>
    public static void Info(string where, string fixedText) => Write("INFO", where + "  " + fixedText);

    /// <summary>Something unusual that is not an error: a refusal, a fallback, a cancel.</summary>
    public static void Note(string where, string fixedText) => Write("NOTE", where + "  " + fixedText);

    /// <param name="where">A fixed label from our own code, such as "fix" or "history write".</param>
    public static void Error(string where, Exception? e = null) => Write("ERROR", where + (e is null ? "" : "  " + Describe(e)));

    /// <summary>A model id or process name made safe for a log line: letters, digits and - _ . / : + @ only, at most 64 characters.</summary>
    public static string Safe(string? value)
    {
        if (string.IsNullOrEmpty(value)) return "(none)";
        var clean = new string(value.Where(c => char.IsAsciiLetterOrDigit(c) || "-_./:+@".Contains(c)).Take(64).ToArray());
        return clean.Length == 0 ? "(other)" : clean;
    }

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

    private static void Write(string level, string line)
    {
        try
        {
            lock (Gate)
            {
                var file = new FileInfo(FilePath);
                // Over the cap: keep the old file as log.old.txt (replacing the last one) and start again.
                // If log.old.txt is locked the move fails; keep appending to log.txt rather than dropping every later line.
                if (_stopped) return;
                if (file.Exists && file.Length > MaxBytes)
                {
                    try { File.Move(FilePath, Path.Combine(Folder, "log.old.txt"), overwrite: true); }
                    catch (Exception e) when (e is IOException or UnauthorizedAccessException)
                    {
                        // Still locked and the file keeps growing: past the hard cap, say so once and stop writing.
                        if (file.Length > HardMaxBytes)
                        {
                            _stopped = true;
                            File.AppendAllText(FilePath, $"{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff}  NOTE   {CurrentRun.Value ?? NoRun}  log  stopped: over 4 MB and log.old.txt is locked{Environment.NewLine}");
                            return;
                        }
                    }
                }
                File.AppendAllText(FilePath,
                    $"{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff}  {level,-5}  {CurrentRun.Value ?? NoRun}  {line}{Environment.NewLine}");
            }
        }
        catch { /* logging must never break the app */ }
    }
}
