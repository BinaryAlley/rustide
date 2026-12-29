using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>An answer of a host for packages.</summary>
/// <param name="RequestId">The request that it ends.</param>
/// <param name="Type">The type of the message, such as <c>searchPackagesResponse</c>.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record PackageAnswer(ulong RequestId, string Type, JsonObject Outcome)
{
    private static readonly JsonSerializerOptions Readable = new() { WriteIndented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    public string Kind => Outcome["kind"]!.GetValue<string>();

    /// <summary>The kind of the failure and, of one that a source has, its trouble, such as <c>source: timedOut</c>.</summary>
    public string Failure
    {
        get
        {
            Assert.True(Kind == "failed", $"the request did not fail: {Text(Outcome)}");
            return FailureOf(Outcome["failure"]!);
        }
    }

    /// <summary>Returns the entries of the list <paramref name="name"/> in the outcome, failing when the request did not end as <paramref name="kind"/>.</summary>
    public JsonObject[] List(string kind, string name)
    {
        AssertKind(kind);
        return [.. Outcome[name]!.AsArray().Select(entry => entry!.AsObject())];
    }

    /// <summary>Returns the details of an answer that describes a package.</summary>
    public JsonObject Details()
    {
        AssertKind("described");
        return Outcome["details"]!.AsObject();
    }

    public void AssertKind(string kind) => Assert.True(Kind == kind, $"the request did not end as {kind}: {Text(Outcome)}");

    /// <summary>Fails when the outcome is not <paramref name="expected"/>, as <see cref="AssertSame"/>.</summary>
    public void AssertIs(string expected) => AssertSame(expected, Outcome);

    /// <summary>
    /// Fails when <paramref name="actual"/> is not the JSON <paramref name="expected"/>. The order of the fields does not matter, and a field that is
    /// <c>null</c> is the same as one that is missing, as for the frontend.
    /// </summary>
    public static void AssertSame(string expected, JsonNode? actual) => Assert.Equal(Text(JsonNode.Parse(expected)), Text(actual));

    /// <summary>Returns what <see cref="Failure"/> says about <paramref name="failure"/>.</summary>
    public static string FailureOf(JsonNode failure)
    {
        string kind = failure["kind"]!.GetValue<string>();
        return kind == "source" ? $"source: {failure["trouble"]!.GetValue<string>()}" : kind;
    }

    private static string Text(JsonNode? node) => Normal(node)?.ToJsonString(Readable) ?? "null";

    private static JsonNode? Normal(JsonNode? node) => node switch
    {
        JsonObject fields => new JsonObject(fields.Where(field => field.Value is not null).OrderBy(field => field.Key, StringComparer.Ordinal)
            .Select(field => KeyValuePair.Create(field.Key, Normal(field.Value)))),
        JsonArray entries => new JsonArray([.. entries.Select(Normal)]),
        _ => node?.DeepClone(),
    };
}
