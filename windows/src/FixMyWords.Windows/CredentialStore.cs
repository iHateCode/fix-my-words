using System.Runtime.InteropServices;
using System.Text;

namespace FixMyWords.Windows;

/// <summary>API key in Windows Credential Manager, this PC only. Never written to a file.</summary>
public static class CredentialStore
{
    private const string Target = "FixMyWords/OpenRouterKey";

    public static void Save(string key)
    {
        var bytes = Encoding.Unicode.GetBytes(key);
        var blob = Marshal.AllocHGlobal(bytes.Length);
        try
        {
            Marshal.Copy(bytes, 0, blob, bytes.Length);
            var cred = new NativeMethods.CREDENTIAL
            {
                Type = NativeMethods.CRED_TYPE_GENERIC,
                TargetName = Target,
                UserName = "OpenRouter",
                CredentialBlobSize = (uint)bytes.Length,
                CredentialBlob = blob,
                Persist = NativeMethods.CRED_PERSIST_LOCAL_MACHINE,
            };
            if (!NativeMethods.CredWrite(ref cred, 0))
                throw new InvalidOperationException("Could not save the key (error " + Marshal.GetLastWin32Error() + ").");
        }
        finally
        {
            Array.Clear(bytes);
            Marshal.FreeHGlobal(blob);
        }
    }

    public static string? Read()
    {
        if (!NativeMethods.CredRead(Target, NativeMethods.CRED_TYPE_GENERIC, 0, out var ptr)) return null;
        try
        {
            var cred = Marshal.PtrToStructure<NativeMethods.CREDENTIAL>(ptr);
            if (cred.CredentialBlob == IntPtr.Zero || cred.CredentialBlobSize == 0) return null;
            return Marshal.PtrToStringUni(cred.CredentialBlob, (int)cred.CredentialBlobSize / 2);
        }
        finally { NativeMethods.CredFree(ptr); }
    }

    public static void Delete() => NativeMethods.CredDelete(Target, NativeMethods.CRED_TYPE_GENERIC, 0);
}
