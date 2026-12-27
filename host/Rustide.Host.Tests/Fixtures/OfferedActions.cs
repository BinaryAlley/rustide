using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>The quick actions that the language host lists at a place of <c>App/Use.cs</c>, which can be asked for their changes.</summary>
internal sealed class OfferedActions
{
    private readonly QuickActionsSolution _solution;
    private readonly ulong _version;
    private readonly string _text;

    private OfferedActions(QuickActionsSolution solution, ulong version, string text, JsonNode outcome)
    {
        _solution = solution;
        _version = version;
        _text = text;
        Outcome = outcome;
    }

    /// <summary>The outcome of the request, which is a list.</summary>
    public JsonNode Outcome { get; }

    /// <summary>The actions of the menu, without those of submenus.</summary>
    public IReadOnlyList<JsonNode> Actions => [.. Outcome["actions"]!.AsArray().Select(action => action!)];

    /// <summary>Opens <paramref name="code"/>, in which <c>$</c> is the caret and is taken out, and asks for the actions there.</summary>
    public static Task<OfferedActions> AtAsync(QuickActionsSolution solution, string code)
    {
        uint caret = (uint)code.IndexOf('$', StringComparison.Ordinal);
        return AtAsync(solution, code.Remove((int)caret, 1), caret, caret);
    }

    /// <summary>Opens <paramref name="text"/> and asks for the actions of a selection.</summary>
    public static async Task<OfferedActions> AtAsync(QuickActionsSolution solution, string text, uint start, uint end)
    {
        solution.AssertRequestsAreKnown();
        ulong version = await solution.OpenAsync(solution.UsePath, text).ConfigureAwait(false);
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, start, end).ConfigureAwait(false);
        QuickActionsSolution.ListOf(outcome);
        return new OfferedActions(solution, version, text, outcome);
    }

    public static string TitleOf(JsonNode action) => action["title"]!.GetValue<string>();

    public static string KindOf(JsonNode action) => action["kind"]!.GetValue<string>();

    /// <summary>Returns the action with a title, or the one behind titles that are separated by <c>/</c>, each in the submenu of the one before.</summary>
    public JsonNode Find(string titles)
    {
        JsonNode? found = null;
        foreach (string title in titles.Split('/'))
        {
            JsonNode?[] level = [.. (found is null ? Outcome["actions"]! : found["children"]!).AsArray()];
            found = Array.Find(level, action => TitleOf(action!) == title);
            Assert.True(found is not null, $"`{title}` is not among {string.Join(", ", level.Select(action => TitleOf(action!)))}");
        }
        return found!;
    }

    /// <summary>Asks what an action changes, and returns how that ended.</summary>
    public async Task<JsonNode> OutcomeOfAsync(JsonNode action, string? fixAll = null)
    {
        ulong requestId = _solution.NextNumber();
        await _solution.Host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "quickActionChangesRequest",
            body = new { requestId, path = _solution.UsePath, version = _version, list = QuickActionsSolution.ListOf(Outcome), action = action["action"]!.GetValue<uint>(), fixAll },
        })).ConfigureAwait(false);
        return await _solution.ReceiveOutcomeAsync("quickActionChangesResponse", requestId).ConfigureAwait(false);
    }

    /// <summary>Asks what the action behind <paramref name="titles"/> changes, which must be something, and returns it.</summary>
    public async Task<JsonNode> ChangesOfAsync(string titles)
    {
        JsonNode outcome = await OutcomeOfAsync(Find(titles)).ConfigureAwait(false);
        Assert.True(QuickActionsSolution.KindOf(outcome) == "changes", $"{titles}: {outcome.ToJsonString()}");
        return outcome;
    }

    /// <summary>Returns the texts, by path, that the action behind <paramref name="titles"/> makes of the document and of files that are not open.</summary>
    public async Task<IReadOnlyDictionary<string, string>> ApplyAsync(string titles)
    {
        JsonNode changes = await ChangesOfAsync(titles).ConfigureAwait(false);
        return changes["files"]!.AsArray().ToDictionary(
            file => file!["path"]!.GetValue<string>(),
            file => Apply(file!["version"] is null ? File.ReadAllText(file["path"]!.GetValue<string>()) : _text, file["edits"]!));
    }

    /// <summary>Makes <paramref name="edits"/> in <paramref name="text"/>, failing when they are not in order or overlap.</summary>
    public static string Apply(string text, JsonNode edits)
    {
        StringBuilder made = new();
        int position = 0;
        foreach (JsonNode? edit in edits.AsArray())
        {
            int start = (int)edit!["start"]!.GetValue<uint>();
            int end = (int)edit["end"]!.GetValue<uint>();
            Assert.True(position <= start && start <= end && end <= text.Length, $"the edits do not fit: {edits.ToJsonString()}");
            made.Append(text, position, start - position).Append(edit["text"]!.GetValue<string>());
            position = end;
        }
        return made.Append(text, position, text.Length - position).ToString();
    }
}
