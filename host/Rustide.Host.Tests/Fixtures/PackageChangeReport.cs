using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Everything that a host for packages said about one change that it tried out.</summary>
/// <param name="Answer">Its answer.</param>
/// <param name="Batches">What came before the answer, in order.</param>
internal sealed record PackageChangeReport(PackageAnswer Answer, IReadOnlyList<BuildOutputNotification> Batches)
{
    public IReadOnlyList<BuildOutput> Outputs => [.. Batches.SelectMany(batch => batch.Outputs)];

    /// <summary>The errors among the output, in order.</summary>
    public IReadOnlyList<BuildDiagnostic> Errors =>
        [.. Outputs.Select(output => output.Diagnostic).OfType<BuildDiagnostic>().Where(diagnostic => diagnostic.Severity == BuildSeverity.Error)];

    /// <summary>
    /// The effects, each as <c>name before>after frameworks</c>, in the order of this text. A version that is not there is empty, and the frameworks are
    /// in order.
    /// </summary>
    public IReadOnlyList<string> Effects =>
    [
        .. Answer.List("prepared", "effects")
            .Select(effect => $"{Text(effect["name"])} {Text(effect["versionBefore"])}>{Text(effect["versionAfter"])} {string.Join(' ', Texts(effect["frameworks"]!))}")
            .Order(StringComparer.Ordinal),
    ];

    /// <summary>The effects that change a version, or let a package come or go. Whether the others belong to the answer is not said anywhere.</summary>
    public IReadOnlyList<string> VersionEffects => [.. Effects.Where(effect => effect.Split(' ')[1].Split('>') is var versions && versions[0] != versions[1])];

    /// <summary>The packages that others still need, each as <c>name: who, who</c>, all in order.</summary>
    public IReadOnlyList<string> StillNeeded =>
        [.. Answer.List("prepared", "stillNeeded").Select(package => $"{Text(package["name"])}: {string.Join(", ", Texts(package["neededBy"]!))}").Order(StringComparer.Ordinal)];

    /// <summary>The names and versions of the packages that want their license accepted, in order.</summary>
    public IReadOnlyList<string> Licensed =>
        [.. Answer.List("prepared", "licenses").Select(demand => $"{Text(demand["package"]!["name"])}/{Text(demand["package"]!["version"])}").Order(StringComparer.Ordinal)];

    /// <summary>Returns what the answer says about the license of the package <paramref name="name"/>.</summary>
    public JsonObject LicenseOf(string name) => Assert.Single(Answer.List("prepared", "licenses"), demand => Text(demand["package"]!["name"]) == name);

    private static string Text(JsonNode? text) => text?.GetValue<string>() ?? "";

    private static IEnumerable<string> Texts(JsonNode texts) => texts.AsArray().Select(Text).Order(StringComparer.Ordinal);
}
