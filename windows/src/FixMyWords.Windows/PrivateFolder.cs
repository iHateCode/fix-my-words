using System.Security.AccessControl;
using System.Security.Principal;

namespace FixMyWords.Windows;

/// <summary>%LOCALAPPDATA%\FixMyWords, readable only by the current user (inheritance off).</summary>
public static class PrivateFolder
{
    public static string Path { get; } = Create();

    private static string Create()
    {
        var path = System.IO.Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "FixMyWords");
        var user = WindowsIdentity.GetCurrent().User!;
        var security = new DirectorySecurity();
        security.SetAccessRuleProtection(isProtected: true, preserveInheritance: false);
        security.AddAccessRule(new FileSystemAccessRule(user, FileSystemRights.FullControl,
            InheritanceFlags.ContainerInherit | InheritanceFlags.ObjectInherit, PropagationFlags.None, AccessControlType.Allow));

        var dir = new DirectoryInfo(path);
        if (!dir.Exists) dir.Create(security);
        else dir.SetAccessControl(security); // also tightens a folder made by an earlier version
        return path;
    }
}
