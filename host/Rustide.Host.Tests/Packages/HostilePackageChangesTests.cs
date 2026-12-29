using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for changes with packages, names and versions that try to do harm (NUGET-045, NUGET-053 and NUGET-061).</summary>
public sealed class HostilePackageChangesTests : IClassFixture<HostileProjects>
{
    private readonly HostileProjects _projects;

    public HostilePackageChangesTests(HostileProjects projects)
    {
        _projects = projects;
        projects.Renew();
    }

    public static TheoryData<string> HostileNames() => [.. HostileProjects.Names];

    /// <summary>
    /// Covers NUGET-045 and NUGET-053: a package puts files beside its folder, is another one than its name says, is no archive or unpacks to much. It ends as in
    /// a restore, nothing lies outside the package folder, and the next change works.
    /// </summary>
    [Theory]
    [MemberData(nameof(HostileNames))]
    public async Task Install_WhenThePackageIsHostile_ShouldKeepItInItsFolderAndGoOn(string name)
    {
        // Arrange
        IReadOnlyList<string> before = FolderContents.Describe(_projects.Places.Folder);
        using PackagesProgram program = await PackagesProgram.StartAsync(_projects.Places);

        // Act
        PackageChangeReport report = await program.ChangeAsync(_projects.RequestFor("Bare", $"install {name}/1.0.0"));
        PackageChangeReport next = await program.ChangeAsync(_projects.RequestFor("Bare", "install Pond/1.4.0"));

        // Assert
        report.Answer.AssertKind(HostileProjects.FailingNames.Contains(name) ? "failed" : "prepared");
        Assert.Equal(["Pond >1.4.0 net11.0"], next.Effects);
        _projects.AssertNothingOutside();
        Assert.Equal(before, FolderContents.Describe(_projects.Places.Folder));
        await program.EndAsync();
    }

    /// <summary>Covers NUGET-053: no target and no script of a package runs, neither when it comes nor when it is there and another change is tried out.</summary>
    [Fact]
    public async Task Install_WhenThePackageBringsBuildFilesAndScripts_ShouldRunNoneOfThem()
    {
        // Act
        PackageChangeReport first = await _projects.ChangeAsync("Simple", "install Acting/1.0.0");
        PackageChangeReport second = await _projects.ChangeAsync("Frameworks", "install Acting/1.0.0", "update River/1.3.0");

        // Assert
        Assert.Equal(["Acting >1.0.0 net11.0"], first.Effects);
        Assert.Equal(["Acting >1.0.0 net10.0 net11.0", "River 1.2.0>1.3.0 net10.0 net11.0"], second.Effects);
        string[] files = [.. FolderContents.Files(_projects.UsedFolder), .. FolderContents.Files(_projects.Places.Folder)];
        Assert.Contains(files, file => Path.GetFileName(file) == "install.ps1");
        Assert.DoesNotContain(files, file => Path.GetFileName(file) == HostileProjects.TraceName);
    }

    /// <summary>Covers NUGET-053: a name or a version is no path, neither on this computer, where such a path would reach a package, nor at the source.</summary>
    [Theory]
    [InlineData("../outside/river", "1.0.0")]
    [InlineData("..\\outside\\river", "1.0.0")]
    [InlineData("..%2Foutside%2Friver", "1.0.0")]
    [InlineData("river", "../../../outside/river/1.0.0")]
    [InlineData("river", "1.0.0/../../../outside/river/1.0.0")]
    [InlineData("..", "..")]
    public async Task Install_WhenANameHoldsAPath_ShouldFailAndStayWithinThePackages(string name, string version)
    {
        // Arrange
        string outside = Path.Combine(_projects.UsedFolder, "outside");
        new MadePackage("River").UnpackTo(outside);
        try
        {
            IReadOnlyList<string> before = FolderContents.Describe(outside);
            int requestCount = _projects.Server.Requests.Count;
            PackageRequest request = _projects.RequestFor("Bare", "install Pond/1.4.0");
            request.Fields["changes"]![0]!["package"] = new JsonObject { ["name"] = name, ["version"] = version };

            // Act
            PackageChangeReport report = await _projects.ChangeAsync(request);
            PackageChangeReport next = await _projects.ChangeAsync("Bare", "install Pond/1.4.0");

            // Assert
            report.Answer.AssertKind("failed");
            Assert.Equal(["Pond >1.4.0 net11.0"], next.Effects);
            Assert.Equal(before, FolderContents.Describe(outside));
            Assert.All(_projects.Server.Requests.Skip(requestCount), sent => Assert.StartsWith($"/{_projects.Server.Key}/", sent.Target, StringComparison.Ordinal));
            Assert.DoesNotContain(_projects.Server.Requests.Skip(requestCount), sent => sent.Path.Contains("..", StringComparison.Ordinal));
        }
        finally
        {
            Directory.Delete(outside, recursive: true);
        }
        _projects.AssertNothingOutside();
    }
}
