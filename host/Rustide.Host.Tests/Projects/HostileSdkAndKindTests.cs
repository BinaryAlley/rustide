using System.Diagnostics;
using System.Text.Json;
using Rustide.Host.Evaluation;
using Rustide.Host.Projects;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>
/// Tests for what a folder with an SDK of its own, an installed kind with odd contents and a cache of somebody else can do
/// to the listing and creating of projects, with the real program (NEWPROJ-061, NEWPROJ-081, NEWPROJ-082 and NEWPROJ-097 in
/// specs/shell/new-project.md).
/// </summary>
public sealed class HostileSdkAndKindTests(MadeProjectKinds kinds) : IClassFixture<MadeProjectKinds>
{
    // Of the same .NET as this process, because the host leaves out an SDK that needs a newer one.
    private static readonly string OwnVersion = $"{Environment.Version.Major}.{Environment.Version.Minor}.999";

    /// <summary>
    /// Covers NEWPROJ-081 and NEWPROJ-097: listing runs no code that lies in the folder, because an agent needs no permission for it. A <c>global.json</c> can
    /// name a folder beside it as the place of the SDK. The host is started in the current folder of Rustide, and when that is the folder of the solution, as it is for
    /// an agent that starts the program for MCP there, it loads the libraries that lie in it into itself and runs them.
    /// </summary>
    [Fact]
    public async Task List_WhenAGlobalJsonBringsAnSdkOfItsOwn_ShouldNotRunIt()
    {
        // Arrange
        string folder = kinds.NewFolder();
        Assert.True(MSBuildRegistration.TryRegister(AppContext.BaseDirectory, out string? failure), failure);
        string own = Directory.CreateDirectory(Path.Combine(folder, "own", "sdk", OwnVersion)).FullName;
        foreach (string file in Directory.EnumerateFiles(MSBuildRegistration.SdkFolder!))
        {
            File.Copy(file, Path.Combine(own, Path.GetFileName(file)));
        }
        await File.WriteAllTextAsync(
            Path.Combine(folder, "global.json"), $$"""{ "sdk": { "version": "{{OwnVersion}}", "paths": [ "own" ] } }""", TestContext.Current.CancellationToken);

        // Act
        ListProjectKindsOutcome outcome = await ListFromAsync(folder);

        // Assert
        ListProjectKindsOutcome.Listed? listed = outcome as ListProjectKindsOutcome.Listed;
        Assert.False(listed?.SdkVersion == OwnVersion, "the libraries that lie in the folder have listed the kinds");
    }

    /// <summary>
    /// Covers NEWPROJ-082 and NEWPROJ-088: a kind that cannot be told is left out, and all others are listed. The frontend rejects the whole list when one text in it
    /// is empty that must not be.
    /// </summary>
    /// <param name="symbols">The options of the odd kind.</param>
    [Theory]
    [InlineData("""{ "Water": { "type": "parameter", "datatype": "choice", "defaultValue": "", "choices": [ { "choice": "" }, { "choice": "sea" } ] } }""")]
    [InlineData("""{ "": { "type": "parameter", "datatype": "bool", "defaultValue": "false" } }""")]
    [InlineData("""{ "Warm": { "type": "parameter", "datatype": "bool", "isEnabled": "((((" } }""")]
    [InlineData("""{ "Warm": { "type": "parameter", "datatype": "bool", "isEnabled": 3 } }""")]
    [InlineData("""{ "Warm": { "type": "parameter", "datatype": "bool" }, "warm": { "type": "parameter", "datatype": "bool", "isEnabled": "(Warm)" } }""")]
    public async Task List_WhenAnInstalledKindIsOdd_ShouldOfferTheOthersInAValidMessage(string symbols)
    {
        // Arrange
        string settings = await InstallAsync(symbols);

        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync(settings);

        // Assert
        Assert.Contains(listed.Kinds, kind => kind.ShortNames.Contains("console"));
        IEnumerable<ProjectKindOption> options = listed.Kinds.SelectMany(kind => kind.Editions).SelectMany(edition => edition.Options);
        Assert.All(options, option =>
        {
            Assert.NotEmpty(option.DisplayName);
            Assert.All(option.Type is ProjectKindOptionType.Choice { Choices: var choices } ? choices : [], choice => Assert.NotEmpty(choice.DisplayName));
        });
    }

    /// <summary>Covers NEWPROJ-082: a condition that is nested very deeply costs its kind at most, and not the whole list.</summary>
    [Fact]
    public async Task List_WhenAConditionIsNestedDeeply_ShouldOfferTheOthers()
    {
        // Arrange
        string condition = $"{new string('(', 50_000)}Warm{new string(')', 50_000)}";
        string settings = await InstallAsync($$"""
            { "Warm": { "type": "parameter", "datatype": "bool" }, "Deep": { "type": "parameter", "datatype": "bool", "isEnabled": "{{condition}}" } }
            """);

        // Act
        ListProjectKindsOutcome.Listed listed = await ListAsync(settings);

        // Assert
        Assert.Contains(listed.Kinds, kind => kind.ShortNames.Contains("console"));
    }

    /// <summary>Covers NEWPROJ-097: agents and people share the cache, and what it knows of the user's kinds is not told to an agent.</summary>
    [Fact]
    public async Task List_WhenTheCacheKnowsKindsOfTheUser_ShouldNotOfferThemWithoutTheSettings()
    {
        // Arrange
        ListProjectKindsRequest persons = kinds.ListRequest(kinds.NewFolder()) with { CacheFolder = Path.Combine(kinds.NewFolder(), "cache") };
        ListProjectKindsOutcome before = await ProjectsProgram.ListAsync(kinds, persons);

        // Act
        ListProjectKindsOutcome outcome = await ProjectsProgram.ListAsync(kinds, persons with { UserSettingsFolder = null });

        // Assert
        Assert.Contains(Assert.IsType<ListProjectKindsOutcome.Listed>(before).Kinds, IsTheUsers);
        ListProjectKindsOutcome.Listed listed = Assert.IsType<ListProjectKindsOutcome.Listed>(outcome);
        Assert.NotEmpty(listed.Kinds);
        Assert.DoesNotContain(listed.Kinds, IsTheUsers);

        static bool IsTheUsers(OfferedProjectKind kind) => kind.Group.StartsWith("River.", StringComparison.Ordinal);
    }

    /// <summary>Covers NEWPROJ-061 and NEWPROJ-085: a kind has a folder where the solution file goes, so the plan could not be carried out.</summary>
    /// <param name="file">A file of the kind in that folder, or <see langword="null"/> when the folder is empty.</param>
    [Theory]
    [InlineData(null)]
    [InlineData("a.txt")]
    public void Make_WhenTheKindMakesAFolderWhereTheSolutionFileGoes_ShouldRefuse(string? file)
    {
        // Arrange
        string projectFolder = Path.Combine(kinds.NewFolder(), "Gate");
        string solution = Path.Combine(projectFolder, "Gate.slnx");
        ProducedFiles produced = new();
        produced.AddFile(Path.Combine(projectFolder, "Gate.csproj")).Dispose();
        produced.AddFolder(solution);
        if (file is not null)
        {
            produced.AddFile(Path.Combine(solution, file)).Dispose();
        }

        // Act
        CreationPlan? plan = CreationPlan.Make(projectFolder, produced, (solution, []), out CreationRefusal? refusal);

        // Assert
        Assert.Null(plan);
        Assert.IsType<CreationRefusal.AlreadyExists>(refusal);
    }

    private async Task<ListProjectKindsOutcome.Listed> ListAsync(string settings)
    {
        ListProjectKindsRequest request = kinds.ListRequest(kinds.NewFolder()) with { CacheFolder = Path.Combine(kinds.NewFolder(), "cache"), UserSettingsFolder = settings };
        return Assert.IsType<ListProjectKindsOutcome.Listed>(await ProjectsProgram.ListAsync(kinds, request));
    }

    // Lists as for an agent, with a host whose current folder is the one that is asked about.
    private async Task<ListProjectKindsOutcome> ListFromAsync(string folder)
    {
        ProcessStartInfo start = new(HostProgram.DotnetPath, [Path.Combine(AppContext.BaseDirectory, "Rustide.Host.dll"), "projects"])
        {
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            CreateNoWindow = true,
            WorkingDirectory = folder,
        };
        // The first are those that the frontend does not pass on, and `dotnet test` sets the last, which a person does not have.
        foreach (string variable in new[] { "DOTNET_ROOT", "DOTNET_MULTILEVEL_LOOKUP", "MSBUILD_EXE_PATH", "MSBuildExtensionsPath", "MSBuildSDKsPath", "DOTNET_HOST_PATH" })
        {
            start.Environment.Remove(variable);
        }
        using Process process = Process.Start(start)!;
        await process.StandardOutput.ReadLineAsync(TestContext.Current.CancellationToken);
        await process.StandardInput.WriteLineAsync(ProjectsProgram.LineOf(kinds.ListRequest(folder) with { UserSettingsFolder = null }));
        await process.StandardInput.FlushAsync(TestContext.Current.CancellationToken);
        string line = await process.StandardOutput.ReadLineAsync(TestContext.Current.CancellationToken) ?? "";
        process.StandardInput.Close();
        await process.WaitForExitAsync(TestContext.Current.CancellationToken);
        return HostOutput.ParseEnvelope(line).Body.Deserialize(HostOutput.TypeInfoOf<ListProjectKindsResponse>())!.Outcome;
    }

    // Makes the kind `River.Odd` with these options, and returns a folder of settings that names it as `dotnet new install` does.
    private async Task<string> InstallAsync(string symbols)
    {
        string folder = kinds.NewFolder();
        string kind = Path.Combine(folder, "kind");
        string configuration = Directory.CreateDirectory(Path.Combine(kind, ".template.config")).FullName;
        await File.WriteAllTextAsync(Path.Combine(kind, "Water1.csproj"), "<Project />", TestContext.Current.CancellationToken);
        await File.WriteAllTextAsync(Path.Combine(configuration, "template.json"), $$"""
            { "author": "Rustide", "classifications": [ "Water" ], "identity": "River.Odd", "name": "Odd", "shortName": "river-odd",
              "tags": { "language": "C#", "type": "project" }, "sourceName": "Water1", "symbols": {{symbols}} }
            """, TestContext.Current.CancellationToken);
        string settings = Directory.CreateDirectory(Path.Combine(folder, "settings")).FullName;
        string packages = JsonSerializer.Serialize(new { Packages = new[] { new { Details = new { }, InstallerId = Guid.NewGuid(), LastChangeTime = DateTime.UtcNow, MountPointUri = kind } } });
        await File.WriteAllTextAsync(Path.Combine(settings, "packages.json"), packages, TestContext.Current.CancellationToken);
        return settings;
    }
}
