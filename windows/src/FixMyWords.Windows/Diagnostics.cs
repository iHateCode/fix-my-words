using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;

namespace FixMyWords.Windows;

/// <summary>Text for a bug report. Holds no key, no selected text, no result and no history.</summary>
public static class Diagnostics
{
    public static string Build(AppSettings settings, FixMyWords.Core.OpenRouterSettings openRouter)
    {
        var version = Assembly.GetExecutingAssembly().GetName().Version?.ToString(3) ?? "?";
        var sb = new StringBuilder();
        sb.AppendLine("Fix My Words " + version);
        sb.AppendLine("Windows: " + Environment.OSVersion.VersionString);
        sb.AppendLine("Architecture: " + RuntimeInformation.OSArchitecture);
        sb.AppendLine(".NET: " + RuntimeInformation.FrameworkDescription);
        sb.AppendLine("Main model: " + Model(settings.PrimaryModel) + Level(settings.PrimaryEffort));
        sb.AppendLine("Backup model: " + Model(settings.BackupModel) + Level(settings.BackupEffort));
        sb.AppendLine("Server: " + (FixMyWords.Core.EndpointPolicy.IsOverridden(openRouter)
            ? openRouter.BaseUrl.AbsoluteUri + " (test server, debug build)" : "OpenRouter"));
        sb.AppendLine("Key stored: " + (CredentialStore.Read() is null ? "no" : "yes"));
        sb.AppendLine();
        sb.AppendLine("Last log lines (steps, notes and errors; no text, key or results):");
        foreach (var line in Log.LastLines(100)) sb.AppendLine(line);
        return sb.ToString();
    }

    // The box is free text: only text shaped like a model id is copied into a bug report.
    private static string Model(string model) => model.Trim().Length == 0 ? "(built-in default)" : FixMyWords.Core.ModelIdCheck.ForLog(model);
    private static string Level(string? effort) => string.IsNullOrEmpty(effort) ? "" : " (thinking " + effort + ")";
}
