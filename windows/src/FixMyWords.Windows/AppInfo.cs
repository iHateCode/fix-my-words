namespace FixMyWords.Windows;

/// <summary>The version this build was stamped with, for the log, About and diagnostics.</summary>
internal static class AppInfo
{
    /// <summary>
    /// The full version given to the build (for example 0.0.0-local.5), from the informational version that
    /// `dotnet publish -p:Version=...` stamps; the plain number when none was given. Build metadata after "+" is dropped.
    /// </summary>
    public static string Version { get; } = Read();

    private static string Read()
    {
        var assembly = System.Reflection.Assembly.GetExecutingAssembly();
        var info = (System.Attribute.GetCustomAttribute(assembly, typeof(System.Reflection.AssemblyInformationalVersionAttribute))
            as System.Reflection.AssemblyInformationalVersionAttribute)?.InformationalVersion;
        if (!string.IsNullOrWhiteSpace(info)) return info.Split('+')[0];
        return assembly.GetName().Version?.ToString(3) ?? "?";
    }
}
