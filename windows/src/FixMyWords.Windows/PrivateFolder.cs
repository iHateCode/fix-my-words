using System.Security.AccessControl;
using System.Security.Principal;

namespace FixMyWords.Windows;

/// <summary>
/// %LOCALAPPDATA%\FixMyWords, closed to other users (inheritance off). The current user, SYSTEM and the
/// Administrators group keep access, as on the rest of the user's profile, so backup and system tools still
/// work. History and settings in it are also encrypted for the current user (DpapiProtector).
/// </summary>
public static class PrivateFolder
{
    public static string Path { get; } = Create();

    /// <summary>Set when the folder could not be closed to other users. Logged by Program (the log lives in this folder).</summary>
    public static Exception? LockDownError { get; private set; }

    private static string Create()
    {
        var path = System.IO.Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "FixMyWords");
        try
        {
            var security = new DirectorySecurity();
            security.SetAccessRuleProtection(isProtected: true, preserveInheritance: false);
            foreach (var who in new IdentityReference[]
            {
                WindowsIdentity.GetCurrent().User!,
                new SecurityIdentifier(WellKnownSidType.LocalSystemSid, null),
                new SecurityIdentifier(WellKnownSidType.BuiltinAdministratorsSid, null),
            })
            {
                security.AddAccessRule(new FileSystemAccessRule(who, FileSystemRights.FullControl,
                    InheritanceFlags.ContainerInherit | InheritanceFlags.ObjectInherit, PropagationFlags.None, AccessControlType.Allow));
            }

            var dir = new DirectoryInfo(path);
            if (!dir.Exists) dir.Create(security);
            else dir.SetAccessControl(security); // also tightens a folder made by an earlier version
        }
        catch (Exception e) when (e is UnauthorizedAccessException or IOException or InvalidOperationException or PrivilegeNotHeldException)
        {
            // Never stop the app at start over this: the files in it are encrypted for this user anyway.
            LockDownError = e;
            Directory.CreateDirectory(path);
        }
        return path;
    }
}
