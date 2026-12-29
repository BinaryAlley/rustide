using System.Security.Cryptography;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for the details of trying out a change (NUGET-069), and for credential providers and large packages while it is tried out (NUGET-060, NUGET-068).</summary>
public sealed class PackageChangesInDetailTests(PackageChangesInDetailTests.DetailedProjects projects) : IClassFixture<PackageChangesInDetailTests.DetailedProjects>
{
    /// <summary>Covers NUGET-069: NuGet would take the next higher version and only warn.</summary>
    [Theory]
    [InlineData("Bare", "install Pond/1.2.0", "Pond")]
    [InlineData("Simple", "update River/1.1.0", "River")]
    public async Task Change_WhenTheVersionDoesNotExist_ShouldFailAndSayWhichWouldBeTaken(string project, string change, string package)
    {
        // Act
        PackageChangeReport report = await projects.ChangeAsync(project, change);

        // Assert
        Assert.Equal("failed", report.Answer.Failure);
        Assert.Contains(report.Errors, error => error.Text.Contains(package, StringComparison.Ordinal));
        Assert.Contains(report.Errors, error => error.Text == report.Answer.Outcome["failure"]!["message"]!.GetValue<string>());
    }

    /// <summary>Covers NUGET-069: an obstacle is said before the package counts as installed, and what only some frameworks have cannot be installed either.</summary>
    [Theory]
    [InlineData("Some", "install Pond/1.4.0", "Pond", "someFrameworks")]
    [InlineData("Some", "install River/1.2.0", "River", "someFrameworks")]
    [InlineData("Some", "uninstall River", "River", "someFrameworks")]
    [InlineData("Ranges", "install River/2.0.0", "River", "versionRange")]
    [InlineData("FromSdk", "install River/2.0.0", "River", "fromSdk")]
    public async Task Change_WhenAnObstacleStandsAgainstIt_ShouldNameItFirst(string project, string change, string package, string obstacle)
    {
        // Act
        PackageChangeReport report = await projects.ChangeAsync(project, change);

        // Assert
        report.Answer.AssertIs($$"""{ "kind": "refused", "reason": { "kind": "obstacle", "packageName": "{{package}}", "obstacle": "{{obstacle}}" } }""");
    }

    /// <summary>Covers NUGET-069: also with notes from before.</summary>
    [Fact]
    public async Task Change_WhenARestoredProjectHasAPackagesConfig_ShouldRefuseAsNotSupported()
    {
        // Arrange
        projects.Places.CopyProject("Simple", "Older");
        projects.Places.Solution.WriteFile("Older/packages.config", "<packages />");

        // Act
        PackageChangeReport report = await projects.ChangeAsync("Older", "install Pond/1.4.0");

        // Assert
        report.Answer.AssertIs("""{ "kind": "refused", "reason": { "kind": "notSupported" } }""");
    }

    /// <summary>Covers NUGET-069: the source that the configuration file names now is asked, and the one that it named at the last restore is not.</summary>
    [Fact]
    public async Task Change_WhenTheConfigurationHasChangedSinceTheRestore_ShouldFollowItAsItIsNow()
    {
        // Arrange
        using PackageServer former = new(new MadePackage("Pond"));
        using PackageServer present = new(new MadePackage("Pond"));
        using PackagePlaces places = await RestoredAsync(former);
        places.Secrets.Add(present.Key);
        places.Configure([(PackagePlaces.SourceName, present.Address)]);
        int requestCount = former.Requests.Count;

        // Act
        PackageChangeReport report = await ChangeBareAsync(places);

        // Assert
        Assert.Equal(["Pond >1.0.0 net11.0"], report.Effects);
        Assert.Equal(requestCount, former.Requests.Count);
        Assert.NotEmpty(present.Requests);
    }

    /// <summary>Covers NUGET-053: a configuration file beside the project counts, as for the restore afterwards.</summary>
    [Fact]
    public async Task Change_WhenTheProjectHasAConfigurationOfItsOwn_ShouldAskItsSource()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("Pond"));
        using PackageServer own = new(new MadePackage("Pond"));
        using PackagePlaces places = new(server);
        places.Secrets.Add(own.Key);
        places.WriteProject("Bare", "");
        places.Solution.WriteFile("Bare/nuget.config", $"""
            <configuration><packageSources><clear /><add key="Near" value="{own.Address}" protocolVersion="3" allowInsecureConnections="true" /></packageSources></configuration>
            """);
        await RestoreBareAsync(places);

        // Act
        PackageChangeReport report = await ChangeBareAsync(places);

        // Assert
        Assert.Equal(["Pond >1.0.0 net11.0"], report.Effects);
        Assert.Empty(server.Requests);
    }

    /// <summary>Covers NUGET-053: a source that the project names, not a configuration file, is asked as by a restore.</summary>
    [Fact]
    public async Task Change_WhenTheProjectNamesASourceOfItsOwn_ShouldAskIt()
    {
        // Arrange
        using PackageServer server = new();
        using PackagePlaces places = new(server);
        string folder = places.Solution.PathOf("feed");
        new MadePackage("Pond").WriteTo(folder);
        places.WriteProject("Bare", "", $"<TargetFramework>{BuildSolution.TargetFramework}</TargetFramework><RestoreAdditionalProjectSources>{folder}</RestoreAdditionalProjectSources>");
        await RestoreBareAsync(places);

        // Act
        PackageChangeReport report = await ChangeBareAsync(places);

        // Assert
        Assert.Equal(["Pond >1.0.0 net11.0"], report.Effects);
    }

    /// <summary>Covers NUGET-069: trouble with a source that is a folder.</summary>
    [Fact]
    public async Task Change_WhenTheFolderOfASourceIsGone_ShouldSayThatItCannotBeReached()
    {
        // Arrange
        using PackageServer server = new();
        using PackagePlaces places = await RestoredAsync(server);
        places.Configure([("Folder", places.Solution.PathOf("nowhere"))]);

        // Act
        PackageChangeReport report = await ChangeBareAsync(places);

        // Assert
        Assert.Equal("source: unreachable", report.Answer.Failure);
        Assert.NotEmpty(report.Errors);
    }

    /// <summary>Covers NUGET-069: trouble that begins only when the package itself is downloaded.</summary>
    [Fact]
    public async Task Change_WhenTheServerFailsDuringTheDownload_ShouldNameTheSourceAsTheReason()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("Pond"));
        using PackagePlaces places = await RestoredAsync(server);
        server.Instead = request => request.Path.EndsWith(".nupkg", StringComparison.Ordinal) ? ServerAnswer.Status(500) : null;

        // Act
        PackageChangeReport report = await ChangeBareAsync(places);

        // Assert
        Assert.Equal("source: invalidAnswer", report.Answer.Failure);
        Assert.NotEmpty(report.Errors);
    }

    /// <summary>Covers NUGET-060: a credential provider is started for a source that wants an account which the configuration files do not hold.</summary>
    [Fact]
    public async Task Change_WhenASourceWantsAnAccountThatNobodyGave_ShouldAskTheCredentialProviders()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("Pond")) { Account = ("user-secret", "pass-secret") };
        using PackagePlaces places = await RestoredAsync(server);
        CredentialTrap trap = new(places);

        // Act
        PackageChangeReport report = await ChangeBareAsync(places);

        // Assert
        Assert.Equal("source: needsSigningIn", report.Answer.Failure);
        Assert.True(trap.WasStarted, "no credential provider was asked");
    }

    /// <summary>Covers NUGET-060: no credential provider is started without need.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task Change_WhenTheAccountIsKnownOrNoneIsWanted_ShouldStartNoCredentialProvider(bool isWanted)
    {
        // Arrange
        using PackageServer server = new(new MadePackage("Pond")) { Account = isWanted ? ("user-secret", "pass-secret") : null };
        using PackagePlaces places = await RestoredAsync(server);
        CredentialTrap trap = new(places);
        if (isWanted)
        {
            places.Configure([(PackagePlaces.SourceName, server.Address)], ChangeableProjects.Credentials);
        }

        // Act
        PackageChangeReport report = await ChangeBareAsync(places);

        // Assert
        Assert.Equal(["Pond >1.0.0 net11.0"], report.Effects);
        Assert.False(trap.WasStarted, "a credential provider was started");
    }

    /// <summary>Covers NUGET-069: a package may be larger than any other answer of a source, is asked for once, and nothing of it stays in the folder for scratch files.</summary>
    [Fact]
    public async Task Change_WhenThePackageIsVeryLarge_ShouldDownloadItOnceAndClearUp()
    {
        // Arrange
        using PackageServer server = new(new MadePackage("Pond") { Files = [("content/noise.bin", RandomNumberGenerator.GetBytes(40 << 20))] });
        using PackagePlaces places = await RestoredAsync(server);

        // Act
        PackageChangeReport report = await ChangeBareAsync(places);

        // Assert
        Assert.Equal(["Pond >1.0.0 net11.0"], report.Effects);
        Assert.Single(server.Requests, request => request.Path.EndsWith(".nupkg", StringComparison.Ordinal));
        string scratch = places.Variables["NUGET_SCRATCH"];
        Assert.All(Directory.Exists(scratch) ? FolderContents.Files(scratch) : [], file => Assert.InRange(new FileInfo(file).Length, 0, 1 << 20));
    }

    /// <summary>Covers NUGET-046 and NUGET-056: a change that is cancelled during the download answers, leaves no half of a package, and works afterwards.</summary>
    [Fact]
    public async Task Cancel_WhenThePackageIsHalfDownloaded_ShouldAnswerAndLeaveNothing()
    {
        // Arrange
        MadePackage pond = new("Pond");
        using PackageServer server = new(pond);
        using PackagePlaces places = await RestoredAsync(server);
        server.Instead = request => IsArchive(request.Path) ? new ServerAnswer.Half(pond.ToArchive()) : null;
        PackageRequest request = PackageRequest.Change(places.Solution.PathOf("Bare/Bare.csproj"), places.Solution.PathOf("Bare/obj"), ["install Pond/1.0.0"]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        ulong change = program.Send(request);
        using CancellationTokenSource limit = CancellationTokenSource.CreateLinkedTokenSource(TestContext.Current.CancellationToken);
        limit.CancelAfter(TimeSpan.FromMinutes(1));
        while (!server.Requests.Any(asked => IsArchive(asked.Path)))
        {
            await Task.Delay(10, limit.Token);
        }

        // Act
        program.SendCancellation(change);
        PackageChangeReport cancelled = await program.FollowAsync(change);
        bool isUnpacked = File.Exists(Path.Combine(places.UnpackedFolder, "pond", "1.0.0", ".nupkg.metadata"));
        server.Instead = null;
        PackageChangeReport again = await program.ChangeAsync(request);

        // Assert
        cancelled.Answer.AssertIs("""{ "kind": "cancelled" }""");
        Assert.False(isUnpacked, "a package that was not downloaded counts as one that is there");
        Assert.Equal(["Pond >1.0.0 net11.0"], again.Effects);
        await program.EndAsync();

        static bool IsArchive(string path) => path.EndsWith(".nupkg", StringComparison.Ordinal);
    }

    private static async Task<PackagePlaces> RestoredAsync(PackageServer server)
    {
        PackagePlaces places = new(server);
        places.WriteProject("Bare", "");
        await RestoreBareAsync(places);
        return places;
    }

    private static async Task RestoreBareAsync(PackagePlaces places)
    {
        places.Solution.WriteFile("Shop.slnx", """<Solution><Project Path="Bare/Bare.csproj" /></Solution>""");
        BuildReport report = await places.RestoreAsync();
        Assert.True(report.Response.Outcome == "succeeded", string.Join('\n', report.Outputs.Select(output => output.Text)));
    }

    private static async Task<PackageChangeReport> ChangeBareAsync(PackagePlaces places)
    {
        IReadOnlyList<string> before = FolderContents.Describe(places.Folder);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);
        PackageChangeReport report = await program.ChangeAsync(
            PackageRequest.Change(places.Solution.PathOf("Bare/Bare.csproj"), places.Solution.PathOf("Bare/obj"), ["install Pond/1.0.0"]));
        await program.EndAsync();
        Assert.Equal(before, FolderContents.Describe(places.Folder));
        return report;
    }

    /// <summary>The <see cref="ChangeableProjects"/> with one more, <c>Some</c>: only one of its two frameworks references Pond, and each has a River in a version of its own.</summary>
    public sealed class DetailedProjects : ChangeableProjects, IAsyncLifetime
    {
        async ValueTask IAsyncLifetime.InitializeAsync()
        {
            await InitializeAsync();
            Places.WriteProject("Some", """
                <PackageReference Include="Pond" Version="1.0.0" Condition="'$(TargetFramework)' == 'net10.0'" />
                <PackageReference Include="River" Version="1.0.0" Condition="'$(TargetFramework)' == 'net10.0'" />
                <PackageReference Include="River" Version="1.2.0" Condition="'$(TargetFramework)' == 'net11.0'" />
                """, TwoFrameworks);
            Places.Solution.WriteFile("Shop.slnx", """<Solution><Project Path="Some/Some.csproj" /></Solution>""");
            BuildReport report = await Places.RestoreAsync();
            Assert.True(report.Response.Outcome == "succeeded", string.Join('\n', report.Outputs.Select(output => output.Text)));
        }
    }
}
