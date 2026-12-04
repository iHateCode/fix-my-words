using System.Diagnostics;
using System.Runtime.CompilerServices;
using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// Wraps the OpenRouter client and logs each request: sent, first text, end or failure, with milliseconds.
/// Logs the model id, the thinking level, the length in characters, the error kind and the HTTP code.
/// Never the text, the answer, the instruction or the key.
/// </summary>
public sealed class LoggingAiClient(Core.IAiClient inner) : Core.IAiClient
{
    public async IAsyncEnumerable<string> FixAsync(string apiKey, string text, string instruction, Core.ModelChoice model,
        [EnumeratorCancellation] CancellationToken cancellationToken = default)
    {
        Log.Info("request", $"sent model={Core.ModelIdCheck.ForLog(model.Id)} effort={Log.Safe(model.Effort)} chars={text.Length}");
        var clock = Stopwatch.StartNew();
        var pieces = 0;
        await using var stream = inner.FixAsync(apiKey, text, instruction, model, cancellationToken).GetAsyncEnumerator(cancellationToken);
        while (true)
        {
            try
            {
                if (!await stream.MoveNextAsync()) break;
            }
            catch (OperationCanceledException)
            {
                Log.Note("request", $"cancelled ms={clock.ElapsedMilliseconds}");
                throw;
            }
            catch (Exception e)
            {
                Log.Error($"request failed ms={clock.ElapsedMilliseconds}", e);
                throw;
            }
            if (++pieces == 1) Log.Info("request", $"first text ms={clock.ElapsedMilliseconds}");
            yield return stream.Current;
        }
        Log.Info("request", $"stream ended ms={clock.ElapsedMilliseconds} pieces={pieces}");
    }
}
