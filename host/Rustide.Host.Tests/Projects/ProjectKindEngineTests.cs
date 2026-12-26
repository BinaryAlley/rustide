using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>
/// Tests for how the host works with the engine of the .NET SDK, with the real program: its cache, the conditions of
/// options, and a <c>global.json</c> (NEWPROJ-057, NEWPROJ-081 and NEWPROJ-082 in specs/shell/new-project.md).
/// </summary>
public sealed class ProjectKindEngineTests(MadeProjectKinds kinds) : IClassFixture<MadeProjectKinds>
{
    /// <summary>Covers NEWPROJ-081: a cache costs time when it is damaged or from another engine, never the answer.</summary>
    [Theory]
    [InlineData("templatecache.json", "not JSON")]
    [InlineData("templatecache.json", "")]
    [InlineData("templatecache.json", "{}")]
    [InlineData("templatecache.json", "null")]
    [InlineData("templatecache.json", """{"Version":"99.0.0.0","Locale":"en","TemplateInfo":[{"Water":1}],"MountPointsInfo":{}}""")]
    [InlineData("templatecache.json", """{"Version":"1.0.0.7","Locale":"en","TemplateInfo":[null,{"Water":1}],"MountPointsInfo":3}""")]
    [InlineData("settings.json", "not JSON")]
    public async Task List_WhenTheCacheIsDamaged_ShouldListTheSame(string file, string content)
    {
        // Arrange
        string cache = Path.Combine(kinds.NewFolder(), "cache");
        ListProjectKindsRequest request = kinds.ListRequest(kinds.NewFolder()) with { CacheFolder = cache };
        ListProjectKindsOutcome.Listed expected = await ListAsync(request);
        await File.WriteAllTextAsync(Path.Combine(cache, expected.SdkVersion, file), content, TestContext.Current.CancellationToken);

        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync(request);

        // Assert
        Assert.Equal(Describe(expected), Describe(listed));
    }

    /// <summary>Covers NEWPROJ-081: two hosts of two windows start with the same cache folder, which is not there yet.</summary>
    [Fact]
    public async Task List_WhenSeveralHostsShareANewCache_ShouldListTheSameInEach()
    {
        // Arrange
        string cache = Path.Combine(kinds.NewFolder(), "cache");
        ListProjectKindsRequest request = kinds.ListRequest(kinds.NewFolder()) with { CacheFolder = cache };

        // Act
        ListProjectKindsOutcome.Listed[] lists = await Task.WhenAll(Enumerable.Range(0, 4).Select(_ => ListAsync(request)));
        ListProjectKindsOutcome.Listed after = await ListAsync(request);

        // Assert
        Assert.All(lists, list => Assert.Equal(Describe(after), Describe(list)));
        Assert.DoesNotContain(FolderContents.Files(cache), file => file.EndsWith(".new", StringComparison.Ordinal));
    }

    /// <summary>Covers NEWPROJ-081: the folder for the cache cannot be made.</summary>
    [Fact]
    public async Task List_WhenThereCanBeNoCache_ShouldListTheSame()
    {
        // Arrange
        string file = Path.Combine(kinds.NewFolder(), "file");
        await File.WriteAllTextAsync(file, "mine", TestContext.Current.CancellationToken);

        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync(kinds.ListRequest(kinds.NewFolder()) with { CacheFolder = file });

        // Assert
        Assert.Contains(listed.Kinds, kind => kind.ShortNames.Contains("console"));
        Assert.Equal("mine", await File.ReadAllTextAsync(file, TestContext.Current.CancellationToken));
    }

    /// <summary>Covers NEWPROJ-082: conditions as combinations of the values of all options that they name, or none when that cannot be told.</summary>
    [Fact]
    public async Task List_WhenOptionsDependOnOthers_ShouldNameEveryCombination()
    {
        // Arrange
        string settings = await InstallAsync("""
            "Warm": { "type": "parameter", "datatype": "bool", "defaultValue": "false" },
            "Water": { "type": "parameter", "datatype": "choice", "defaultValue": "lake", "choices": [ { "choice": "lake" }, { "choice": "river" }, { "choice": "sea" } ] },
            "Depth": { "type": "parameter", "datatype": "integer", "defaultValue": "3" },
            "Secret": { "type": "parameter", "datatype": "bool", "defaultValue": "true" },
            "Either": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "isEnabled": "(Warm || Water == \"sea\")" },
            "Both": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "isEnabled": "(Water == \"river\" && Warm)" },
            "Always": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "isEnabled": "(Warm || !Warm)" },
            "ByNumber": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "isEnabled": "(Depth == 4)" },
            "ByHidden": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "isEnabled": "(Secret && Warm)" }
            """);

        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync(kinds.ListRequest(kinds.NewFolder()) with { UserSettingsFolder = settings });

        // Assert
        IReadOnlyList<ProjectKindOption> options = Assert.Single(listed.Kinds, kind => kind.Group == "River.Conditions").Editions[0].Options;
        Assert.DoesNotContain(options, option => option.Name == "Secret");
        Assert.Equal(["Warm=true Water=lake", "Warm=true Water=river", "Warm=true Water=sea", "Warm=false Water=sea"], CombinationsOf("Either"));
        Assert.Equal(["Warm=true Water=river"], CombinationsOf("Both"));
        Assert.Equal(["Warm=true"], CombinationsOf("ByHidden"));
        Assert.All(options.Where(option => option.Name is "Always" or "ByNumber"), option => Assert.Null(option.UsableWith));

        string[] CombinationsOf(string name)
        {
            ProjectKindOptionUse use = Assert.Single(options, option => option.Name == name).UsableWith!;
            return [.. use.ValueCombinations.Select(values => string.Join(' ', use.OptionNames.Zip(values, (option, value) => $"{option}={value}").Order(StringComparer.Ordinal)))];
        }
    }

    /// <summary>Covers NEWPROJ-082: an option that can never have an effect says so with no combination, and still names what it depends on.</summary>
    [Fact]
    public async Task List_WhenAnOptionCanNeverBeUsed_ShouldNameNoCombination()
    {
        // Arrange
        string settings = await InstallAsync("""
            "Warm": { "type": "parameter", "datatype": "bool", "defaultValue": "false" },
            "Never": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "isEnabled": "(Warm && !Warm)" }
            """);

        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync(kinds.ListRequest(kinds.NewFolder()) with { UserSettingsFolder = settings });

        // Assert
        IReadOnlyList<ProjectKindOption> options = Assert.Single(listed.Kinds, kind => kind.Group == "River.Conditions").Editions[0].Options;
        ProjectKindOptionUse? use = Assert.Single(options, option => option.Name == "Never").UsableWith;
        Assert.NotNull(use);
        Assert.Equal(["Warm"], use.OptionNames);
        Assert.Empty(use.ValueCombinations);
    }

    /// <summary>Covers NEWPROJ-057 and NEWPROJ-085: a <c>global.json</c> that asks for an installed SDK, and that is named when the SDK does not offer something.</summary>
    [Fact]
    public async Task Create_WhenAGlobalJsonChoosesTheSdk_ShouldUseItAndNameTheFile()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string version = (await ListAsync(kinds.ListRequest(folder))).SdkVersion;
        string globalJson = Path.Combine(folder, "global.json");
        await File.WriteAllTextAsync(globalJson, $$"""{ "sdk": { "version": "{{version}}", "rollForward": "disable" } }""", TestContext.Current.CancellationToken);
        CreateProjectRequest request = kinds.CreateRequest("Options", folder);

        // Act
        ProjectCreationReport refused = await ProjectsProgram.CreateAsync(kinds, request with { Group = "River.Lake" });
        ProjectCreationReport created = await ProjectsProgram.CreateAsync(kinds, request);

        // Assert
        Assert.Equal(new CreationRefusal.NotOffered(MissingOffer.Kind, "River.Lake", version, globalJson), refused.Refusal);
        Assert.Single(created.Created.ProjectPaths);
    }

    private static string Describe(ListProjectKindsOutcome.Listed listed) => JsonSerializer.Serialize(listed, HostOutput.TypeInfoOf<ListProjectKindsOutcome.Listed>());

    private async Task<ListProjectKindsOutcome.Listed> ListAsync(ListProjectKindsRequest request) =>
        Assert.IsType<ListProjectKindsOutcome.Listed>(await ProjectsProgram.ListAsync(kinds, request));

    // Makes the kind `River.Conditions` with these options, and returns a folder of settings that names it as `dotnet new install` does.
    private async Task<string> InstallAsync(string options)
    {
        string folder = kinds.NewFolder();
        string kind = Path.Combine(folder, "kind");
        string configuration = Directory.CreateDirectory(Path.Combine(kind, ".template.config")).FullName;
        await File.WriteAllTextAsync(Path.Combine(kind, "Water1.csproj"), "<Project />", TestContext.Current.CancellationToken);
        await File.WriteAllTextAsync(Path.Combine(configuration, "template.json"), $$"""
            { "author": "Rustide", "classifications": [ "Water" ], "identity": "River.Conditions", "name": "Conditions", "shortName": "river-conditions",
              "tags": { "language": "C#", "type": "project" }, "sourceName": "Water1", "symbols": { {{options}} } }
            """, TestContext.Current.CancellationToken);
        await File.WriteAllTextAsync(Path.Combine(configuration, "dotnetcli.host.json"), """{ "symbolInfo": { "Secret": { "isHidden": true } } }""", TestContext.Current.CancellationToken);
        string settings = Directory.CreateDirectory(Path.Combine(folder, "settings")).FullName;
        string packages = JsonSerializer.Serialize(new { Packages = new[] { new { Details = new { }, InstallerId = Guid.NewGuid(), LastChangeTime = DateTime.UtcNow, MountPointUri = kind } } });
        await File.WriteAllTextAsync(Path.Combine(settings, "packages.json"), packages, TestContext.Current.CancellationToken);
        return settings;
    }
}
