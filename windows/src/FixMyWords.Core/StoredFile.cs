using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace FixMyWords.Core;

/// Turns a file's text bytes into the bytes stored on disk, and back. The Windows shell encrypts with DPAPI
/// for the signed-in user; tests use FileProtector.None. Unprotect throws CryptographicException for bytes
/// it cannot read.
public interface IFileProtector
{
    byte[] Protect(byte[] data);
    byte[] Unprotect(byte[] stored);
}

public static class FileProtector
{
    /// Stores the text as it is. For tests, and for files that hold nothing private.
    public static IFileProtector None { get; } = new Plain();

    private sealed class Plain : IFileProtector
    {
        public byte[] Protect(byte[] data) => data;
        public byte[] Unprotect(byte[] stored) => stored;
    }
}

/// Reading and writing the app's own small files safely.
public static class StoredFile
{
    /// Writes to a temporary file next to the target, then moves it over the target, so a crash or a full
    /// disk never leaves half a file.
    public static void Write(string path, string text, IFileProtector protector)
    {
        var temp = path + ".tmp";
        File.WriteAllBytes(temp, protector.Protect(new UTF8Encoding(false).GetBytes(text)));
        File.Move(temp, path, overwrite: true);
    }

    /// Reads a JSON file. A missing file gives `whenMissing()`. A file that cannot be decrypted or parsed is
    /// moved to `<name>.bad`, so a later write does not overwrite it, and gives `whenDamaged()`. A file that
    /// cannot be opened just now (locked, no access) also gives `whenDamaged()`, and is left where it is.
    public static T LoadJson<T>(string path, IFileProtector protector, Func<T> whenMissing, Func<T> whenDamaged,
        JsonSerializerOptions? options = null)
    {
        byte[] stored;
        try
        {
            if (!File.Exists(path)) return whenMissing();
            stored = File.ReadAllBytes(path);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return whenDamaged(); }

        try
        {
            var text = Encoding.UTF8.GetString(protector.Unprotect(stored));
            if (JsonSerializer.Deserialize<T>(text, options) is { } value) return value;
        }
        catch (Exception e) when (e is CryptographicException or JsonException or NotSupportedException or ArgumentException) { }

        SetAside(path);
        return whenDamaged();
    }

    /// Reads a settings file whose damage must never switch history back on. A file that cannot be read gives
    /// `historyOff()`, as LoadJson's `whenDamaged`. A missing file gives `defaults()`, unless an earlier damaged
    /// file was set aside (`<name>.bad` exists): then it also gives `historyOff()`, on every launch, until the
    /// settings are saved again and the file exists once more.
    public static T LoadSettings<T>(string path, IFileProtector protector, Func<T> defaults, Func<T> historyOff,
        JsonSerializerOptions? options = null) =>
        LoadJson(path, protector, () => File.Exists(path + ".bad") ? historyOff() : defaults(), historyOff, options);

    private static void SetAside(string path)
    {
        try { File.Move(path, path + ".bad", overwrite: true); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }
}
