using System.Security.Cryptography;
using System.Text;

namespace FixMyWords.Windows;

/// <summary>
/// Encrypts the app's files at rest with DPAPI for the current Windows user. A file that is not DPAPI data
/// for this user fails with CryptographicException; the core then sets it aside instead of reading it.
/// </summary>
public sealed class DpapiProtector : FixMyWords.Core.IFileProtector
{
    public static DpapiProtector Instance { get; } = new();

    // Extra bytes mixed into the key so another app run by the same user does not read these by accident.
    private static readonly byte[] Entropy = Encoding.UTF8.GetBytes("FixMyWords.v1");

    public byte[] Protect(byte[] data) => ProtectedData.Protect(data, Entropy, DataProtectionScope.CurrentUser);

    public byte[] Unprotect(byte[] stored) => ProtectedData.Unprotect(stored, Entropy, DataProtectionScope.CurrentUser);
}
