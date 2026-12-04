using System.Net;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using FixMyWords.Core;
using Xunit;

namespace FixMyWords.Core.Tests;

/// Collects mismatches with the case id, so one run reports every failing case (as the Swift runner does).
internal sealed class Mismatches
{
    private readonly List<string> _lines = new();
    public int Checked { get; private set; }

    public void Eq<T>(string id, T got, T want)
    {
        Checked++;
        if (!EqualityComparer<T>.Default.Equals(got, want)) _lines.Add($"{id}: got {Show(got)}, want {Show(want)}");
    }

    public void Seq<T>(string id, IEnumerable<T> got, IEnumerable<T> want)
    {
        var g = got.ToList();
        var w = want.ToList();
        Checked++;
        if (!g.SequenceEqual(w)) _lines.Add($"{id}: got [{string.Join(", ", g.Select(Show))}], want [{string.Join(", ", w.Select(Show))}]");
    }

    /// Fails with every mismatch, and fails if fewer checks ran than the case files hold (a renamed key would skip them).
    public void Report(string suite, int expectingAtLeast)
    {
        Assert.True(_lines.Count == 0, $"{suite}: {_lines.Count} mismatches\n" + string.Join("\n", _lines));
        Assert.True(Checked >= expectingAtLeast, $"{suite} ran {Checked} checks, expected at least {expectingAtLeast}");
    }

    private static string Show<T>(T v)
    {
        var s = v?.ToString() ?? "null";
        return s.Length > 120 ? s[..120] + "…" : s;
    }
}

/// Runs every case in the repo's shared/tests/*.json against the C# core, as the Mac's Swift tests do against theirs.
/// Parts that live in the Windows shell, not the core, are named where they are skipped.
public class SharedCasesTests
{
    private static JsonNode Load(string file) =>
        JsonNode.Parse(File.ReadAllText(Path.Combine(Repo.Shared, "tests", file)))!;

    private static IEnumerable<JsonNode> List(JsonNode? node) => node?.AsArray().Select(n => n!) ?? Enumerable.Empty<JsonNode>();

    private static string Str(JsonNode? n, string fallback = "?") => n?.GetValueKind() == JsonValueKind.String ? n.GetValue<string>() : fallback;

    private static string Id(JsonNode c) => Str(c["id"]);

    /// '@repeat:X:N' in a case file stands for X repeated N times.
    private static string ExpandRepeat(string s)
    {
        if (!s.StartsWith("@repeat:", StringComparison.Ordinal)) return s;
        var rest = s["@repeat:".Length..];
        var colon = rest.LastIndexOf(':');
        if (colon < 0 || !int.TryParse(rest[(colon + 1)..], out var count)) return s;
        return string.Concat(Enumerable.Repeat(rest[..colon], count));
    }

    private static string Span(DiffSpan s) => s.Kind.ToString().ToLowerInvariant() + ":" + s.Text;
    private static IEnumerable<string> Spans(JsonNode? json) => List(json).Select(s => Str(s["kind"]) + ":" + Str(s["text"]));

    private static string TempFolder()
    {
        var dir = Path.Combine(Path.GetTempPath(), "fmw-shared-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        return dir;
    }

    // ---- word-diff.json --------------------------------------------------------------------------------

    [Fact]
    public void WordDiffCases()
    {
        var m = new Mismatches();
        foreach (var c in List(Load("word-diff.json")["cases"]))
            m.Seq("word-diff " + Id(c), WordDiff.Spans(Str(c["input"]!["old"]), Str(c["input"]!["new"])).Select(Span), Spans(c["expected"]));
        m.Report("word-diff", 16);
    }

    /// The 20,000-character limit, run through the fix as the Mac runs it through its session.
    [Fact]
    public async Task WordDiffLimitCases()
    {
        var m = new Mismatches();
        foreach (var c in List(Load("word-diff.json")["limit_cases"]!["cases"]))
        {
            var id = "limit " + Id(c);
            var input = c["input"]!;
            var build = input["core_build"]!;
            var core = string.Concat(Enumerable.Repeat(Str(build["word"], "") + Str(build["separator"], ""), (int)build["count"]!))
                       + Str(build["then_append"], "");
            m.Eq(id + " core length", WordDiff.CharacterCount(core), (int)input["core_length"]!);
            var answer = Str(input["answer_replaces_first_word_with"], "") + core[4..];
            var ai = new ScriptedAi(new[] { new JsonObject { ["chunks"] = new JsonArray(answer) } });
            var r = await new FixRunner(ai) { Pause = TimeSpan.Zero }.RunAsync("k", core,
                new Command { Name = "Proofread", Instruction = "i" }, new ModelChoice("p", "none"), new ModelChoice("b", "low"));
            var expected = c["expected"]!;
            m.Eq(id + " state", r.Status, FixStatus.Review);
            var highlighted = (bool)expected["highlighted"]!;
            m.Eq(id + " highlighted", r.Diff.Count > 0, highlighted);
            if (!highlighted) continue;
            m.Eq(id + " span count", r.Diff.Count, (int)expected["span_count"]!);
            m.Seq(id + " first two", r.Diff.Take(2).Select(Span), Spans(expected["first_two_spans"]));
            var last = r.Diff[^1];
            m.Eq(id + " last span", (last.Kind == DiffKind.Same ? "same" : "other") + ":" + WordDiff.CharacterCount(last.Text),
                 Str(expected["last_span"]!["kind"]) + ":" + (int)expected["last_span"]!["length"]!);
        }
        m.Report("word-diff limit", 8);
    }

    // ---- clean-up.json ---------------------------------------------------------------------------------

    [Fact]
    public void CleanUpCases()
    {
        var file = Load("clean-up.json");
        var m = new Mismatches();
        foreach (var c in List(file["clean"]!["cases"]))
            m.Eq("clean " + Id(c), TextCleanup.Clean(Str(c["input"])), Str(c["expected"]));
        foreach (var c in List(file["split_edges"]!["cases"]))
        {
            var e = TextCleanup.SplitEdges(Str(c["input"]));
            var w = c["expected"]!;
            m.Seq("split_edges " + Id(c), new[] { e.Lead, e.Core, e.Trail }, new[] { Str(w["lead"]), Str(w["core"]), Str(w["trail"]) });
        }
        foreach (var c in List(file["straighten_quotes"]!["cases"]))
            m.Eq("straighten " + Id(c), TextCleanup.StraightenQuotes(Str(c["input"]!["answer"]), Str(c["input"]!["original"])), Str(c["expected"]));
        foreach (var c in List(file["clean_if_safe"]!["cases"]))
            m.Eq("clean_if_safe " + Id(c), TextCleanup.CleanIfSafe(Str(c["input"]!["answer"]), Str(c["input"]!["original"])), Str(c["expected"]));
        m.Report("clean-up", 39);
    }

    // ---- ai-streams.json -------------------------------------------------------------------------------

    private sealed class StubHandler : HttpMessageHandler
    {
        public int Status = 200;
        public string Body = "";
        public int Requests;
        public HttpRequestMessage? Last;
        public string? LastBody;

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
        {
            Requests++;
            Last = request;
            LastBody = request.Content is null ? null : await request.Content.ReadAsStringAsync(ct);
            return new HttpResponseMessage((HttpStatusCode)Status)
            {
                Content = new StringContent(Body, Encoding.UTF8, "text/event-stream"),
            };
        }
    }

    private static string ErrorString(AiException e) => e.Kind switch
    {
        AiErrorKind.BadRequest or AiErrorKind.Blocked => Camel(e.Kind) + ":" + e.Reason,
        AiErrorKind.Server => "server:" + e.Code,
        _ => Camel(e.Kind),
    };

    private static string Camel(AiErrorKind k) => char.ToLowerInvariant(k.ToString()[0]) + k.ToString()[1..];

    /// 'kind' plus 'reason' or 'code', in the same shape as ErrorString.
    private static string ExpectedError(JsonNode e)
    {
        var kind = Str(e["kind"]);
        if (e["reason"] is { } reason) return kind + ":" + Str(reason);
        if (e["code"] is { } code) return kind + ":" + (int)code;
        return kind;
    }

    private static async Task<(List<string> Pieces, string? Error)> Run(IAiClient client, string? key, string text = "t",
        string instruction = "i", ModelChoice? model = null)
    {
        var pieces = new List<string>();
        try
        {
            await foreach (var p in client.FixAsync(key!, text, instruction, model ?? new ModelChoice("m", null))) pieces.Add(p);
            return (pieces, null);
        }
        catch (AiException e) { return (pieces, ErrorString(e)); }
        catch (Exception e) { return (pieces, "other: " + e.GetType().Name); }
    }

    [Fact]
    public async Task AiStreamCases()
    {
        var file = Load("ai-streams.json");
        var m = new Mismatches();
        var stub = new StubHandler();
        var client = new OpenRouterClient(new HttpClient(stub));

        foreach (var c in List(file["stream_cases"]))
        {
            var id = "stream " + Id(c);
            var input = c["input"]!;
            var expected = c["expected"]!;
            stub.Status = (int?)input["status"] ?? 0;
            stub.Body = input["lines"] is JsonArray lines
                ? string.Concat(lines.Select(l => (string)l! + "\n\n"))
                : Str(input["body"], "");
            var got = await Run(client, "k");
            if (expected["error"] is { } error)
            {
                m.Eq(id, got.Error ?? "no error", ExpectedError(error));
                if (expected["pieces_before_error"] is JsonArray before) m.Seq(id + " pieces", got.Pieces, before.Select(p => (string)p!));
            }
            else
            {
                m.Eq(id, got.Error ?? "no error", "no error");
                m.Seq(id + " pieces", got.Pieces, List(expected["pieces"]).Select(p => (string)p!));
                m.Eq(id + " result", string.Concat(got.Pieces), Str(expected["result"], ""));
            }
        }

        foreach (var c in List(file["no_key_cases"]))
        {
            var id = "no-key " + Id(c);
            stub.Requests = 0;
            var key = c["input"]!["key"] is { } k ? (string)k! : null;
            var got = await Run(client, key);
            m.Eq(id, got.Error ?? "no error", "noKey");
            m.Eq(id + " requests", stub.Requests, (int)c["expected"]!["requests_made"]!);
        }

        foreach (var c in List(file["request_cases"]))
        {
            var id = "request " + Id(c);
            var input = c["input"]!;
            var model = input["model"];
            stub.Status = 200;
            stub.Body = "data: [DONE]\n\n";
            stub.Last = null;
            await Run(client, input["key"] is { } k ? (string)k! : null, Str(input["text"], ""), Str(input["instruction"], ""),
                new ModelChoice(Str(model?["id"], ""), model?["effort"] is { } e ? (string)e! : null));
            if (stub.Last is not { } request || stub.LastBody is null) { m.Eq(id, "no request", "a request"); continue; }
            var body = JsonNode.Parse(stub.LastBody)!;
            var expected = c["expected"]!;
            var eb = expected["body"]!;
            var messages = body["messages"]!.AsArray();
            if (expected["headers"] is JsonObject headers)
            {
                foreach (var (name, value) in headers)
                {
                    // Content-Type sits on the content in .NET, with "; charset=utf-8" after it: compare the media type.
                    var sent = name == "Content-Type"
                        ? request.Content?.Headers.ContentType?.MediaType ?? ""
                        : name == "Authorization"
                            ? request.Headers.Authorization?.ToString() ?? ""
                            : request.Headers.TryGetValues(name, out var v) ? string.Join(",", v) : "";
                    m.Eq($"{id} header {name}", sent, (string)value!);
                }
                m.Eq(id + " method", request.Method.Method, Str(expected["method"]));
                m.Eq(id + " path", request.RequestUri!.AbsolutePath.EndsWith(Str(expected["path_suffix"]), StringComparison.Ordinal), true);
            }
            if (eb["user_content"] is { } userContent)
            {
                m.Eq(id, Str(messages[^1]!["content"], ""), (string)userContent!);
                continue;
            }
            m.Eq(id + " model", Str(body["model"], ""), Str(eb["model"], ""));
            m.Eq(id + " stream", (bool?)body["stream"] ?? false, true);
            if (eb["reasoning_absent"] is not null) m.Eq(id + " no reasoning", body["reasoning"] is null, true);
            else m.Eq(id + " reasoning", Str(body["reasoning"]?["effort"], ""), Str(eb["reasoning"]?["effort"]));
            m.Eq(id + " system message", Str(messages[0]!["content"], ""), File.ReadAllText(Path.Combine(Repo.Shared, "system-prompt.txt")));
            m.Eq(id + " user message", Str(messages[^1]!["content"], ""), Str(eb["messages"]!.AsArray()[^1]!["content"]));
        }
        m.Report("ai-streams", 82);
    }

    // ---- session.json ----------------------------------------------------------------------------------

    /// Plays one scripted reply per call and records the model of each call.
    private sealed class ScriptedAi(IReadOnlyList<JsonNode> attempts) : IAiClient
    {
        public List<string> Called { get; } = new();

        public async IAsyncEnumerable<string> FixAsync(string apiKey, string text, string instruction, ModelChoice model,
            [System.Runtime.CompilerServices.EnumeratorCancellation] CancellationToken cancellationToken = default)
        {
            await Task.Yield();
            Called.Add(model.Id);
            var index = Called.Count - 1;
            if (index >= attempts.Count) throw new AiException(AiErrorKind.BadResponse);   // more calls than the case scripted
            var attempt = attempts[index];
            if (attempt["error"] is { } kind)
                throw ScriptedError((string)kind!, Str(attempt["reason"], ""), (int?)attempt["code"] ?? 500);
            foreach (var piece in List(attempt["chunks"])) yield return (string)piece!;
        }
    }

    private static AiException ScriptedError(string kind, string reason, int code) => kind switch
    {
        "noKey" => new AiException(AiErrorKind.NoKey),
        "unauthorized" => new AiException(AiErrorKind.Unauthorized),
        "outOfCredit" => new AiException(AiErrorKind.OutOfCredit),
        "badRequest" => new AiException(AiErrorKind.BadRequest, reason),
        "blocked" => new AiException(AiErrorKind.Blocked, reason),
        "rateLimited" => new AiException(AiErrorKind.RateLimited),
        "server" => new AiException(AiErrorKind.Server, "", code),
        "timedOut" => new AiException(AiErrorKind.TimedOut),
        "network" => new AiException(AiErrorKind.Network),
        "emptyAnswer" => new AiException(AiErrorKind.EmptyAnswer),
        "incomplete" => new AiException(AiErrorKind.Incomplete),
        _ => new AiException(AiErrorKind.BadResponse),
    };

    private static string? ActionName(FailureAction? a) => a switch
    {
        null => null,
        FailureAction.OpenSettings => "openSettings",
        FailureAction.OpenOpenRouter => "openOpenRouter",
        FailureAction.OpenSystemSettings => "openSystemSettings",
        _ => "retry",
    };

    /// The core's FixRunner covers the session's retry and backup rules, clean-up, edges, "No changes needed.",
    /// Apply instantly and the diff. Pasting, the paste guard, Accept and history are in the Windows shell
    /// (TrayApp, ClipboardService), so those parts of a case are checked only as far as the core decides them:
    /// an Apply-instantly result is the text the shell pastes, or offers to copy when the paste is refused.
    [Fact]
    public async Task SessionCases()
    {
        var m = new Mismatches();
        foreach (var c in List(Load("session.json")["cases"]))
        {
            var id = "session " + Id(c);
            var input = c["input"]!;
            var expected = c["expected"]!;
            var ai = new ScriptedAi(List(input["attempts"]).ToList());
            var cmd = input["command"]!;
            var command = new Command
            {
                Name = Str(cmd["name"], ""), Instruction = Str(cmd["instruction"], ""), ApplyInstantly = (bool?)cmd["applyInstantly"] ?? false,
            };
            ModelChoice Model(string key) => new(Str(input[key]?["id"], ""), input[key]?["effort"] is { } e ? (string)e! : null);
            var r = await new FixRunner(ai) { Pause = TimeSpan.Zero }.RunAsync("k", Str(input["selection"], ""), command,
                Model("primary"), Model("backup"), quietRetry: Str(input["start"], "start") != "retry");

            m.Seq(id + " models called", ai.Called, List(expected["models_called"]).Select(n => (string)n!));
            var want = Str(expected["state"]);
            switch (want)
            {
                case "review":
                    m.Eq(id + " state", r.Status, FixStatus.Review);
                    m.Eq(id + " original", r.Original, Str(expected["original"]));
                    m.Eq(id + " result", r.Result, Str(expected["result"]));
                    m.Seq(id + " diff", r.Diff.Select(Span), Spans(expected["diff"]));
                    m.Eq(id + " used_backup", r.UsedBackup, (bool?)expected["used_backup"] ?? false);
                    break;
                case "noChanges":
                    m.Eq(id + " state", r.Status, FixStatus.NoChanges);
                    break;
                case "failed":
                    m.Eq(id + " state", r.Status, FixStatus.Failed);
                    m.Eq(id + " message", r.Failure?.Message, Str(expected["message"]));
                    m.Eq(id + " action", ActionName(r.Failure?.Action), expected["action"] is { } a ? (string)a! : null);
                    break;
                case "done":   // Apply instantly, pasted: the shell pastes Result
                    m.Eq(id + " state", r.Status, FixStatus.Applied);
                    m.Seq(id + " pasted", new[] { r.Result }, List(expected["pasted"]).Select(n => (string)n!));
                    break;
                case "pasteRefused":   // Apply instantly, paste refused: the shell offers Result for copying
                    m.Eq(id + " state", r.Status, FixStatus.Applied);
                    m.Eq(id + " result", r.Result, Str(expected["result"]));
                    break;
                default:
                    m.Eq(id + " state", r.Status.ToString(), want);
                    break;
            }
        }
        m.Report("session", 120);
    }

    // ---- command-files.json ----------------------------------------------------------------------------

    private static JsonNode? Expanded(JsonNode? commands)
    {
        if (commands is not JsonArray list) return commands?.DeepClone();
        var copy = (JsonArray)list.DeepClone();
        foreach (var c in copy.OfType<JsonObject>())
            if (c["instruction"] is JsonValue v && v.GetValueKind() == JsonValueKind.String) c["instruction"] = ExpandRepeat((string)v!);
        return copy;
    }

    private static List<Command> Commands(JsonNode? json) =>
        JsonSerializer.Deserialize<List<Command>>(Expanded(json)?.ToJsonString() ?? "[]")!;

    private static IEnumerable<string> Describe(IEnumerable<Command> cs) =>
        cs.Select(c => $"{c.Id.ToString().ToUpperInvariant()}|{c.Name}|{c.Instruction}|{c.ApplyInstantly}|{c.BuiltInId ?? "-"}");

    private static void WriteCaseFile(JsonNode input, string path)
    {
        if (input["file_raw"] is { } raw) { File.WriteAllText(path, (string)raw!); return; }
        if (input["file"] is not { } file) return;
        file = file.DeepClone();
        if (file is JsonObject o && o["commands"] is JsonArray) o["commands"] = Expanded(o["commands"]);
        File.WriteAllText(path, file.ToJsonString());
    }

    [Fact]
    public void CommandFileCases()
    {
        var file = Load("command-files.json");
        var m = new Mismatches();

        foreach (var c in List(file["import_cases"]))
        {
            var id = "import " + Id(c);
            var input = c["input"]!;
            var expected = c["expected"]!;
            var dir = TempFolder();
            var store = new CommandStore(dir);
            if (input["store_before"] is { } before) store.Save(Commands(before));
            var path = Path.Combine(dir, "in.json");
            WriteCaseFile(input, path);
            var got = "ok";
            try { store.ImportFile(path); }
            catch (CommandImportException e)
            {
                got = e.Kind switch
                {
                    CommandImportErrorKind.UnsupportedVersion => "unsupportedVersion:" + e.Detail,
                    CommandImportErrorKind.Empty => "empty",
                    CommandImportErrorKind.InvalidCommand => "invalidCommand:" + e.Detail,
                    _ => "unreadable",
                };
            }
            catch (Exception e) { got = "crash: " + e.GetType().Name; }
            if (expected["error"] is { } error)
            {
                var want = Str(error["kind"]);
                if (error["version"] is { } v) want += ":" + (int)v;
                if (error["name"] is { } n) want += ":" + (string)n!;
                m.Eq(id, got, want);
                if (expected["commands_after"] is { } after) m.Seq(id + " store after", Describe(store.Commands), Describe(Commands(after)));
            }
            else
            {
                m.Eq(id, got, "ok");
                m.Seq(id + " commands", Describe(store.Commands), Describe(Commands(expected["commands"])));
            }
        }

        foreach (var c in List(file["export_cases"]))
        {
            var id = "export " + Id(c);
            var input = c["input"]!;
            var expected = c["expected"]!;
            var dir = TempFolder();
            var store = new CommandStore(dir);
            store.Save(Commands(input["store"]));
            var path = Path.Combine(dir, "out.json");
            store.ExportFile(path);
            var got = JsonNode.Parse(File.ReadAllText(path))!;
            var want = expected["file"]!;
            m.Eq(id + " version", (int?)got["version"] ?? -1, (int?)want["version"] ?? -2);
            // By value: key order ignored, UUID case ignored.
            static IEnumerable<string> Normalised(JsonNode? list) => List(list).Select(n =>
            {
                var o = (JsonObject)n.DeepClone();
                if (o["id"] is { } idNode) o["id"] = ((string)idNode!).ToUpperInvariant();
                return string.Join(",", o.OrderBy(p => p.Key, StringComparer.Ordinal).Select(p => p.Key + "=" + p.Value?.ToJsonString()));
            });
            m.Seq(id + " commands", Normalised(got["commands"]), Normalised(want["commands"]));
            if (input["then_import_into_empty_store"] is not null)
            {
                var second = new CommandStore(TempFolder());
                second.ImportFile(path);
                m.Seq(id + " re-import", Describe(second.Commands), Describe(Commands(expected["commands_after_import"])));
            }
        }

        foreach (var c in List(file["reset_cases"]))
        {
            var id = "reset " + Id(c);
            var input = c["input"]!;
            var store = new CommandStore(TempFolder());
            var list = Commands(input["store"]);
            store.Save(list);
            if (list.FirstOrDefault(x => x.Id.ToString().Equals(Str(input["reset_id"]), StringComparison.OrdinalIgnoreCase)) is { } target)
                store.ResetToDefault(target);
            else m.Eq(id + " target exists", false, true);
            m.Seq(id, Describe(store.Commands), Describe(Commands(c["expected"]!["commands"])));
        }

        foreach (var c in List(file["load_cases"]))
        {
            var id = "load " + Id(c);
            var input = c["input"]!;
            var dir = TempFolder();
            if (Str(input["file"], "") != "absent") WriteCaseFile(input, Path.Combine(dir, "commands.json"));
            m.Seq(id, Describe(new CommandStore(dir).Commands), Describe(Commands(c["expected"]!["commands"])));
        }
        m.Report("command-files", 47);
    }

    // ---- history.json ----------------------------------------------------------------------------------

    [Fact]
    public void HistoryCases()
    {
        var file = Load("history.json");
        var m = new Mismatches();
        var now = DateTimeOffset.UtcNow;

        (HistoryStore Store, string Path) Open(JsonNode input)
        {
            var dir = TempFolder();
            var path = System.IO.Path.Combine(dir, "history.json");
            if (input["file_raw"] is { } raw) File.WriteAllText(path, (string)raw!);
            else if (input["file"] is JsonArray entries)
            {
                var stored = entries.Select(e => new HistoryEntry
                {
                    Date = now.AddSeconds(-((int?)e!["age_seconds"] ?? 0)),
                    CommandName = Str(e["commandName"], ""), Original = Str(e["original"], ""), Result = Str(e["result"], ""),
                }).ToList();
                File.WriteAllText(path, JsonSerializer.Serialize(stored));
            }
            return (new HistoryStore(dir, FileProtector.None, () => now), path);
        }

        static int OnDisk(string path)
        {
            try { return JsonSerializer.Deserialize<List<HistoryEntry>>(File.ReadAllText(path))?.Count ?? -1; }
            catch (Exception) { return -1; }
        }

        static IEnumerable<string> Shown(IEnumerable<HistoryEntry> entries) => entries.Select(e => $"{e.CommandName}|{e.Original}|{e.Result}");
        static IEnumerable<string> Wanted(JsonNode? list) =>
            List(list).Select(e => $"{Str(e["commandName"])}|{Str(e["original"])}|{Str(e["result"])}");

        foreach (var key in new[] { "load_cases", "add_cases", "clear_cases", "search_cases" })
        {
            foreach (var c in List(file[key]))
            {
                var id = "history " + Id(c);
                var input = c["input"]!;
                var expected = c["expected"]!;
                var (store, path) = Open(input);
                if (input["enabled"] is { } enabled) store.IsEnabled = (bool)enabled;
                if (input["add"] is { } add)
                    store.Add(Str(add["original"], ""), Str(add["result"], ""), Str(add["commandName"], ""));
                if (key == "clear_cases") store.Clear();
                if (input["query"] is { } query)
                    m.Seq(id, store.Search((string)query!).Select(e => e.Original), List(expected["originals"]).Select(n => (string)n!));
                if (expected["visible"] is { } visible) m.Seq(id + " visible", Shown(store.Entries), Wanted(visible));
                if (expected["file_entries_after_load"] is { } n1) m.Eq(id + " file entries", OnDisk(path), (int)n1);
                if (expected["file_entries_after"] is { } n2) m.Eq(id + " file entries", OnDisk(path), (int)n2);
                if (expected["newest_age_seconds_at_most"] is { } seconds && store.Entries.FirstOrDefault() is { } newest)
                    m.Eq(id + " newest age", (now - newest.Date).TotalSeconds <= (int)seconds, true);
            }
        }
        m.Report("history", 20);
    }
}
