using System.Security.Cryptography;
using System.Text;

namespace FixMyWords.Windows;

/// <summary>Text files encrypted at rest with DPAPI for the current Windows user.</summary>
public static class SecureFile
{
    // Extra bytes mixed into the key so another app run by the same user does not read these by accident.
    private static readonly byte[] Entropy = Encoding.UTF8.GetBytes("FixMyWords.v1");

    public static void Write(string path, string text) =>
        File.WriteAllBytes(path, ProtectedData.Protect(Encoding.UTF8.GetBytes(text), Entropy, DataProtectionScope.CurrentUser));

    /// <summary>
    /// Reads an encrypted file. An older plain-text file is accepted once and rewritten encrypted.
    /// Returns null when the file is missing or unreadable.
    /// </summary>
    public static string? Read(string path)
    {
        if (!File.Exists(path)) return null;
        var bytes = File.ReadAllBytes(path);
        try
        {
            return Encoding.UTF8.GetString(ProtectedData.Unprotect(bytes, Entropy, DataProtectionScope.CurrentUser));
        }
        catch (CryptographicException)
        {
            // Not DPAPI data. Only JSON written by an earlier version counts as plain.
            var text = Encoding.UTF8.GetString(bytes).TrimStart('﻿').TrimStart();
            if (!(text.StartsWith('[') || text.StartsWith('{'))) return null;
            try { Write(path, text); } catch { /* keep reading it; try the rewrite next time */ }
            return text;
        }
    }
}
