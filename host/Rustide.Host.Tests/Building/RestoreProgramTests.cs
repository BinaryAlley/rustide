using System.Diagnostics;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Building;

/// <summary>
/// Tests for what the host program does about packages (specs/packages/restore-on-open.md), with the NuGet of the .NET SDK
/// and a package of our own. Nothing here needs a network.
/// </summary>
public sealed class RestoreProgramTests
{
    private static readonly DateTime LongAgo = new(2020, 1, 1, 0, 0, 0, DateTimeKind.Utc);

    /// <summary>Covers RESTORE-001: the packages are there afterwards, and no project was touched.</summary>
    [Fact]
    public async Task Restore_WhenAskedForOnly_ShouldBringThePackagesAndBuildNothing()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core", "Shop.Web");
        packages.WriteLibrary("Shop.Core");
        packages.WriteLibrary("Shop.Web");

        // Act
        BuildReport report = await packages.RunAsync(RestoreChoice.Only);

        // Assert
        Assert.Equal(("succeeded", 0U, 0U, 0U), CountsOf(report));
        Assert.DoesNotContain(report.Messages, message => message is ProjectBuildStartedNotification or ProjectBuildFinishedNotification);
        Assert.Contains(report.Outputs, output => output.Text.Contains("restore", StringComparison.OrdinalIgnoreCase));
        Assert.True(File.Exists(Path.Combine(packages.UnpackedPath, "tiny.1.0.0.nupkg.sha512")), "the package was not unpacked");
        Assert.All(["Shop.Core", "Shop.Web"], name => Assert.True(File.Exists(packages.ResultOf(name)), $"{name} was not restored"));
        Assert.False(Directory.Exists(packages.Solution.PathOf("Shop.Core/bin")), "a project was built");
    }

    /// <summary>Covers NUGET-100: a restore of some projects leaves the others as they are.</summary>
    [Fact]
    public async Task Restore_WhenOnlySomeProjectsAreNamed_ShouldLeaveTheOthersAlone()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core", "Shop.Web");
        packages.WriteLibrary("Shop.Core");
        string named = packages.WriteLibrary("Shop.Web");
        using BuildProgram program = packages.StartProgram();

        // Act
        BuildReport report = await program.BuildAsync(BuildProgram.RequestFor(packages.Solution, RestoreChoice.Only) with { ProjectPaths = [named] });

        // Assert
        Assert.Equal(("succeeded", 0U, 0U, 0U), CountsOf(report));
        Assert.True(File.Exists(packages.ResultOf("Shop.Web")), "the named project was not restored");
        Assert.False(File.Exists(packages.ResultOf("Shop.Core")), "another project was restored");
        Assert.False(Directory.Exists(packages.Solution.PathOf("Shop.Web/bin")), "a project was built");
    }

    /// <summary>Covers RESTORE-031: without a restore, a build uses what is there and brings nothing.</summary>
    [Fact]
    public async Task Build_WhenTheRestoreIsLeftOut_ShouldUseOnlyThePackagesThatAreThere()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core");
        packages.WriteLibrary("Shop.Core");

        // Act
        BuildReport without = await packages.RunAsync(RestoreChoice.LeaveOut);
        bool wasRestored = File.Exists(packages.ResultOf("Shop.Core")) || Directory.Exists(packages.UnpackedPath);
        await packages.RunAsync(RestoreChoice.Only);
        BuildReport with = await packages.RunAsync(RestoreChoice.LeaveOut);

        // Assert
        Assert.Equal(("failed", false), (without.Response.Outcome, wasRestored));
        Assert.Equal(("succeeded", 1U, 0U, 0U), CountsOf(with));
        Assert.DoesNotContain(with.Outputs, output => output.ProjectNumber is null && output.Text.Contains("restore", StringComparison.OrdinalIgnoreCase));
    }

    [Fact]
    public async Task Build_WhenTheRestoreIsIncluded_ShouldRestoreThenBuild()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core");
        packages.WriteLibrary("Shop.Core");

        // Act
        BuildReport report = await packages.RunAsync(RestoreChoice.Run);

        // Assert
        Assert.Equal(("succeeded", 1U, 0U, 0U), CountsOf(report));
        Assert.True(File.Exists(packages.ResultOf("Shop.Core")), "the project was not restored");
    }

    /// <summary>Covers RESTORE-014: the error names its project, and the others get their packages all the same.</summary>
    [Fact]
    public async Task Restore_WhenAPackageDoesNotExist_ShouldNameTheProjectAndRestoreTheOthers()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core", "Shop.Web");
        packages.WriteLibrary("Shop.Core");
        string webPath = packages.WriteLibrary("Shop.Web", package: "Missing");

        // Act
        BuildReport report = await packages.RunAsync(RestoreChoice.Only);

        // Assert
        Assert.Equal(("failed", 0U, 0U, 0U), CountsOf(report));
        Assert.Equal(report.Response.ErrorCount, (uint)report.Diagnostics.Count(reported => reported.Diagnostic.Severity == BuildSeverity.Error));
        (BuildOutput output, BuildDiagnostic error) = Assert.Single(report.Diagnostics, reported => reported.Diagnostic.Severity == BuildSeverity.Error);
        Assert.Equal((null, webPath), (output.ProjectNumber, error.File));
        Assert.StartsWith("NU", error.Code, StringComparison.Ordinal);
        Assert.Contains("Missing", error.Text, StringComparison.Ordinal);
        Assert.True(File.Exists(packages.ResultOf("Shop.Core")), "the other project was not restored");
    }

    /// <summary>Covers RESTORE-015: a package that is on the computer already needs no package source.</summary>
    [Fact]
    public async Task Restore_WhenTheSourceIsGoneButThePackageIsThere_ShouldSucceed()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core");
        packages.WriteLibrary("Shop.Core");
        await packages.RunAsync(RestoreChoice.Only);
        File.Delete(packages.SourcePath);
        Directory.Delete(packages.Solution.PathOf("Shop.Core/obj"), recursive: true);

        // Act
        BuildReport report = await packages.RunAsync(RestoreChoice.Only);

        // Assert
        Assert.Equal("succeeded", report.Response.Outcome);
        Assert.True(File.Exists(packages.ResultOf("Shop.Core")), "the project was not restored");
    }

    /// <summary>
    /// Covers RESTORE-003: NuGet writes nothing when the packages are the same, so the host gives the file that says how the
    /// restore ended the time at which it started. No other file gets a new time, since a build would take it for changed.
    /// </summary>
    [Theory]
    [InlineData(RestoreChoice.Only)]
    [InlineData(RestoreChoice.Run)]
    public async Task Restore_WhenOnlyTheTimeOfAProjectChanged_ShouldMakeItsResultAsNewAndNothingElse(string restore)
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core");
        string projectPath = packages.WriteLibrary("Shop.Core");
        await packages.RunAsync(RestoreChoice.Only);
        File.SetLastWriteTimeUtc(packages.ResultOf("Shop.Core"), LongAgo);
        File.SetLastWriteTimeUtc(projectPath, DateTime.UtcNow);
        string resultBefore = await File.ReadAllTextAsync(packages.ResultOf("Shop.Core"), TestContext.Current.CancellationToken);
        DateTime assetsBefore = File.GetLastWriteTimeUtc(packages.ResultOf("Shop.Core", "project.assets.json"));
        DateTime propertiesBefore = File.GetLastWriteTimeUtc(packages.ResultOf("Shop.Core", "Shop.Core.csproj.nuget.g.props"));
        DateTime before = DateTime.UtcNow;

        // Act
        BuildReport report = await packages.RunAsync(restore);

        // Assert
        Assert.Equal("succeeded", report.Response.Outcome);
        Assert.InRange(File.GetLastWriteTimeUtc(packages.ResultOf("Shop.Core")), before.AddSeconds(-2), DateTime.UtcNow);
        Assert.True(File.GetLastWriteTimeUtc(packages.ResultOf("Shop.Core")) >= File.GetLastWriteTimeUtc(projectPath), "the project still counts as changed");
        Assert.Equal(resultBefore, await File.ReadAllTextAsync(packages.ResultOf("Shop.Core"), TestContext.Current.CancellationToken));
        Assert.Equal(assetsBefore, File.GetLastWriteTimeUtc(packages.ResultOf("Shop.Core", "project.assets.json")));
        Assert.Equal(propertiesBefore, File.GetLastWriteTimeUtc(packages.ResultOf("Shop.Core", "Shop.Core.csproj.nuget.g.props")));
    }

    /// <summary>Covers RESTORE-003: after a failure the next opening has to try again, so nothing may look newer than it is.</summary>
    [Fact]
    public async Task Restore_WhenItFails_ShouldLeaveTheTimeOfTheResults()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core", "Shop.Web");
        packages.WriteLibrary("Shop.Core");
        packages.WriteLibrary("Shop.Web");
        await packages.RunAsync(RestoreChoice.Only);
        File.SetLastWriteTimeUtc(packages.ResultOf("Shop.Core"), LongAgo);
        packages.WriteLibrary("Shop.Web", package: "Missing");

        // Act
        BuildReport report = await packages.RunAsync(RestoreChoice.Only);

        // Assert
        Assert.Equal("failed", report.Response.Outcome);
        Assert.Equal(LongAgo, File.GetLastWriteTimeUtc(packages.ResultOf("Shop.Core")));
    }

    /// <summary>Covers RESTORE-010 and RESTORE-021: cancelled right behind the request, so before anything could end.</summary>
    [Fact]
    public async Task Restore_WhenCancelledAtOnce_ShouldEndAsCancelledAndLeaveTheTimeOfTheResults()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core");
        packages.WriteLibrary("Shop.Core");
        await packages.RunAsync(RestoreChoice.Only);
        File.SetLastWriteTimeUtc(packages.ResultOf("Shop.Core"), LongAgo);
        using BuildProgram program = packages.StartProgram();
        await program.ReceiveAsync();

        // Act
        program.Send(BuildProgram.RequestFor(packages.Solution, RestoreChoice.Only));
        program.SendCancellation();
        BuildReport report = await program.FollowAsync([]);

        // Assert
        Assert.Equal(("cancelled", 0U, 0U, 0U), CountsOf(report));
        Assert.Equal(LongAgo, File.GetLastWriteTimeUtc(packages.ResultOf("Shop.Core")));
    }

    /// <summary>
    /// Covers RESTORE-002: a restore that nobody waits for leaves the computer to the user. A build never runs at that
    /// priority, since a process cannot raise itself again everywhere.
    /// </summary>
    [Theory]
    [InlineData(RestoreChoice.Only, true)]
    [InlineData(RestoreChoice.Run, false)]
    [InlineData(RestoreChoice.LeaveOut, false)]
    public async Task Build_WhenItOnlyRestores_ShouldRunAtALowerPriority(string restore, bool isLower)
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core");
        packages.WriteLibrary("Shop.Core");
        using BuildProgram program = packages.StartProgram();
        await program.ReceiveAsync();
        ProcessPriorityClass before = program.Priority;

        // Act
        program.Send(BuildProgram.RequestFor(packages.Solution, restore));
        await program.FollowAsync([]);

        // Assert
        ProcessPriorityClass expected = isLower ? ProcessPriorityClass.BelowNormal : before;
        Assert.Equal(expected, program.Priority);
    }

    /// <summary>Covers RESTORE-047: a project that the active configuration does not build is open like the others, so it needs its packages.</summary>
    [Fact]
    public async Task Restore_WhenTheConfigurationLeavesAProjectOut_ShouldRestoreItAllTheSame()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core", "Shop.Web");
        packages.WriteLibrary("Shop.Core");
        packages.WriteLibrary("Shop.Web");
        packages.Solution.WriteFile("Shop.slnx", """
            <Solution>
              <Project Path="Shop.Core/Shop.Core.csproj" />
              <Project Path="Shop.Web/Shop.Web.csproj">
                <Build Project="false" />
              </Project>
            </Solution>
            """);

        // Act
        BuildReport report = await packages.RunAsync(RestoreChoice.Only);

        // Assert
        Assert.Equal(("succeeded", 0U, 0U, 0U), CountsOf(report));
        Assert.All(["Shop.Core", "Shop.Web"], name => Assert.True(File.Exists(packages.ResultOf(name)), $"{name} was not restored"));
    }

    /// <summary>Covers RESTORE-047: nobody can restore projects that need each other, and the error names one of them. The others get their packages.</summary>
    [Fact]
    public async Task Restore_WhenProjectsNeedEachOther_ShouldNameThemAndRestoreTheOthers()
    {
        // Arrange
        using PackageSolution packages = new("Shop.Core", "Shop.Web", "Shop.Tools");
        string corePath = packages.WriteLibrary("Shop.Core");
        string webPath = packages.WriteLibrary("Shop.Web");
        packages.WriteLibrary("Shop.Tools");
        await AddReferenceAsync(corePath, webPath);
        await AddReferenceAsync(webPath, corePath);

        // Act
        BuildReport report = await packages.RunAsync(RestoreChoice.Only);

        // Assert
        Assert.Equal(("failed", 0U, 0U, 0U), CountsOf(report));
        IEnumerable<string?> named = report.Diagnostics.Where(reported => reported.Diagnostic.Severity == BuildSeverity.Error).Select(reported => reported.Diagnostic.File);
        Assert.Contains(named, path => path == corePath || path == webPath);
        Assert.True(File.Exists(packages.ResultOf("Shop.Tools")), "the project beside them was not restored");
    }

    private static async Task AddReferenceAsync(string projectPath, string referencedPath)
    {
        string text = await File.ReadAllTextAsync(projectPath, TestContext.Current.CancellationToken);
        string reference = $"""<ItemGroup><ProjectReference Include="{referencedPath}" /></ItemGroup></Project>""";
        await File.WriteAllTextAsync(projectPath, text.Replace("</Project>", reference, StringComparison.Ordinal), TestContext.Current.CancellationToken);
    }

    private static (string Outcome, uint Succeeded, uint Failed, uint UpToDate) CountsOf(BuildReport report) =>
        (report.Response.Outcome, report.Response.SucceededCount, report.Response.FailedCount, report.Response.UpToDateCount);
}
