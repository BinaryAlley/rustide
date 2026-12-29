using System.Globalization;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for listing the packages of a project (<c>listInstalledPackagesRequest</c>), from what a real restore wrote and
/// without asking a source (NUGET-036, NUGET-038, NUGET-050 and NUGET-057).
/// </summary>
public sealed class InstalledPackagesTests(RestoredProjects projects) : IClassFixture<RestoredProjects>
{
    private const string River = """ "name": "River", "version": "1.2.0", "description": "Still water.", "authors": "Ann, Ben" """;
    private const string Water = """{ "name": "Water", "version": "1.0.0", "level": { "kind": "transitive" }, "frameworks": ["net11.0"], "description": "Wet.", "authors": "Cleo" }""";
    private const string Pond = """ "name": "Pond", "description": "Still water.", "authors": "Ann, Ben" """;

    /// <summary>Covers NUGET-050: the packages that the project names, and those that came with them.</summary>
    [Fact]
    public async Task List_WhenAPackageBringsAnother_ShouldTellThemApart()
    {
        // Act and assert
        await AssertListedAsync("Simple", $$"""[{ {{River}}, "level": { "kind": "topLevel", "versionRange": "[1.2.0, )" }, "frameworks": ["net11.0"] }, {{Water}}]""");
    }

    /// <summary>Covers NUGET-050: what a project brings is transitive, it is no package itself, and no project is evaluated: this one is none any more.</summary>
    [Fact]
    public async Task List_WhenAProjectBringsPackages_ShouldListThemWithoutTheProject()
    {
        // Act and assert
        await AssertListedAsync("Above", $$"""[{ {{River}}, "level": { "kind": "transitive" }, "frameworks": ["net11.0"] }, {{Water}}]""");
    }

    /// <summary>Covers NUGET-057: a range and a floating version, as NuGet writes them.</summary>
    [Fact]
    public async Task List_WhenAProjectAsksForRanges_ShouldTellThemAndTheObstacle()
    {
        // Act and assert
        await AssertListedAsync("Ranges", $$"""
            [
              { {{Pond}}, "version": "1.4.0", "level": { "kind": "topLevel", "versionRange": "[1.*, )", "obstacle": "versionRange" }, "frameworks": ["net11.0"] },
              { {{River.Replace("1.2.0", "1.0.0", StringComparison.Ordinal)}}, "level": { "kind": "topLevel", "versionRange": "[1.0.0, 2.0.0)", "obstacle": "versionRange" }, "frameworks": ["net11.0"] },
              {{Water}}
            ]
            """);
    }

    /// <summary>Covers NUGET-057.</summary>
    [Fact]
    public async Task List_WhenTheVersionsAreCentral_ShouldTellTheObstacle()
    {
        // Act
        PackageAnswer answer = await ListAsync("Central");

        // Assert
        JsonObject river = Assert.Single(answer.List("listed", "packages"), package => package["name"]!.GetValue<string>() == "River");
        Assert.Equal(("1.2.0", "topLevel", "centralVersions"), (river["version"]!.GetValue<string>(), river["level"]!["kind"]!.GetValue<string>(), river["level"]!["obstacle"]?.GetValue<string>()));
    }

    /// <summary>Covers NUGET-036 and NUGET-057.</summary>
    [Fact]
    public async Task List_WhenTheSdkBringsAPackage_ShouldTellTheObstacle()
    {
        // Act and assert
        await AssertListedAsync("FromSdk", $$"""
            [{ {{River}}, "level": { "kind": "topLevel", "versionRange": "[1.2.0, )", "obstacle": "fromSdk" }, "frameworks": ["net11.0"] }, {{Water}}]
            """);
    }

    /// <summary>Covers NUGET-050 and NUGET-057: a package once, but once for each version when frameworks have different ones.</summary>
    [Fact]
    public async Task List_WhenAProjectHasSeveralFrameworks_ShouldTellWhichHaveAPackage()
    {
        // Act
        PackageAnswer answer = await ListAsync("Several");

        // Assert
        JsonObject[] packages = answer.List("listed", "packages");
        Assert.Equal(["net10.0", "net11.0"], Texts(answer.Outcome["frameworks"]!).Order(StringComparer.Ordinal));
        Assert.Equal(
            ["Dry 1.0.0 net10.0", "Dry 2.0.0 net11.0", "Pond 1.0.0 net10.0", "River 1.2.0 net10.0 net11.0", "Water 1.0.0 net10.0 net11.0"],
            packages.Select(package => $"{package["name"]} {package["version"]} {string.Join(' ', Texts(package["frameworks"]!).Order(StringComparer.Ordinal))}").Order(StringComparer.Ordinal));
        Assert.Equal(["Dry", "Dry", "Pond", "River", "Water"], packages.Select(package => package["name"]!.GetValue<string>()));
        Assert.Equal(("someFrameworks", null), (ObstacleOf("Pond"), ObstacleOf("River")));

        string? ObstacleOf(string name) => Assert.Single(packages, package => package["name"]!.GetValue<string>() == name)["level"]!["obstacle"]?.GetValue<string>();
    }

    /// <summary>Covers NUGET-050: the notes still name a package that is not on this computer.</summary>
    [Fact]
    public async Task List_WhenAPackageIsNotOnThisComputer_ShouldListItWithoutDescription()
    {
        // Act and assert
        await AssertListedAsync("Gone", """[{ "name": "Lost", "version": "1.0.0", "level": { "kind": "topLevel", "versionRange": "[1.0.0, )" }, "frameworks": ["net11.0"] }]""");
    }

    /// <summary>Covers NUGET-050: a package that the restore did not find has no version.</summary>
    [Fact]
    public async Task List_WhenTheRestoreFoundNoVersion_ShouldListThePackageWithoutOne()
    {
        // Act and assert
        await AssertListedAsync("Unfound", """[{ "name": "Nowhere", "level": { "kind": "topLevel", "versionRange": "[1.0.0, )" }, "frameworks": ["net11.0"] }]""");
    }

    [Fact]
    public async Task List_WhenAProjectHasNoPackages_ShouldListNone()
    {
        // Act and assert
        await AssertListedAsync("Bare", "[]");
    }

    /// <summary>Covers NUGET-050: also for a project with <c>packages.config</c>, about which no restore writes notes.</summary>
    [Theory]
    [InlineData("Never")]
    [InlineData("Old")]
    [InlineData("Nonexistent")]
    public async Task List_WhenAProjectWasNeverRestored_ShouldSaySo(string project)
    {
        // Act
        PackageAnswer answer = await ListAsync(project);

        // Assert
        answer.AssertIs("""{ "kind": "notRestored" }""");
    }

    /// <summary>Covers NUGET-050: notes about another project count as none.</summary>
    [Fact]
    public async Task List_WhenTheNotesAreAboutAnotherProject_ShouldSayNotRestored()
    {
        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(projects.Places, PackageRequest.Installed(projects.ProjectOf("Never"), projects.Places.Solution.PathOf("Simple/obj")));

        // Assert
        answer.AssertIs("""{ "kind": "notRestored" }""");
    }

    /// <summary>Covers NUGET-050: notes that cannot be read count as none.</summary>
    [Theory]
    [InlineData("empty", "")]
    [InlineData("cut", """{ "version": 3, "targets": { "net11.0": { "River/1.2.0": { """)]
    [InlineData("other", """[ "River" ]""")]
    public async Task List_WhenTheNotesAreBroken_ShouldSayNotRestored(string folder, string notes)
    {
        // Arrange
        projects.Places.Solution.WriteFile($"{folder}/obj/project.assets.json", notes);

        // Act
        PackageAnswer answer = await ListAsync(folder);

        // Assert
        answer.AssertIs("""{ "kind": "notRestored" }""");
    }

    /// <summary>Covers NUGET-065: the first 10,000 stay, and those that are missing are counted, also one whose name is too long.</summary>
    [Fact]
    public async Task List_WhenThereAreTooManyPackages_ShouldListTheFirstAndCountTheOthers()
    {
        // Arrange: the notes about Simple, with 10,000 packages more that sort behind River and Water, and one whose name is too long.
        JsonNode notes = JsonNode.Parse(await File.ReadAllTextAsync(projects.NotesOf("Simple"), TestContext.Current.CancellationToken))!;
        string project = projects.ProjectOf("Many");
        notes["project"]!["restore"]!["projectUniqueName"] = project;
        notes["project"]!["restore"]!["projectPath"] = project;
        foreach (string name in Enumerable.Range(0, 10_000).Select(number => "Z" + number.ToString("D5", CultureInfo.InvariantCulture)).Append(new string('a', 257)))
        {
            notes["targets"]!.AsObject().Single().Value![$"{name}/1.0.0"] = new JsonObject { ["type"] = "package" };
            notes["libraries"]![$"{name}/1.0.0"] = new JsonObject { ["sha512"] = "", ["type"] = "package", ["path"] = $"{name}/1.0.0".ToLowerInvariant(), ["files"] = new JsonArray() };
        }
        projects.Places.Solution.WriteFile("Many/obj/project.assets.json", notes.ToJsonString());

        // Act
        PackageAnswer answer = await ListAsync("Many");

        // Assert
        JsonObject[] packages = answer.List("listed", "packages");
        Assert.Equal((10_000, 3u), (packages.Length, answer.Outcome["leftOutCount"]!.GetValue<uint>()));
        Assert.Equal(["River", "Water", "Z00000"], packages.Take(3).Select(package => package["name"]!.GetValue<string>()));
        Assert.Equal("Z09997", packages[^1]["name"]!.GetValue<string>());
    }

    private static IEnumerable<string> Texts(JsonNode texts) => texts.AsArray().Select(text => text!.GetValue<string>());

    // Lists the packages of a project; no test in this class may ever make the host ask the source.
    private async Task<PackageAnswer> ListAsync(string project)
    {
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(projects.Places, projects.RequestFor(project));
        Assert.Empty(projects.Server.Requests);
        return answer;
    }

    private async Task AssertListedAsync(string project, string packages) =>
        (await ListAsync(project)).AssertIs($$"""{ "kind": "listed", "frameworks": ["net11.0"], "packages": {{packages}}, "leftOutCount": 0 }""");
}
