using System.Text.Json;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests for the changes to packages that the host refuses before it asks or downloads anything (NUGET-049, NUGET-057 and NUGET-064).
/// </summary>
public sealed class RefusedPackageChangesTests(RestoredProjects projects) : IClassFixture<RestoredProjects>
{
    /// <summary>Covers NUGET-057: every obstacle that the notes of the last restore show, with each change that it stands against.</summary>
    [Theory]
    [InlineData("Several", "update Pond/1.4.0", "Pond", "someFrameworks")]
    [InlineData("Several", "uninstall Pond", "Pond", "someFrameworks")]
    [InlineData("FromSdk", "update River/2.0.0", "River", "fromSdk")]
    [InlineData("FromSdk", "uninstall River", "River", "fromSdk")]
    public async Task Change_WhenThePackageIsNoSimpleCase_ShouldRefuseAndNameTheObstacle(string project, string change, string package, string obstacle)
    {
        // Act and assert
        await AssertRefusedAsync(project, [change], $$"""{ "kind": "obstacle", "packageName": "{{package}}", "obstacle": "{{obstacle}}" }""");
    }

    /// <summary>Covers NUGET-064: only a top-level package can be updated or uninstalled, and only another one installed.</summary>
    [Theory]
    [InlineData("update Water/1.0.0", "Water", "notInstalled")]
    [InlineData("uninstall Water", "Water", "notInstalled")]
    [InlineData("update Nowhere/1.0.0", "Nowhere", "notInstalled")]
    [InlineData("uninstall Nowhere", "Nowhere", "notInstalled")]
    [InlineData("install River/2.0.0", "River", "alreadyInstalled")]
    [InlineData("install River/1.2.0", "River", "alreadyInstalled")]
    public async Task Change_WhenThePackageIsNotAsTheChangeNeedsIt_ShouldRefuse(string change, string package, string reason)
    {
        // Act and assert
        await AssertRefusedAsync("Simple", [change], $$"""{ "kind": "{{reason}}", "packageName": "{{package}}" }""");
    }

    /// <summary>Covers NUGET-057 and NUGET-064: a central version or a range changes nothing about that.</summary>
    [Theory]
    [InlineData("Central")]
    [InlineData("Ranges")]
    public async Task Install_WhenThePackageIsReferencedWithoutAPlainVersion_ShouldRefuseAsAlreadyInstalled(string project)
    {
        // Act and assert
        await AssertRefusedAsync(project, ["install River/2.0.0"], """{ "kind": "alreadyInstalled", "packageName": "River" }""");
    }

    /// <summary>Covers NUGET-064: all changes or none, whichever of them is refused.</summary>
    [Theory]
    [InlineData("install Pond/1.0.0;uninstall Water")]
    [InlineData("uninstall Water;install Pond/1.0.0")]
    public async Task Change_WhenOneOfSeveralIsRefused_ShouldRefuseAll(string changes)
    {
        // Act and assert
        await AssertRefusedAsync("Simple", changes.Split(';'), """{ "kind": "notInstalled", "packageName": "Water" }""");
    }

    /// <summary>Covers NUGET-064: two names that differ only in the case of their letters are the same.</summary>
    [Fact]
    public async Task Install_WhenOnlyTheCaseOfTheNameDiffers_ShouldRefuse()
    {
        // Act
        PackageAnswer answer = await ChangeAsync("Simple", "install rIVER/2.0.0");

        // Assert
        answer.AssertKind("refused");
        Assert.Equal("alreadyInstalled", answer.Outcome["reason"]!["kind"]!.GetValue<string>());
        Assert.Equal("River", answer.Outcome["reason"]!["packageName"]!.GetValue<string>(), ignoreCase: true);
    }

    /// <summary>Covers NUGET-057 and NUGET-064: a project that was never restored, one that is not there, and one with a <c>packages.config</c>.</summary>
    [Theory]
    [InlineData("Never", "notRestored")]
    [InlineData("Nonexistent", "notRestored")]
    [InlineData("Old", "notSupported")]
    public async Task Change_WhenThereAreNoNotes_ShouldRefuse(string project, string reason)
    {
        // Act and assert
        await AssertRefusedAsync(project, ["install Pond/1.0.0"], $$"""{ "kind": "{{reason}}" }""");
    }

    /// <summary>Covers NUGET-053 and NUGET-064: notes that are missing, cannot be read or are about another project count as none.</summary>
    [Theory]
    [InlineData("project.assets.json", null)]
    [InlineData("project.assets.json", "")]
    [InlineData("project.assets.json", """{ "version": 3, "targets": { "net11.0": { "River/1.2.0": { """)]
    [InlineData("{0}.csproj.nuget.dgspec.json", null)]
    [InlineData("{0}.csproj.nuget.dgspec.json", "")]
    [InlineData("{0}.csproj.nuget.dgspec.json", """{ "format": 1, "restore": { """)]
    [InlineData("{0}.csproj.nuget.dgspec.json", """[ "River" ]""")]
    [InlineData("{0}.csproj.nuget.dgspec.json", """{ "format": 1, "restore": {}, "projects": {} }""")]
    public async Task Change_WhenTheNotesCannotBeUsed_ShouldRefuseAsNotRestored(string file, string? content)
    {
        // Arrange
        string project = $"Broken{Guid.NewGuid():N}";
        string path = Path.Combine(projects.Places.CopyProject("Simple", project), file.Replace("{0}", project, StringComparison.Ordinal));
        Assert.True(File.Exists(path), $"a restore does not write {path}");
        File.Delete(path);
        if (content is not null)
        {
            await File.WriteAllTextAsync(path, content, TestContext.Current.CancellationToken);
        }

        // Act and assert
        await AssertRefusedAsync(project, ["uninstall River"], """{ "kind": "notRestored" }""");
    }

    /// <summary>Covers NUGET-064: notes about another project.</summary>
    [Fact]
    public async Task Change_WhenTheNotesAreAboutAnotherProject_ShouldRefuseAsNotRestored()
    {
        // Act
        PackageAnswer answer = await ChangeAsync(PackageRequest.Change(projects.ProjectOf("Never"), projects.Places.Solution.PathOf("Simple/obj"), ["uninstall River"]));

        // Assert
        answer.AssertIs("""{ "kind": "refused", "reason": { "kind": "notRestored" } }""");
    }

    /// <summary>Covers NUGET-049: without the SDK that the solution asks for there is no NuGet, and one that the solution brings along is not run.</summary>
    [Theory]
    [InlineData("""{ "sdk": { "version": "99.0.100", "rollForward": "disable" } }""", """ "kind": "noSdk", "requestedVersion": "99.0.100" """)]
    [InlineData("""{ "sdk": { "paths": [ "own", "$host$" ] } }""", """ "kind": "sdkBroughtAlong" """)]
    public async Task Change_WhenThereIsNoSdkToUse_ShouldFailAndNameTheFile(string globalJson, string failure)
    {
        // Arrange
        string path = projects.Places.Solution.WriteFile("global.json", globalJson);
        try
        {
            // Act
            PackageAnswer answer = await ChangeAsync("Simple", "uninstall River");

            // Assert
            answer.AssertIs($$"""{ "kind": "failed", "failure": { {{failure}}, "globalJsonPath": {{JsonSerializer.Serialize(path)}} } }""");
        }
        finally
        {
            File.Delete(path);
        }
    }

    private async Task AssertRefusedAsync(string project, string[] changes, string reason) =>
        (await ChangeAsync(project, changes)).AssertIs($$"""{ "kind": "refused", "reason": {{reason}} }""");

    private Task<PackageAnswer> ChangeAsync(string project, params string[] changes) =>
        ChangeAsync(PackageRequest.Change(projects.ProjectOf(project), projects.Places.Solution.PathOf($"{project}/obj"), changes));

    // Asks for the change; no test in this class may ever make the host ask the source, download something or write into the solution.
    private async Task<PackageAnswer> ChangeAsync(PackageRequest request)
    {
        IReadOnlyList<string> solution = FolderContents.Describe(projects.Places.Folder);
        IReadOnlyList<string> packages = FolderContents.Files(projects.Places.UnpackedFolder);
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(projects.Places, request);
        Assert.Empty(projects.Server.Requests);
        Assert.Equal(solution, FolderContents.Describe(projects.Places.Folder));
        Assert.Equal(packages, FolderContents.Files(projects.Places.UnpackedFolder));
        return answer;
    }
}
