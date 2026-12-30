using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for trying out changes to projects whose versions are in one file for several of them (NUGET-057, NUGET-069).</summary>
public sealed class CentralPackageChangesTests(CentralPackageChangesTests.CentralProjects projects) : IClassFixture<CentralPackageChangesTests.CentralProjects>
{
    /// <summary>
    /// Covers NUGET-057: an update, an installation with a new central version, one of a package that the central file names already, which stays in
    /// the version there, an uninstallation, and a project with a version of its own.
    /// </summary>
    [Theory]
    [InlineData("Lower", "update River/2.0.0", "River 1.2.0>2.0.0 net11.0;Water 1.0.0>2.0.0 net11.0")]
    [InlineData("Bare", "install Brook/1.4.0", "Brook >1.4.0 net11.0")]
    [InlineData("Bare", "install Pond/1.4.0", "Pond >1.0.0 net11.0")]
    [InlineData("Lower", "uninstall River", "River 1.2.0> net11.0;Water 1.0.0> net11.0")]
    [InlineData("Own", "update River/2.0.0", "River 1.1.0>2.0.0 net11.0;Water 1.0.0>2.0.0 net11.0")]
    public async Task Change_WhenTheVersionsAreCentral_ShouldTellWhatARestoreWouldBring(string project, string change, string effects)
    {
        // Act
        PackageChangeReport report = await projects.ChangeAsync(project, change);

        // Assert
        Assert.Equal(effects.Split(';'), report.Effects);
    }

    /// <summary>Covers NUGET-069: the version of a project below changes with the central file, so it does not stand against the new one.</summary>
    [Fact]
    public async Task Update_WhenAProjectBelowFollowsTheCentralFileToo_ShouldReachItOnlyWhenTheRequestNamesIt()
    {
        // Act
        PackageChangeReport alone = await projects.ChangeAsync("Above", "update River/1.0.0");
        PackageChangeReport together = await projects.ChangeAsync("Above", "update River/1.0.0", "Lower");

        // Assert
        Assert.Equal("failed", alone.Answer.Failure);
        Assert.Contains(alone.Errors, error => error.Text.Contains("River", StringComparison.Ordinal));
        Assert.Equal(["River 1.2.0>1.0.0 net11.0"], together.Effects);
    }

    /// <summary>Covers NUGET-069: a project with a version of its own keeps it, also when the request names it.</summary>
    [Fact]
    public async Task Update_WhenAProjectBelowHasAVersionOfItsOwn_ShouldLeaveThatOne()
    {
        // Act
        PackageChangeReport report = await projects.ChangeAsync("AboveOwn", "update River/1.0.0", "Own");

        // Assert
        Assert.Equal("failed", report.Answer.Failure);
    }

    /// <summary>Covers NUGET-069 and NUGET-098: what the same change does to a project below counts as made, and a project that is not below changes nothing.</summary>
    [Fact]
    public async Task Update_WhenAProjectBelowChangesToo_ShouldBeTriedOutWithBothChanges()
    {
        // Act
        PackageChangeReport together = await projects.ChangeWithAsync("AboveOwn", "Own", "River", "1.0.0");
        PackageChangeReport unrelated = await projects.ChangeWithAsync("AboveOwn", "Bare", "River", "1.0.0");

        // Assert
        Assert.Equal(["River 1.2.0>1.0.0 net11.0"], together.Effects);
        Assert.Equal("failed", unrelated.Answer.Failure);
    }

    /// <summary>
    /// Covers NUGET-069 and NUGET-098: when another project gives the package a new central version in the same change, that one counts for an installation.
    /// </summary>
    [Fact]
    public async Task Install_WhenAnotherProjectUpdatesTheCentralVersion_ShouldBeTriedOutWithTheNewOne()
    {
        // Act
        PackageChangeReport report = await projects.InstallWithUpdateAsync("Bare", "Lower", "River", "2.0.0");

        // Assert
        Assert.Equal(["River >2.0.0 net11.0", "Water >2.0.0 net11.0"], report.Effects);
    }

    /// <summary>
    /// Covers NUGET-069 and NUGET-098: other projects that the notes do not know change nothing, wherever their paths lead and however many there are. Nothing is
    /// written there either.
    /// </summary>
    [Fact]
    public async Task Update_WhenTheOtherProjectsAreUnknown_ShouldBeTriedOutAsWithoutThem()
    {
        // Arrange
        string[] hostile = ["nowhere/Own.csproj", "Own/../../Own.csproj", "Own/Own.csproj/Own.csproj", "Own\u202E/Own.csproj", "Own\"\n/Own.csproj", "Own\0/Own.csproj"];
        string[] many = [.. Enumerable.Range(0, 10_000).Select(number => $"many/{number}.csproj")];

        foreach (string[] others in new[] { hostile, many })
        {
            // Act
            PackageChangeReport report = await projects.UpdateWithUnknownAsync("Lower", others, "River", "2.0.0");

            // Assert
            Assert.Equal(["River 1.2.0>2.0.0 net11.0", "Water 1.0.0>2.0.0 net11.0"], report.Effects);
        }
    }

    /// <summary>Projects under one central file, which has River 1.2.0 and Pond 1.0.0, restored once for all tests.</summary>
    public sealed class CentralProjects : IAsyncLifetime
    {
        private const string River = """<PackageReference Include="River" />""";

        // The references of each project.
        private static readonly Dictionary<string, string> Items = new()
        {
            ["Bare"] = "",
            ["Lower"] = River,
            ["Above"] = """<ProjectReference Include="../Lower/Lower.csproj" />""" + River,
            ["Own"] = """<PackageReference Include="River" VersionOverride="1.1.0" />""",
            ["AboveOwn"] = """<ProjectReference Include="../Own/Own.csproj" />""" + River,
        };

        private readonly PackagePlaces _places = new([.. Items.Keys]);
        private readonly PackageServer _server = new(Packages());

        public async ValueTask InitializeAsync()
        {
            _places.Configure([(PackagePlaces.SourceName, _server.Address)]);
            _places.Secrets.Add(_server.Key);
            _places.Solution.WriteFile("Directory.Packages.props", """
                <Project>
                  <PropertyGroup><ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally></PropertyGroup>
                  <ItemGroup><PackageVersion Include="River" Version="1.2.0" /><PackageVersion Include="Pond" Version="1.0.0" /></ItemGroup>
                </Project>
                """);
            foreach ((string name, string items) in Items)
            {
                _places.WriteProject(name, items);
            }
            BuildReport report = await _places.RestoreAsync();
            Assert.True(report.Response.Outcome == "succeeded", string.Join('\n', report.Outputs.Select(output => output.Text)));
        }

        public ValueTask DisposeAsync()
        {
            _server.Dispose();
            _places.Dispose();
            return ValueTask.CompletedTask;
        }

        /// <summary>Tries <paramref name="change"/> out on a project, and checks that nothing in the solution has changed.</summary>
        /// <param name="others">The other projects that the request names as reached by the central file.</param>
        internal async Task<PackageChangeReport> ChangeAsync(string project, string change, params string[] others)
        {
            PackageRequest request = PackageRequest.Change(PathOf(project), _places.Solution.PathOf($"{project}/obj"), [change]);
            if (others.Length > 0)
            {
                request.Fields["centralProjectPaths"] = JsonSerializer.SerializeToNode(others.Select(PathOf)) as JsonArray;
            }
            return await AskAsync(request);
        }

        /// <summary>Tries an update of a package out on a project, which another project gets in the same change.</summary>
        internal async Task<PackageChangeReport> ChangeWithAsync(string project, string other, string package, string version)
        {
            PackageRequest request = PackageRequest.Change(PathOf(project), _places.Solution.PathOf($"{project}/obj"), [$"update {package}/{version}"]);
            JsonObject change = new() { ["kind"] = "update", ["package"] = new JsonObject { ["name"] = package, ["version"] = version } };
            request.Fields["otherProjects"] = new JsonArray(new JsonObject { ["projectPath"] = PathOf(other), ["changes"] = new JsonArray(change) });
            return await AskAsync(request);
        }

        /// <summary>Tries an update out on a project, while the same change uninstalls the package from projects that do not exist.</summary>
        /// <param name="others">The paths of these projects, below the folder of the solution.</param>
        internal async Task<PackageChangeReport> UpdateWithUnknownAsync(string project, string[] others, string package, string version)
        {
            PackageRequest request = PackageRequest.Change(PathOf(project), _places.Solution.PathOf($"{project}/obj"), [$"update {package}/{version}"]);
            string folder = _places.Solution.PathOf("");
            JsonNode[] unknown =
            [
                .. others.Select(other => new JsonObject
                {
                    ["projectPath"] = $"{folder}/{other}",
                    ["changes"] = new JsonArray(new JsonObject { ["kind"] = "uninstall", ["packageName"] = package }),
                }),
            ];
            request.Fields["otherProjects"] = new JsonArray(unknown);
            return await AskAsync(request);
        }

        /// <summary>Tries an installation out on a project, while another one updates the same package in the central file that both follow.</summary>
        internal async Task<PackageChangeReport> InstallWithUpdateAsync(string project, string other, string package, string version)
        {
            PackageRequest request = PackageRequest.Change(PathOf(project), _places.Solution.PathOf($"{project}/obj"), [$"install {package}/{version}"]);
            JsonObject change = new() { ["kind"] = "update", ["package"] = new JsonObject { ["name"] = package, ["version"] = version } };
            request.Fields["centralProjectPaths"] = new JsonArray(PathOf(other));
            request.Fields["otherProjects"] = new JsonArray(new JsonObject { ["projectPath"] = PathOf(other), ["changes"] = new JsonArray(change) });
            return await AskAsync(request);
        }

        private async Task<PackageChangeReport> AskAsync(PackageRequest request)
        {
            IReadOnlyList<string> before = FolderContents.Describe(_places.Folder);
            using PackagesProgram program = await PackagesProgram.StartAsync(_places);
            PackageChangeReport report = await program.ChangeAsync(request);
            await program.EndAsync();
            Assert.Equal(before, FolderContents.Describe(_places.Folder));
            return report;
        }

        private static MadePackage[] Packages()
        {
            MadePackage river = new MadePackage("River").Needing("Water/1.0.0");
            return
            [
                river, river with { Version = "1.2.0" }, river with { Version = "1.1.0" }, new MadePackage("River", "2.0.0").Needing("Water/2.0.0"),
                new("Water"), new("Water", "2.0.0"), new("Pond"), new("Pond", "1.4.0"), new("Brook"), new("Brook", "1.4.0"),
            ];
        }

        private string PathOf(string project) => _places.Solution.PathOf($"{project}/{project}.csproj");
    }
}
