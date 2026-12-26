using System.Diagnostics;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>
/// Tests for a <c>global.json</c> that brings an SDK along, and for the folder in which the host is started, with the real
/// program (NEWPROJ-114 and NEWPROJ-115 in specs/shell/new-project.md).
/// </summary>
public sealed class BroughtAlongSdkTests(MadeProjectKinds kinds) : IClassFixture<MadeProjectKinds>
{
    private const string NamesPlaces = """{ "sdk": { "paths": [ "own", "$host$" ] } }""";

    /// <summary>Covers NEWPROJ-114: people get no more than agents, and the file is named.</summary>
    [Fact]
    public async Task List_WhenAGlobalJsonAboveNamesPlaces_ShouldRefuseAndNameIt()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string globalJson = Path.Combine(folder, "global.json");
        await File.WriteAllTextAsync(globalJson, NamesPlaces, TestContext.Current.CancellationToken);

        // Act
        ListProjectKindsOutcome outcome = await ProjectsProgram.ListAsync(kinds, kinds.ListRequest(Path.Combine(folder, "inner")));

        // Assert
        Assert.Equal(new ListProjectKindsOutcome.SdkBroughtAlong(globalJson), outcome);
    }

    /// <summary>Covers NEWPROJ-114.</summary>
    [Fact]
    public async Task Create_WhenAGlobalJsonNamesPlaces_ShouldRefuseAndNameIt()
    {
        // Arrange
        string folder = kinds.NewFolder();
        string globalJson = Path.Combine(folder, "global.json");
        await File.WriteAllTextAsync(globalJson, NamesPlaces, TestContext.Current.CancellationToken);

        // Act
        ProjectCreationReport report = await ProjectsProgram.CreateAsync(kinds, kinds.CreateRequest("Options", folder));

        // Assert
        Assert.Equal(new CreateProjectOutcome.Refused(new CreationRefusal.SdkBroughtAlong(globalJson)), report.Outcome);
        Assert.Equal([globalJson], FolderContents.Files(folder));
    }

    /// <summary>
    /// Covers NEWPROJ-115, for the way in which every mode of the host finds its SDK: the folder in which the host is started has an SDK of its own, and counts for nothing.
    /// What the folder says that is asked about counts as before.
    /// </summary>
    /// <param name="asked">The <c>global.json</c> of the folder that is asked about, or <see langword="null"/> when it has none.</param>
    /// <param name="isFound">Whether an installed SDK is what it asks for.</param>
    [Theory]
    [InlineData(null, true)]
    [InlineData("""{ "sdk": { "version": "1.0.0", "rollForward": "latestMajor" } }""", true)]
    [InlineData("""{ "sdk": { "version": "99.0.100", "rollForward": "disable" } }""", false)]
    public async Task LocateSdk_WhenTheHostIsStartedWhereAnSdkIsBroughtAlong_ShouldNotFindThatOne(string? asked, bool isFound)
    {
        // Arrange
        Assert.True(MSBuildRegistration.TryRegister(AppContext.BaseDirectory, out string? failure), failure);
        string installed = MSBuildRegistration.SdkFolder!;
        string started = kinds.NewFolder();
        string version = $"{Environment.Version.Major}.{Environment.Version.Minor}.999";
        string own = Directory.CreateDirectory(Path.Combine(started, "own", "sdk", version)).FullName;
        foreach (string file in new[] { ".version", "dotnet.dll", "MSBuild.dll", "Microsoft.Build.dll" })
        {
            File.Copy(Path.Combine(installed, file), Path.Combine(own, file));
        }
        await File.WriteAllTextAsync(
            Path.Combine(started, "global.json"), $$"""{ "sdk": { "version": "{{version}}", "paths": [ "own" ] } }""", TestContext.Current.CancellationToken);
        string folder = kinds.NewFolder();
        if (asked is not null)
        {
            await File.WriteAllTextAsync(Path.Combine(folder, "global.json"), asked, TestContext.Current.CancellationToken);
        }

        // Act
        string answer = await LocateAsync(started, folder);

        // Assert
        string expected = isFound ? $"rustide-sdk:{Path.TrimEndingDirectorySeparator(installed)}" : "";
        Assert.Equal(expected, answer);
    }

    private static async Task<string> LocateAsync(string started, string folder)
    {
        ProcessStartInfo start = new(HostProgram.DotnetPath, [Path.Combine(AppContext.BaseDirectory, "Rustide.Host.dll"), SdkLocator.Argument, folder])
        {
            RedirectStandardOutput = true,
            CreateNoWindow = true,
            WorkingDirectory = started,
        };
        // The first are those that the frontend does not pass on, and `dotnet test` sets the last, which a person does not have.
        foreach (string variable in new[] { "DOTNET_ROOT", "DOTNET_MULTILEVEL_LOOKUP", "MSBUILD_EXE_PATH", "MSBuildExtensionsPath", "MSBuildSDKsPath", "DOTNET_HOST_PATH" })
        {
            start.Environment.Remove(variable);
        }
        using Process process = Process.Start(start)!;
        string written = await process.StandardOutput.ReadToEndAsync(TestContext.Current.CancellationToken);
        await process.WaitForExitAsync(TestContext.Current.CancellationToken);
        string answer = written.Split('\n').FirstOrDefault(line => line.StartsWith("rustide-sdk:", StringComparison.Ordinal)) ?? "";
        return Path.TrimEndingDirectorySeparator(answer.TrimEnd('\r'));
    }
}
