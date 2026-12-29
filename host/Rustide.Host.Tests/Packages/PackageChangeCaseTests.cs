using System.Text.Json.Nodes;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for the helpers of the tests about changing packages: that a real restore does what <see cref="PackageChangeCase"/> and
/// <see cref="HostileProjects"/> say. What is tried out has to behave like the restore that follows (NUGET-049).
/// </summary>
public sealed class PackageChangeCaseTests(HostileProjects projects) : IClassFixture<HostileProjects>
{
    [Fact]
    public async Task Cases_WhenTheProjectsAreRestored_ShouldBeAsExpected()
    {
        // Arrange: a project for each case, as it is after the change.
        PackageChangeCase[] cases = [.. PackageChangeCase.Fitting, .. PackageChangeCase.Failing];
        PackagePlaces places = projects.Places;
        projects.Renew();
        string[] names = [.. cases.Select((_, number) => $"Case{number}")];
        foreach ((string name, PackageChangeCase change) in names.Zip(cases))
        {
            places.WriteProject(name, change.ItemsAfter, change.Project == "Frameworks" ? ChangeableProjects.TwoFrameworks : null);
        }
        places.Solution.WriteFile("Shop.slnx", $"<Solution>{string.Concat(names.Select(name => $"""<Project Path="{name}/{name}.csproj" />"""))}</Solution>");

        // Act
        BuildReport report = await places.RestoreAsync();
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        List<string> differences = [];
        foreach ((string name, PackageChangeCase change) in names.Zip(cases))
        {
            string[] codes =
            [
                .. report.Diagnostics.Where(reported => reported.Diagnostic.Severity == BuildSeverity.Error && Path.GetFileNameWithoutExtension(reported.Diagnostic.File) == name)
                    .Select(reported => reported.Diagnostic.Code!).Distinct(),
            ];
            string[] effects = change.ErrorCode is null ? Difference(await ListAsync(program, change.Project), await ListAsync(program, name)) : [];
            if (!codes.SequenceEqual(change.ErrorCode is null ? [] : [change.ErrorCode]) || !effects.SequenceEqual(change.Effects))
            {
                differences.Add($"{change.Name}: {string.Join(", ", codes.Concat(effects))}");
            }
        }

        // Assert
        Assert.Empty(differences);
        await program.EndAsync();
    }

    /// <summary>Without this the tests that nothing of a package runs would show nothing.</summary>
    [Fact]
    public async Task Acting_WhenAProjectWithItIsBuilt_ShouldLeaveItsTrace()
    {
        // Arrange
        projects.Renew();
        projects.Places.WriteProject("Built", PackageChangeCase.Reference("Acting/1.0.0"));
        projects.Places.Solution.WriteFile("Shop.slnx", """<Solution><Project Path="Built/Built.csproj" /></Solution>""");
        using BuildProgram program = new([.. projects.Places.Variables.Select(variable => (variable.Key, variable.Value))]);

        // Act
        await program.BuildAsync(BuildProgram.RequestFor(projects.Places.Solution));

        // Assert
        Assert.True(File.Exists(projects.Places.Solution.PathOf($"Built/{HostileProjects.TraceName}")), "the package did nothing");
    }

    /// <summary>What a restore makes of the packages that try to do harm, so that the tests of the host can expect the same.</summary>
    [Theory]
    [MemberData(nameof(HostileNames))]
    public async Task Hostile_WhenAProjectWithItIsRestored_ShouldFailWhereItIsExpected(string name)
    {
        // Arrange
        projects.Renew();
        projects.Places.WriteProject($"With{name}", PackageChangeCase.Reference($"{name}/1.0.0"));
        projects.Places.Solution.WriteFile("Shop.slnx", $"""<Solution><Project Path="With{name}/With{name}.csproj" /></Solution>""");

        // Act
        BuildReport report = await projects.Places.RestoreAsync();

        // Assert
        string expected = HostileProjects.FailingNames.Contains(name) ? "failed" : "succeeded";
        Assert.True(expected == report.Response.Outcome, string.Join('\n', report.Outputs.Select(output => output.Text).Prepend(report.Response.Outcome)));
        projects.AssertNothingOutside();
    }

    public static TheoryData<string> HostileNames() => [.. HostileProjects.Names];

    // The packages of a project, by their names, with a line for each version and its frameworks.
    private async Task<Dictionary<(string Name, string Framework), string>> ListAsync(PackagesProgram program, string project)
    {
        PackageAnswer answer = await program.AskAsync(
            PackageRequest.Installed(projects.Places.Solution.PathOf($"{project}/{project}.csproj"), projects.Places.Solution.PathOf($"{project}/obj")));
        return answer.List("listed", "packages")
            .SelectMany(package => package["frameworks"]!.AsArray().Select(framework => (Name: Text(package["name"]), Framework: Text(framework), Version: Text(package["version"]))))
            .ToDictionary(package => (package.Name, package.Framework), package => package.Version);
    }

    private static string[] Difference(Dictionary<(string Name, string Framework), string> before, Dictionary<(string Name, string Framework), string> after) =>
    [
        .. before.Keys.Union(after.Keys)
            .Select(key => (key.Name, key.Framework, Versions: $"{before.GetValueOrDefault(key)}>{after.GetValueOrDefault(key)}"))
            .Where(change => change.Versions.Split('>') is var versions && versions[0] != versions[1])
            .GroupBy(change => $"{change.Name} {change.Versions}", change => change.Framework)
            .Select(change => $"{change.Key} {string.Join(' ', change.Order(StringComparer.Ordinal))}")
            .Order(StringComparer.Ordinal),
    ];

    private static string Text(JsonNode? text) => text!.GetValue<string>();
}
