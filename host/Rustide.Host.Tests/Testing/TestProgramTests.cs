using System.Diagnostics;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Tests.Testing;

/// <summary>
/// Tests for the host program's test mode (<c>Rustide.Host.dll test</c>), run as the frontend runs it: a process of its
/// own, spoken to over its standard input and output, that finds and runs the tests of a small built solution with the
/// test platform of the .NET SDK of its folder. They cover items 1 to 7 of "What the host has to deliver" in
/// specs/test/test-explorer.md. That the solution's folder can be deleted after the last of them is part of item 6.
/// </summary>
public sealed class TestProgramTests(TestedSolution solution) : IClassFixture<TestedSolution>
{
    private const string Framework = BuildSolution.TargetFramework;

    private static readonly string[] ShopTestNames = ["Adds_the_price", "Fails", "Is_skipped", "Takes(count: 1)", "Takes(count: 2)"];

    private TestProjectSelection All(string project) => new(solution.ProjectPath(project), TargetFramework: null, TestIdentifiers: null);

    /// <summary>Items 1, 2 and 7; TESTEXP-121, TESTEXP-123 and TESTEXP-127.</summary>
    [Fact]
    public async Task Discover_WhenTheSolutionIsBuilt_ShouldNameTheTestsOfEveryTestProjectAndRunNone()
    {
        // Arrange: another test of this class may have run the slow test before.
        File.Delete(solution.SlowTestIdPath);

        // Act
        TestReport report = await TestProgram.DiscoverAsync(solution.SolutionPath);

        // Assert: the tests, with their names, their place in the source and their traits.
        Assert.Equal(ShopTestNames, report.TestsOf("Shop.Tests.csproj").Select(test => test.Name).Order(StringComparer.Ordinal));
        DiscoveredTest adds = report.Test("Adds_the_price");
        Assert.Equal(("Shop.Tests.CartTests.Adds_the_price", "Shop.Tests", "CartTests", "Adds_the_price"), (adds.FullyQualifiedName, adds.NamespaceName, adds.ClassName, adds.MethodName));
        Assert.Equal(solution.TestsCodePath, adds.SourcePath);
        Assert.InRange(adds.SourceLine ?? 0, 1u, 40u);
        Assert.Equal([new TestTrait("Kind", "Fast")], report.Test("Takes(count: 1)").Traits);
        Assert.Equal(report.Tests.Count, report.Tests.Select(test => test.Identifier).Distinct().Count());
        Assert.Equal(["Never_ends"], report.TestsOf("Shop.Slow.csproj").Select(test => test.Name));

        // Each project whose tests were looked for ends with a notification that says so. Nothing is said about the tests of
        // a project that is not built, or of one that the test platform cannot run.
        string[] searched = ["Shop.Tests", "Shop.Crash", "Shop.Slow"];
        Assert.Equal(searched.Select(solution.ProjectPath).Order(), report.Discovered.Where(notification => notification.IsLast).Select(notification => notification.ProjectPath).Order());
        Assert.Equal(searched.Select(solution.ProjectPath).Order(), report.Discovered.Select(notification => notification.ProjectPath).Distinct().Order());
        Assert.All(report.Discovered, notification => Assert.Equal((TestProgram.RequestId, Framework), (notification.RequestId, notification.TargetFramework)));

        // The response counts the projects and names the one without built files; what cannot be shown is said, not left out.
        Assert.Equal((TestProgram.RequestId, "completed", 5u), (report.DiscoverResponse.RequestId, report.DiscoverResponse.Outcome, report.DiscoverResponse.TestProjectCount));
        Assert.Equal([solution.ProjectPath("Shop.Later")], report.DiscoverResponse.NotBuiltProjectPaths);
        Assert.Contains(report.Outputs, output => output.Severity == "warning" && output.Text.Contains(solution.ProjectPath("Shop.Newer"), StringComparison.Ordinal));
        Assert.Contains(report.Outputs, output => output.Severity == "information" && output.Text.Contains(solution.ProjectPath("Shop.Later"), StringComparison.Ordinal));

        // Nothing ran, and nothing but the search was reported.
        Assert.False(File.Exists(solution.SlowTestIdPath));
        Assert.DoesNotContain(report.Messages, message => message is TestRunStartedNotification or TestResultsNotification);
    }

    /// <summary>TESTEXP-121 and TESTEXP-123: the chosen projects only, and the same identifiers as in any other request.</summary>
    [Fact]
    public async Task Discover_WhenProjectsAreChosen_ShouldLookOnlyInThoseAndNameTheTestsAsBefore()
    {
        // Arrange
        TestReport all = await TestProgram.DiscoverAsync(solution.SolutionPath);

        // Act
        TestReport chosen = await TestProgram.DiscoverAsync(solution.SolutionPath, [solution.ProjectPath("Shop.Tests"), solution.ProjectPath("Shop.Core")]);

        // Assert
        Assert.Equal([solution.ProjectPath("Shop.Tests")], chosen.Discovered.Select(notification => notification.ProjectPath).Distinct());
        Assert.Equal(all.TestsOf("Shop.Tests.csproj").Select(test => test.Identifier).Order(), chosen.Tests.Select(test => test.Identifier).Order());
        Assert.Equal(("completed", 1u), (chosen.DiscoverResponse.Outcome, chosen.DiscoverResponse.TestProjectCount));
        Assert.Empty(chosen.DiscoverResponse.NotBuiltProjectPaths);
    }

    /// <summary>Item 3; TESTEXP-122, TESTEXP-124, TESTEXP-125 and TESTEXP-128.</summary>
    [Fact]
    public async Task Run_WhenAProjectIsChosen_ShouldFindItsTestsThenRunThemAndReportEachOnce()
    {
        // Act
        TestReport report = await TestProgram.RunAsync(solution.SolutionPath, [All("Shop.Tests")]);

        // Assert: the tests are named first, then the run begins, then the results come, and the response is last.
        int lastFound = report.Messages.Count - 1 - report.Messages.Reverse().TakeWhile(message => message is not TestsDiscoveredNotification).Count();
        int started = report.PositionOf(message => message is TestRunStartedNotification);
        int firstResult = report.PositionOf(message => message is TestResultsNotification);
        Assert.True(lastFound < started && started < firstResult, $"found until {lastFound}, started at {started}, first result at {firstResult}");
        Assert.Equal(new TestRunStartedNotification(TestProgram.RequestId, 5), Assert.Single(report.Messages.OfType<TestRunStartedNotification>()));
        Assert.Equal(ShopTestNames, report.Tests.Select(test => test.Name).Order(StringComparer.Ordinal));

        // Every test has exactly one result.
        Assert.Equal(report.Tests.Select(test => test.Identifier).Order(), report.Results.Select(result => result.TestIdentifier).Order());
        Assert.Equal(("passed", null, null), (report.ResultOf("Adds_the_price").Outcome, report.ResultOf("Adds_the_price").Message, report.ResultOf("Adds_the_price").StackTrace));
        TestResult failed = report.ResultOf("Fails");
        Assert.Equal("failed", failed.Outcome);
        Assert.Contains("5", failed.Message, StringComparison.Ordinal);
        Assert.Contains("CartTests.Fails", failed.StackTrace, StringComparison.Ordinal);
        Assert.Contains("about to fail", failed.StandardOutput, StringComparison.Ordinal);
        Assert.Equal(("skipped", "not today"), (report.ResultOf("Is_skipped").Outcome, report.ResultOf("Is_skipped").Message));
        Assert.Equal(["passed", "passed"], new[] { report.ResultOf("Takes(count: 1)").Outcome, report.ResultOf("Takes(count: 2)").Outcome });
        Assert.All(report.Results, result => Assert.False(result.IsTextCut));
        Assert.Subset(report.Tests.Select(test => test.Identifier).ToHashSet(), report.Messages.OfType<TestResultsNotification>().SelectMany(notification => notification.StartedTestIdentifiers).ToHashSet());

        // The response.
        Assert.Equal((TestProgram.RequestId, "completed", 0u), (report.RunResponse.RequestId, report.RunResponse.Outcome, report.RunResponse.MissingTestCount));
        Assert.Empty(report.RunResponse.NotBuiltProjectPaths);
    }

    /// <summary>TESTEXP-122 and TESTEXP-128: an identifier that names no test any more is counted, not an error.</summary>
    [Fact]
    public async Task Run_WhenTestsAreChosen_ShouldRunOnlyThoseAndCountTheOnesThatAreGone()
    {
        // Arrange
        TestReport found = await TestProgram.DiscoverAsync(solution.SolutionPath, [solution.ProjectPath("Shop.Tests")]);
        string adds = found.Test("Adds_the_price").Identifier;
        TestProjectSelection selection = new(solution.ProjectPath("Shop.Tests"), Framework, [adds, "gone", "gone-too"]);

        // Act
        TestReport report = await TestProgram.RunAsync(solution.SolutionPath, [selection, All("Shop.Later"), All("Shop.Core")]);

        // Assert
        Assert.Equal(1u, Assert.Single(report.Messages.OfType<TestRunStartedNotification>()).TestCount);
        Assert.Equal([(adds, "passed")], report.Results.Select(result => (result.TestIdentifier, result.Outcome)));
        Assert.Equal(ShopTestNames.Length, report.Tests.Count);
        Assert.Equal(("completed", 2u), (report.RunResponse.Outcome, report.RunResponse.MissingTestCount));
        Assert.Equal([solution.ProjectPath("Shop.Later")], report.RunResponse.NotBuiltProjectPaths);
        Assert.Contains(report.Outputs, output => output.Severity == "warning" && output.Text.Contains(solution.ProjectPath("Shop.Core"), StringComparison.Ordinal));
    }

    /// <summary>Item 5; TESTEXP-036 and TESTEXP-125.</summary>
    [Fact]
    public async Task Run_WhenATestEndsItsProgram_ShouldSayThatItNeverFinishedAndGoOnWithTheOtherProject()
    {
        // Act
        TestReport report = await TestProgram.RunAsync(solution.SolutionPath, [All("Shop.Crash"), All("Shop.Tests")]);

        // Assert
        Assert.Equal("processEnded", report.ResultOf("Ends_the_program").Outcome);
        Assert.Contains(report.Outputs, output => output.Severity == "error" && output.Text.Contains(solution.ProjectPath("Shop.Crash"), StringComparison.Ordinal));
        Assert.Equal(report.Tests.Select(test => test.Identifier).Order(), report.Results.Select(result => result.TestIdentifier).Order());
        Assert.Equal(["failed", "passed", "passed", "passed", "processEnded", "skipped"], report.Results.Select(result => result.Outcome).Order(StringComparer.Ordinal));
        Assert.Equal("completed", report.RunResponse.Outcome);
    }

    /// <summary>Item 4; TESTEXP-129 and TESTEXP-039.</summary>
    [Fact]
    public async Task Run_WhenCancelledWhileATestRuns_ShouldEndTheTestProgramAndAnswerThatItWasCancelled()
    {
        // Arrange
        File.Delete(solution.SlowTestIdPath);
        using TestProgram program = new();
        await program.ReceiveAsync();
        program.Send(new RunTestsRequest(TestProgram.RequestId, solution.SolutionPath, Configuration: null, Platform: null, [All("Shop.Slow")]));
        await program.WaitForFileAsync(solution.SlowTestIdPath);
        int testProgramId = int.Parse(File.ReadAllText(solution.SlowTestIdPath), System.Globalization.CultureInfo.InvariantCulture);

        // Act
        program.SendCancellation();
        TestReport report = await program.FollowToTheEndAsync();

        // Assert
        Assert.Equal((TestProgram.RequestId, "cancelled"), (report.RunResponse.RequestId, report.RunResponse.Outcome));
        Assert.Empty(report.Results);
        Assert.True(HasEnded(testProgramId), "the test program still runs");
    }

    /// <summary>TESTEXP-120: a host finds or runs tests once, and answers a second request in no way.</summary>
    [Fact]
    public async Task Discover_WhenASecondRequestFollows_ShouldAnswerOnlyTheFirst()
    {
        // Arrange
        using TestProgram program = new();
        await program.ReceiveAsync();

        // Act
        program.Send(new DiscoverTestsRequest(TestProgram.RequestId, solution.SolutionPath, Configuration: null, Platform: null, [solution.ProjectPath("Shop.Tests")]));
        program.Send(new RunTestsRequest(TestProgram.RequestId + 1, solution.SolutionPath, Configuration: null, Platform: null, [All("Shop.Tests")]));
        program.Send(new DiscoverTestsRequest(TestProgram.RequestId + 2, solution.SolutionPath, Configuration: null, Platform: null, ProjectPaths: null));
        TestReport report = await program.FollowToTheEndAsync();

        // Assert
        Assert.Equal((TestProgram.RequestId, "completed"), (report.DiscoverResponse.RequestId, report.DiscoverResponse.Outcome));
        Assert.Equal(ShopTestNames.Length, report.Tests.Count);
        Assert.Equal(2, program.Diagnostics.Split('\n').Count(line => line.StartsWith("Ignored a second request", StringComparison.Ordinal)));
    }

    /// <summary>TESTEXP-127: when the tests cannot be looked for at all, the request fails and an output of severity error says why.</summary>
    [Fact]
    public async Task Discover_WhenTheSolutionCannotBeRead_ShouldFailAndSayWhy()
    {
        // Arrange
        using BuildSolution broken = new();
        broken.WriteFile("Shop.slnx", "<Solution><Project");

        // Act
        TestReport report = await TestProgram.DiscoverAsync(broken.SolutionPath);

        // Assert
        Assert.Equal((TestProgram.RequestId, "failed", 0u), (report.DiscoverResponse.RequestId, report.DiscoverResponse.Outcome, report.DiscoverResponse.TestProjectCount));
        Assert.Contains(report.Outputs, output => output.Severity == "error" && output.Text.Length > 0);
        Assert.Empty(report.Discovered);
    }

    /// <summary>Item 7: a solution whose test projects were never built is left as it is, and nothing is found in it.</summary>
    [Fact]
    public async Task Run_WhenNothingIsBuilt_ShouldRunNothingAndWriteNothingIntoTheSolution()
    {
        // Arrange
        using BuildSolution notBuilt = new("Shop.Later/Shop.Later.csproj");
        notBuilt.WriteLibrary("Shop.Later", "public class Nothing;", properties: "<IsTestProject>true</IsTestProject>");
        string[] filesBefore = [.. Directory.EnumerateFileSystemEntries(notBuilt.Folder, "*", SearchOption.AllDirectories).Order()];

        // Act
        TestReport report = await TestProgram.RunAsync(notBuilt.SolutionPath, projects: null);

        // Assert
        Assert.Equal(("completed", 0u), (report.RunResponse.Outcome, report.RunResponse.MissingTestCount));
        Assert.Equal([notBuilt.PathOf("Shop.Later/Shop.Later.csproj")], report.RunResponse.NotBuiltProjectPaths);
        Assert.Equal(0u, Assert.Single(report.Messages.OfType<TestRunStartedNotification>()).TestCount);
        Assert.Empty(report.Results);
        Assert.Equal(filesBefore, Directory.EnumerateFileSystemEntries(notBuilt.Folder, "*", SearchOption.AllDirectories).Order());
    }

    /// <summary>SETREE-047: a container project is no test project, though a file that all projects of the folder include says so.</summary>
    [Fact]
    public async Task Run_WhenAContainerProjectHasThePropertyOfATestProject_ShouldNotCountItAmongTheTestProjects()
    {
        // Arrange
        using BuildSolution solution = new("Compose/Compose.dcproj", "Shop.Later/Shop.Later.csproj");
        solution.WriteFile("Directory.Build.props", "<Project><PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup></Project>");
        solution.WriteFile("Compose/Compose.dcproj", """<Project Sdk="Microsoft.Docker.Sdk"><ItemGroup><None Include="compose.yml" /></ItemGroup></Project>""");
        solution.WriteLibrary("Shop.Later", "public class Nothing;");

        // Act
        TestReport report = await TestProgram.RunAsync(solution.SolutionPath, projects: null);

        // Assert
        Assert.Equal("completed", report.RunResponse.Outcome);
        Assert.Equal([solution.PathOf("Shop.Later/Shop.Later.csproj")], report.RunResponse.NotBuiltProjectPaths);
    }

    // Returns whether the program with the id has ended. An id that the system gave to another program meanwhile counts as running.
    private static bool HasEnded(int processId)
    {
        try
        {
            using Process process = Process.GetProcessById(processId);
            return process.HasExited;
        }
        catch (ArgumentException)
        {
            return true;
        }
    }
}
