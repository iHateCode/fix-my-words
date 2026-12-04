// A fake OpenRouter for testing the Windows app, like the Mac UI tests' StubOpenRouter.
// It replays the recorded answers in shared/tests/ai-streams.json.
//
//   dotnet run --project windows/tools/FakeOpenRouter -- --port 5099 --case normal
//
// POST /api/v1/chat/completions  replays one case: the one named by the X-Fake-Case header, else by --case.
// GET  /api/v1/models            a short model list.
// GET  /api/v1/key               200 for "Bearer sk-or-uitest", else 401.
// GET  /cases                    the case ids.   GET /requests   what was asked so far.   DELETE /requests   forget them.
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

var options = ParseArguments(args);
var port = int.Parse(options.GetValueOrDefault("port", "5099"));
var defaultCase = options.GetValueOrDefault("case", "normal");
var lineDelay = TimeSpan.FromMilliseconds(int.Parse(options.GetValueOrDefault("delay-ms", "0")));
var casesPath = options.GetValueOrDefault("cases") ?? FindCasesFile();
var cases = LoadCases(casesPath);
var recorded = new List<object>();
var gate = new object();

var builder = WebApplication.CreateBuilder();
builder.Logging.ClearProviders();
builder.WebHost.UseUrls($"http://127.0.0.1:{port}");
var app = builder.Build();

app.MapGet("/cases", () => cases.Keys);
app.MapGet("/requests", () => { lock (gate) return recorded.ToArray(); });
app.MapDelete("/requests", () => { lock (gate) recorded.Clear(); return Results.NoContent(); });

app.MapGet("/api/v1/models", () => Results.Json(new
{
    data = new[]
    {
        new { id = "openai/gpt-6-luna", name = "GPT-6 Luna" },
        new { id = "google/gemini-3.8-flash", name = "Gemini 3.8 Flash" },
    },
}));

app.MapGet("/api/v1/key", (HttpRequest request) =>
    request.Headers.Authorization.ToString() == "Bearer sk-or-uitest"
        ? Results.Text("""{"data":{}}""", "application/json")
        : Results.Text("""{"error":{"code":401,"message":"No auth"}}""", "application/json", statusCode: 401));

app.MapPost("/api/v1/chat/completions", async (HttpRequest request, HttpResponse response) =>
{
    using var reader = new StreamReader(request.Body, Encoding.UTF8);
    var body = JsonNode.Parse(await reader.ReadToEndAsync());
    var messages = body?["messages"]?.AsArray();
    var user = messages?.LastOrDefault(m => m?["role"]?.GetValue<string>() == "user")?["content"]?.GetValue<string>() ?? "";
    lock (gate)
    {
        recorded.Add(new
        {
            model = body?["model"]?.GetValue<string>(),
            effort = body?["reasoning"]?["effort"]?.GetValue<string>(),
            instruction = Between(user, "Instruction: ", "\n\n<text>"),
            text = Between(user, "<text>\n", "\n</text>"),
        });
    }

    var id = request.Headers["X-Fake-Case"].FirstOrDefault() ?? defaultCase;
    if (!cases.TryGetValue(id, out var reply))
    {
        response.StatusCode = 404;
        await response.WriteAsync($"{{\"error\":{{\"code\":404,\"message\":\"No such case: {id}\"}}}}");
        return;
    }

    response.StatusCode = reply.Status;
    if (reply.Lines is null)
    {
        response.ContentType = "application/json";
        await response.WriteAsync(reply.Body ?? "");
        return;
    }
    response.ContentType = "text/event-stream";
    response.Headers.CacheControl = "no-cache";
    foreach (var line in reply.Lines)
    {
        await response.WriteAsync(line + "\n\n", request.HttpContext.RequestAborted);
        await response.Body.FlushAsync(request.HttpContext.RequestAborted);
        if (lineDelay > TimeSpan.Zero) await Task.Delay(lineDelay, request.HttpContext.RequestAborted);
    }
});

Console.WriteLine($"FakeOpenRouter on http://127.0.0.1:{port}/api/v1  (default case '{defaultCase}', {cases.Count} cases from {casesPath})");
app.Run();

static Dictionary<string, string> ParseArguments(string[] args)
{
    var result = new Dictionary<string, string>();
    for (var i = 0; i + 1 < args.Length; i += 2)
        if (args[i].StartsWith("--")) result[args[i][2..]] = args[i + 1];
    return result;
}

static string FindCasesFile()
{
    for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
    {
        var candidate = Path.Combine(dir.FullName, "shared", "tests", "ai-streams.json");
        if (File.Exists(candidate)) return candidate;
    }
    throw new FileNotFoundException("shared/tests/ai-streams.json not found above " + AppContext.BaseDirectory + "; pass --cases <path>");
}

static Dictionary<string, Reply> LoadCases(string path)
{
    var doc = JsonNode.Parse(File.ReadAllText(path))!;
    var result = new Dictionary<string, Reply>();
    foreach (var c in doc["stream_cases"]!.AsArray())
    {
        var input = c!["input"]!;
        var lines = input["lines"]?.AsArray().Select(l => l!.GetValue<string>()).ToArray();
        result[c["id"]!.GetValue<string>()] = new Reply(input["status"]!.GetValue<int>(), lines, input["body"]?.GetValue<string>());
    }
    return result;
}

static string? Between(string s, string start, string end)
{
    var a = s.IndexOf(start, StringComparison.Ordinal);
    if (a < 0) return null;
    a += start.Length;
    var b = s.IndexOf(end, a, StringComparison.Ordinal);
    return b < 0 ? null : s[a..b];
}

record Reply(int Status, string[]? Lines, string? Body);
