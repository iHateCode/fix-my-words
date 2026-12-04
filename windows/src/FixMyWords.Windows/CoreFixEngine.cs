using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>Runs fixes through the core library: shared prompt, retry and backup rules.</summary>
public sealed class CoreFixEngine : IFixEngine
{
    private readonly Core.FixRunner _runner;
    private readonly AppSettings _settings;

    public CoreFixEngine(HttpClient http, AppSettings settings)
    {
        _runner = new Core.FixRunner(new Core.OpenRouterClient(http, Core.EndpointPolicy.Settings(Environment.GetEnvironmentVariable(Core.EndpointPolicy.Variable))));
        _settings = settings;
    }

    public async Task<Core.FixResult> FixAsync(string text, Core.Command command, string apiKey, bool quietRetry,
                                               IProgress<string>? partial, CancellationToken ct)
    {
        var primary = Choose(_settings.PrimaryModel, _settings.PrimaryEffort, Core.ModelChoice.DefaultPrimary);
        var backup = Choose(_settings.BackupModel, _settings.BackupEffort, Core.ModelChoice.DefaultBackup);
        return await _runner.RunAsync(apiKey, text, command, primary, backup, quietRetry, partial, ct);
    }

    // Empty means the default model. The thinking level is the one saved in Settings; none saved means the default
    // model's own level, or no level for a model the user chose.
    private static Core.ModelChoice Choose(string id, string? effort, Core.ModelChoice fallback)
    {
        id = id.Trim();
        if (id.Length == 0 || id == fallback.Id) return new Core.ModelChoice(fallback.Id, effort ?? fallback.Effort);
        return new Core.ModelChoice(id, effort);
    }
}
