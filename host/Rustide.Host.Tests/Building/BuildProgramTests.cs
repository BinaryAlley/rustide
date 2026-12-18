using System.Diagnostics;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Building;

/// <summary>
/// Tests for the host program's build mode (<c>Rustide.Host.dll build</c>), run as the frontend runs it: a process of its
/// own, spoken to over its standard input and output, that builds small solutions with the .NET SDK of their folder. They
/// cover items 1 to 12 of "What the host has to deliver" in specs/build/shared-behavior.md.
/// </summary>
public sealed class BuildProgramTests
{
    // The solution file of Build_WhenTheSolutionFileMapsTheConfiguration: a dependency without a reference, a project
    // configuration of another name, and a project that takes no part.
    private const string MappedSolution = """
        Microsoft Visual Studio Solution File, Format Version 12.00
        Project("{9A19103F-16F7-4668-BE54-9A1E7A4F7556}") = "First", "First\First.csproj", "{11111111-1111-1111-1111-111111111111}"
        	ProjectSection(ProjectDependencies) = postProject
        		{22222222-2222-2222-2222-222222222222} = {22222222-2222-2222-2222-222222222222}
        	EndProjectSection
        EndProject
        Project("{9A19103F-16F7-4668-BE54-9A1E7A4F7556}") = "Second", "Second\Second.csproj", "{22222222-2222-2222-2222-222222222222}"
        EndProject
        Project("{9A19103F-16F7-4668-BE54-9A1E7A4F7556}") = "Left", "Left\Left.csproj", "{33333333-3333-3333-3333-333333333333}"
        EndProject
        Global
        	GlobalSection(SolutionConfigurationPlatforms) = preSolution
        		Debug|x64 = Debug|x64
        		Release|x64 = Release|x64
        	EndGlobalSection
        	GlobalSection(ProjectConfigurationPlatforms) = postSolution
        		{11111111-1111-1111-1111-111111111111}.Debug|x64.ActiveCfg = Debug|x64
        		{11111111-1111-1111-1111-111111111111}.Debug|x64.Build.0 = Debug|x64
        		{11111111-1111-1111-1111-111111111111}.Release|x64.ActiveCfg = Release|x64
        		{11111111-1111-1111-1111-111111111111}.Release|x64.Build.0 = Release|x64
        		{22222222-2222-2222-2222-222222222222}.Debug|x64.ActiveCfg = Debug|Any CPU
        		{22222222-2222-2222-2222-222222222222}.Debug|x64.Build.0 = Debug|Any CPU
        		{22222222-2222-2222-2222-222222222222}.Release|x64.ActiveCfg = Shipping|Any CPU
        		{22222222-2222-2222-2222-222222222222}.Release|x64.Build.0 = Shipping|Any CPU
        		{33333333-3333-3333-3333-333333333333}.Debug|x64.ActiveCfg = Debug|x64
        		{33333333-3333-3333-3333-333333333333}.Release|x64.ActiveCfg = Release|x64
        	EndGlobalSection
        EndGlobal
        """;

    /// <summary>Items 1, 3, 4, 5, 10 and 12; BUILD-010, BUILD-011 and BUILD-016. The folder can be deleted afterwards: BUILDBASE-026.</summary>
    [Fact]
    public async Task Build_WhenRunAgain_ShouldBuildInOrderAndThenOnlyWhatChanged()
    {
        // Arrange
        using BuildSolution solution = new("Shop.Web/Shop.Web.csproj", "Shop.Core/Shop.Core.csproj", "Shop.Tools/Shop.Tools.csproj");
        solution.WriteLibrary("Shop.Web", "public class Page : Customer;", references: ["Shop.Core"]);
        string corePath = solution.WriteLibrary("Shop.Core", "public class Customer;");
        solution.WriteLibrary("Shop.Tools", "public class Tool;");

        // Act
        BuildReport first = await BuildProgram.BuildAsync(solution);
        BuildReport second = await BuildProgram.BuildAsync(solution);
        solution.WriteFile("Shop.Tools/Code.cs", "public class Tool { public int Size; }");
        BuildReport third = await BuildProgram.BuildAsync(solution);

        // Assert
        Assert.Equal(("Debug", "Any CPU", 3U), (first.Started.Configuration, first.Started.Platform, first.Started.ProjectCount));
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 3, Failed: 0, UpToDate: 0, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(first));
        Assert.All(first.Finished, finished => Assert.Equal((new ProjectBuildOutcome.Succeeded(), true), (finished.Outcome, finished.IsCompiled)));
        BuildProject core = first.FinishedOf("Shop.Core.csproj").Project;
        Assert.Equal((corePath, "Debug", "AnyCPU"), (core.Path, core.Configuration, core.Platform));
        Assert.True(
            first.PositionOf(message => message is ProjectBuildFinishedNotification finished && finished.Project == core)
                < first.PositionOf(message => message is ProjectBuildStartedNotification started && Path.GetFileName(started.Project.Path) == "Shop.Web.csproj"),
            "Shop.Web needs Shop.Core, so it starts after it");
        Assert.Equal([1U, 2U, 3U], first.Messages.OfType<ProjectBuildStartedNotification>().Select(started => started.Project.Number));
        Assert.Contains(first.Outputs, output => output.ProjectNumber == core.Number && output.Text.EndsWith("Shop.Core.dll", StringComparison.Ordinal));
        Assert.Contains(first.Outputs, output => output.ProjectNumber is null && output.Text.Contains("restore", StringComparison.OrdinalIgnoreCase));

        Assert.Equal(new BuildCounts("succeeded", Succeeded: 0, Failed: 0, UpToDate: 3, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(second));
        Assert.All(second.Finished, finished => Assert.Equal((new ProjectBuildOutcome.UpToDate(), false), (finished.Outcome, finished.IsCompiled)));

        Assert.Equal(new BuildCounts("succeeded", Succeeded: 1, Failed: 0, UpToDate: 2, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(third));
        Assert.True(third.FinishedOf("Shop.Tools.csproj").IsCompiled);
    }

    /// <summary>Item 6, BUILD-017 and ERRORLIST-035.</summary>
    [Fact]
    public async Task Build_WhenProjectsDoNotCompile_ShouldReportTheCompilersErrorsAsDataAndSkipWhatNeedsThem()
    {
        // Arrange
        using BuildSolution solution = new("Shop.Core/Shop.Core.csproj", "Shop.Web/Shop.Web.csproj", "Shop.Tools/Shop.Tools.csproj", "Shop.Strict/Shop.Strict.csproj");
        const string UnusedVariable = "public class Tool\n{\n    public void Run() { int unused; }\n}\n";
        string corePath = solution.WriteLibrary("Shop.Core", "public class Customer\n{\n    public int Age => missing;\n}\n");
        solution.WriteLibrary("Shop.Web", "public class Page : Customer;", references: ["Shop.Core"]);
        solution.WriteLibrary("Shop.Tools", UnusedVariable);
        solution.WriteLibrary("Shop.Strict", UnusedVariable, properties: "<TreatWarningsAsErrors>true</TreatWarningsAsErrors>");

        // Act
        BuildReport report = await BuildProgram.BuildAsync(solution);

        // Assert
        Assert.Equal(new BuildCounts("failed", Succeeded: 1, Failed: 2, UpToDate: 0, Skipped: 1, Errors: 2, Warnings: 1), BuildCounts.Of(report));
        Assert.Equal(new ProjectBuildOutcome.Skipped(new SkipReason.DependencyFailed(corePath)), report.FinishedOf("Shop.Web.csproj").Outcome);

        (BuildOutput output, BuildDiagnostic error) = Assert.Single(report.Diagnostics, reported => reported.Diagnostic.Code == "CS0103");
        Assert.Equal(report.FinishedOf("Shop.Core.csproj").Project.Number, output.ProjectNumber);
        Assert.Equal(("error", solution.PathOf("Shop.Core/Code.cs"), BuildSolution.TargetFramework), (error.Severity, error.File, error.TargetFramework));
        Assert.Equal((3U, 23U), (error.Line, error.Column));
        Assert.Contains("'missing'", error.Text, StringComparison.Ordinal);
        Assert.DoesNotContain("CS0103", error.Text, StringComparison.Ordinal);
        Assert.StartsWith($"{error.File}(3,23", output.Text, StringComparison.Ordinal);
        Assert.Contains(error.Text, output.Text, StringComparison.Ordinal);

        Assert.Equal("warning", SeverityIn("Shop.Tools.csproj"));
        Assert.Equal("error", SeverityIn("Shop.Strict.csproj"));

        string SeverityIn(string fileName) => Assert.Single(
            report.Diagnostics,
            reported => reported.Diagnostic.Code == "CS0168" && reported.Output.ProjectNumber == report.FinishedOf(fileName).Project.Number).Diagnostic.Severity;
    }

    /// <summary>Item 6, and the edge case "a project built for several target frameworks" of specs/build/building.md.</summary>
    [Fact]
    public async Task Build_WhenAProjectHasSeveralTargetFrameworks_ShouldCountItOnceAndNameTheFrameworkOfEachError()
    {
        // Arrange
        using BuildSolution solution = new("Shop.Core/Shop.Core.csproj");
        solution.WriteLibrary("Shop.Core", "public class Customer { public int Age => missing; }");
        solution.WriteFile("Shop.Core/Shop.Core.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFrameworks>{BuildSolution.TargetFramework};{BuildSolution.TargetFramework}-windows</TargetFrameworks>
                <EnableWindowsTargeting>true</EnableWindowsTargeting>
              </PropertyGroup>
            </Project>
            """);

        // Act
        BuildReport report = await BuildProgram.BuildAsync(solution);

        // Assert
        Assert.Equal((1U, 1U), (report.Started.ProjectCount, report.Response.FailedCount));
        Assert.Single(report.Finished);
        IEnumerable<string?> frameworks = report.Diagnostics.Where(reported => reported.Diagnostic.Code == "CS0103").Select(reported => reported.Diagnostic.TargetFramework);
        Assert.Equal([BuildSolution.TargetFramework, BuildSolution.TargetFramework + "-windows"], frameworks.Order(StringComparer.Ordinal));
    }

    /// <summary>Items 5, 6 and 7, and BUILD-047: errors, warnings and messages of high importance, unchanged.</summary>
    [Fact]
    public async Task Build_WhenAProjectReportsWithoutAFile_ShouldSendWhatIsKnownAndLeaveOutTheRest()
    {
        // Arrange
        using BuildSolution solution = new("Shop.Core/Shop.Core.csproj");
        solution.WriteTasks("Shop.Core", """
            <Message Importance="high" Text="a plain line" />
            <Message Importance="normal" Text="a line nobody asked for" />
            <Message IsCritical="true" Code="SHOP0" Text="a message with a code" />
            <Warning Code="SHOP1" Text="first line%0Asecond line" HelpLink="https://example.com/shop1" />
            <Warning Text="no code" />
            <Error Code="SHOP2" Text="it broke" />
            """);

        // Act
        BuildReport report = await BuildProgram.BuildAsync(solution);

        // Assert
        Assert.Equal(new BuildCounts("failed", Succeeded: 0, Failed: 1, UpToDate: 0, Skipped: 0, Errors: 1, Warnings: 2), BuildCounts.Of(report));
        Assert.Equal(5, report.ProjectOutputs.Count);
        Assert.All(report.ProjectOutputs, output => Assert.Equal(1U, output.ProjectNumber));
        Assert.Equal(("a plain line", null), (report.ProjectOutputs[0].Text, report.ProjectOutputs[0].Diagnostic));
        Assert.DoesNotContain(report.Outputs, output => output.Text.Contains("nobody asked for", StringComparison.Ordinal));
        Assert.Equal(
            [
                ("message", "SHOP0", "a message with a code", null),
                ("warning", "SHOP1", "first line\nsecond line", "https://example.com/shop1"),
                ("warning", null, "no code", null),
                ("error", "SHOP2", "it broke", null),
            ],
            report.Diagnostics.Select(reported => (reported.Diagnostic.Severity, reported.Diagnostic.Code, reported.Diagnostic.Text, reported.Diagnostic.HelpAddress)));
    }

    /// <summary>Item 7, and the edge case "no .NET SDK, or not the one the solution asks for" of specs/build/shared-behavior.md.</summary>
    [Fact]
    public async Task Build_WhenTheSdkTheSolutionAsksForIsMissing_ShouldFailWithOneErrorThatBelongsToNothing()
    {
        // Arrange
        using BuildSolution solution = new("Shop.Core/Shop.Core.csproj");
        solution.WriteLibrary("Shop.Core", "public class Customer;");
        solution.WriteFile("global.json", """{ "sdk": { "version": "99.0.100", "rollForward": "disable" } }""");

        // Act
        BuildReport report = await BuildProgram.BuildAsync(solution);

        // Assert
        Assert.Equal(("failed", 1U), (report.Response.Outcome, report.Response.ErrorCount));
        Assert.Empty(report.Finished);
        (BuildOutput output, BuildDiagnostic error) = Assert.Single(report.Diagnostics);
        Assert.Equal((null, "error", null, null), (output.ProjectNumber, error.Severity, error.File, error.Line));
        Assert.Contains("99.0.100", error.Text, StringComparison.Ordinal);
    }

    /// <summary>Item 7, BUILD-018, and the edge case "a circular reference" of specs/build/building.md.</summary>
    [Fact]
    public async Task Build_WhenProjectsCannotBeReadOrNeedEachOther_ShouldFailThoseWithMsbuildsMessageAndBuildTheOthers()
    {
        // Arrange
        using BuildSolution solution = new("Broken/Broken.csproj", "Missing/Missing.csproj", "Egg/Egg.csproj", "Hen/Hen.csproj", "Shop.Core/Shop.Core.csproj");
        string brokenPath = solution.WriteFile("Broken/Broken.csproj", "<Project><PropertyGroup>");
        solution.WriteLibrary("Egg", "public class Egg;", references: ["Hen"]);
        solution.WriteLibrary("Hen", "public class Hen;", references: ["Egg"]);
        solution.WriteLibrary("Shop.Core", "public class Customer;");

        // Act
        BuildReport report = await BuildProgram.BuildAsync(solution);

        // Assert
        Assert.Equal(("failed", 1U, 4U, 0U), (report.Response.Outcome, report.Response.SucceededCount, report.Response.FailedCount, report.Response.SkippedCount));
        Assert.Equal(new ProjectBuildOutcome.Succeeded(), report.FinishedOf("Shop.Core.csproj").Outcome);
        Assert.Contains(report.Diagnostics, reported => reported.Diagnostic is { Severity: "error", Code: "MSB4025" } && reported.Diagnostic.File == brokenPath);
        Assert.Contains(report.Diagnostics, reported => reported.Diagnostic.Severity == "error" && reported.Output.Text.Contains("Missing.csproj", StringComparison.Ordinal));
        Assert.Contains(report.Diagnostics, reported => reported.Diagnostic is { Severity: "error", Code: "MSB4006" });
    }

    /// <summary>Items 1 and 4, BUILD-016 for the dependencies the solution file holds, BUILD-018 and BUILDCONFIG-023.</summary>
    [Fact]
    public async Task Build_WhenTheSolutionFileMapsTheConfiguration_ShouldFollowItAndItsDependencies()
    {
        // Arrange
        using BuildSolution solution = new();
        foreach (string name in new[] { "First", "Second", "Left" })
        {
            solution.WriteTasks(name, """<Message Importance="high" Text="$(MSBuildProjectName) $(Configuration) $(Platform)" />""");
        }
        string solutionPath = solution.WriteFile("Shop.sln", MappedSolution);
        using BuildProgram program = new();

        // Act
        BuildReport report = await program.BuildAsync(BuildProgram.RequestFor(solution) with { SolutionPath = solutionPath, Configuration = "Release", Platform = "x64" });

        // Assert
        Assert.Equal(("Release", "x64", 3U), (report.Started.Configuration, report.Started.Platform, report.Started.ProjectCount));
        Assert.Equal(["Second Shipping AnyCPU", "First Release x64"], report.ProjectOutputs.Select(output => output.Text));
        Assert.Equal(new ProjectBuildOutcome.Skipped(new SkipReason.NotInConfiguration()), report.FinishedOf("Left.csproj").Outcome);
        Assert.Equal(1U, report.Response.SkippedCount);
    }

    /// <summary>The edge case "a solution without projects" of specs/build/building.md.</summary>
    [Fact]
    public async Task Build_WhenTheSolutionHasNoProjects_ShouldSucceedWithNone()
    {
        // Arrange
        using BuildSolution solution = new();

        // Act
        BuildReport report = await BuildProgram.BuildAsync(solution);

        // Assert
        Assert.Equal(0U, report.Started.ProjectCount);
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 0, Failed: 0, UpToDate: 0, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
    }

    /// <summary>Item 3 and BUILD-016. Each of the two projects ends only once the other one runs, so one after the other they never would.</summary>
    [Fact]
    public async Task Build_WhenProjectsAreIndependent_ShouldBuildThemAtTheSameTime()
    {
        // Arrange
        using BuildSolution solution = new("Left/Left.csproj", "Right/Right.csproj");
        solution.WriteTasks("Left", solution.WaitTask("left", "right"));
        solution.WriteTasks("Right", solution.WaitTask("right", "left"));

        // Act
        BuildReport report = await BuildProgram.BuildAsync(solution);

        // Assert
        Assert.Equal(("succeeded", 0U), (report.Response.Outcome, report.Response.FailedCount));
    }

    /// <summary>Item 3: never more projects at the same time than the request allows.</summary>
    [Fact]
    public async Task Build_WhenOneProjectAtATimeIsAllowed_ShouldStartEachAfterTheOneBeforeEnded()
    {
        // Arrange
        string[] names = ["One", "Two", "Three", "Four"];
        using BuildSolution solution = new([.. names.Select(name => $"{name}/{name}.csproj")]);
        foreach (string name in names)
        {
            solution.WriteTasks(name, """<Message Importance="high" Text="built" />""");
        }
        using BuildProgram program = new();

        // Act
        BuildReport report = await program.BuildAsync(BuildProgram.RequestFor(solution) with { MaximumParallelProjectCount = 1 });

        // Assert
        IEnumerable<bool> isStart = report.Messages.Where(message => message is ProjectBuildStartedNotification or ProjectBuildFinishedNotification)
            .Select(message => message is ProjectBuildStartedNotification);
        Assert.Equal([true, false, true, false, true, false, true, false], isStart);
    }

    /// <summary>Item 9: what the frontend does not take is held back or left out with its number, but never an error, a warning or the result.</summary>
    [Fact]
    public async Task Build_WhenOutputIsNotTaken_ShouldLeaveOutOnlyPlainLinesAndSayHowMany()
    {
        // Arrange
        const int LineCount = 200_000;
        using BuildSolution solution = new("Shop.Core/Shop.Core.csproj");
        solution.WriteFile("flood.txt", string.Concat(Enumerable.Range(0, LineCount).Select(line => $"line {line}\n")));
        solution.WriteTasks("Shop.Core", $"""
            <Warning Code="BEFORE" Text="before the flood" />
            {solution.PrintTask("flood.txt")}
            <Warning Code="AFTER" Text="after the flood" />
            <WriteLinesToFile File="{solution.PathOf("flooded")}" Lines="done" />
            """);
        using BuildProgram program = new();
        await program.ReceiveAsync();
        program.Send(BuildProgram.RequestFor(solution) with { MaximumPendingBatchCount = 2 });

        // Act
        List<IMessageFromHost> untaken = [];
        while (untaken.OfType<BuildOutputNotification>().Count() < 2)
        {
            untaken.Add(await program.ReceiveAsync());
        }
        await program.WaitForFileAsync(solution.PathOf("flooded"));
        program.Send(new BuildOutputTakenNotification(BuildProgram.RequestId, 2));
        BuildReport report = await program.FollowAsync(untaken);

        // Assert
        IReadOnlyList<BuildOutputNotification> batches = [.. report.Messages.OfType<BuildOutputNotification>()];
        ulong omitted = batches.Aggregate(0UL, (sum, batch) => sum + batch.OmittedOutputCount);
        int[] lines = [.. report.Outputs.Where(output => output.Text.StartsWith("line ", StringComparison.Ordinal)).Select(output => int.Parse(output.Text.AsSpan(5)))];
        Assert.True(omitted > 0, $"nobody took {LineCount} lines, so some had to be left out");
        Assert.Equal(LineCount, lines.Length + (int)omitted);
        Assert.Equal(lines.Order(), lines);
        Assert.Equal(["BEFORE", "AFTER"], report.Diagnostics.Select(reported => reported.Diagnostic.Code));
        Assert.All(batches, batch => Assert.InRange(batch.Outputs.Count, 0, 1_000));
        Assert.Equal("succeeded", report.Response.Outcome);
    }

    /// <summary>Item 5 and BUILDBASE-024: whatever a tool prints arrives, and a tool that asks for input gets none.</summary>
    [Fact]
    public async Task Build_WhenAToolPrintsAnythingOrReadsInput_ShouldSendItsLinesAndNeverWaitForAnAnswer()
    {
        // Arrange
        using BuildSolution solution = new("Shop.Core/Shop.Core.csproj");
        string hugeLine = new('x', 3_000_000);
        byte[] invalid = [0xC3, 0x28, 0xFF, 0xFE, (byte)'!', (byte)'\n'];
        File.WriteAllBytes(solution.PathOf("strange.txt"), [.. "\e[31mred\e[0m \a é𝄞\n"u8, .. invalid, .. System.Text.Encoding.ASCII.GetBytes(hugeLine), .. "\nlast\n"u8]);
        string readInput = OperatingSystem.IsWindows() ? """<Exec Command="sort" />""" : """<Exec Command="cat" />""";
        solution.WriteTasks("Shop.Core", solution.PrintTask("strange.txt") + readInput);

        // Act
        BuildReport report = await BuildProgram.BuildAsync(solution);

        // Assert
        string[] texts = [.. report.ProjectOutputs.Select(output => output.Text)];
        Assert.Equal(4, texts.Length);
        Assert.Equal(("\e[31mred\e[0m \a é𝄞", hugeLine, "last"), (texts[0], texts[2], texts[3]));
        Assert.EndsWith("!", texts[1], StringComparison.Ordinal);
        Assert.Equal("succeeded", report.Response.Outcome);
    }

    /// <summary>Item 8, BUILD-041 and BUILD-042.</summary>
    [Fact]
    public async Task Build_WhenCancelledWhileAToolRuns_ShouldEndTheToolKeepWhatEndedAndStartNothingNew()
    {
        // Arrange
        using BuildSolution solution = new("Done/Done.csproj", "Endless/Endless.csproj", "Later/Later.csproj");
        solution.WriteTasks("Done", """<Exec Command="echo done" />""");
        solution.WriteTasks("Endless", solution.WaitTask("id", "never"), "Done");
        solution.WriteTasks("Later", """<Error Text="this project must not start" />""", "Endless");
        using BuildProgram program = new();
        await program.ReceiveAsync();
        program.Send(BuildProgram.RequestFor(solution));
        await program.WaitForFileAsync(solution.PathOf("id"));

        // Act
        program.SendCancellation();
        BuildReport report = await program.FollowAsync([]);

        // Assert
        Assert.Equal(("cancelled", 1U, 0U, 2U), (report.Response.Outcome, report.Response.SucceededCount, report.Response.FailedCount, report.Response.SkippedCount));
        Assert.DoesNotContain(report.Messages.OfType<ProjectBuildStartedNotification>(), started => Path.GetFileName(started.Project.Path) == "Later.csproj");
        AssertHasEnded(solution.PathOf("id"));
    }

    /// <summary>Item 8: a cancellation right behind the request.</summary>
    [Fact]
    public async Task Build_WhenCancelledAtOnce_ShouldEndAsCancelled()
    {
        // Arrange
        using BuildSolution solution = new("Shop.Core/Shop.Core.csproj");
        solution.WriteTasks("Shop.Core", solution.WaitTask("id", "never"));
        using BuildProgram program = new();
        await program.ReceiveAsync();

        // Act
        program.Send(BuildProgram.RequestFor(solution));
        program.SendCancellation();
        BuildReport report = await program.FollowAsync([]);

        // Assert
        Assert.Equal(("cancelled", 0U, 0U), (report.Response.Outcome, report.Response.SucceededCount, report.Response.FailedCount));
    }

    /// <summary>Item 11 and BUILDBASE-026: the frontend is gone in the middle of a build.</summary>
    [Fact]
    public async Task Build_WhenTheInputEndsMeanwhile_ShouldEndWithEverythingItStarted()
    {
        // Arrange
        using BuildSolution solution = new("Endless/Endless.csproj");
        solution.WriteTasks("Endless", solution.WaitTask("id", "never"));
        using BuildProgram program = new();
        await program.ReceiveAsync();
        program.Send(BuildProgram.RequestFor(solution));
        await program.WaitForFileAsync(solution.PathOf("id"));

        // Act
        await program.CloseAsync();

        // Assert
        AssertHasEnded(solution.PathOf("id"));
    }

    /// <summary>What no well-behaved frontend sends: broken lines, numbers that make no sense, and a second build while one runs.</summary>
    [Fact]
    public async Task Build_WhenLinesAreHostile_ShouldIgnoreEachWithADiagnosticAndBuildOnce()
    {
        // Arrange
        using BuildSolution solution = new("Shop.Core/Shop.Core.csproj");
        solution.WriteTasks("Shop.Core", solution.WaitTask("id", "go"));
        string[] hostile =
        [
            "",
            "not json",
            "null",
            """{"type":"buildSolutionRequest","body":{}}""",
            """{"type":"buildSolutionRequest","body":{"requestId":7,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":0,"maximumPendingBatchCount":1}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":404}}""",
            """{"type":"buildOutputTakenNotification","body":{"requestId":404,"batchCount":1}}""",
            """{"type":"workspaceClosedNotification","body":{}}""",
        ];
        using BuildProgram program = new();
        await program.ReceiveAsync();
        foreach (string line in hostile)
        {
            program.SendLine(line);
        }
        program.Send(BuildProgram.RequestFor(solution));
        await program.WaitForFileAsync(solution.PathOf("id"));

        // Act
        program.Send(BuildProgram.RequestFor(solution) with { RequestId = 8 });
        program.Send(new BuildOutputTakenNotification(BuildProgram.RequestId, uint.MaxValue));
        solution.WriteFile("go", "");
        BuildReport report = await program.FollowAsync([]);
        int exitCode = await program.CloseAsync();

        // Assert
        Assert.Equal((BuildProgram.RequestId, "succeeded", 1U), (report.Response.RequestId, report.Response.Outcome, report.Response.SucceededCount));
        Assert.Equal(0, exitCode);
        int ignoredCount = program.Diagnostics.Split('\n').Count(line => line.StartsWith("Ignored", StringComparison.Ordinal));
        Assert.Equal(hostile.Length + 1, ignoredCount);
    }

    // Fails when the process whose id the file holds still runs.
    private static void AssertHasEnded(string idFile)
    {
        int id = int.Parse(File.ReadAllText(idFile).Trim());
        try
        {
            using Process process = Process.GetProcessById(id);
            Assert.True(process.HasExited, $"the tool {process.ProcessName} still runs");
        }
        catch (ArgumentException)
        {
            // No process has this id any more.
        }
    }

    // The numbers of a build's response, so that a test compares them all at once.
    private sealed record BuildCounts(string Outcome, uint Succeeded, uint Failed, uint UpToDate, uint Skipped, uint Errors, uint Warnings)
    {
        public static BuildCounts Of(BuildReport report) => new(
            report.Response.Outcome,
            report.Response.SucceededCount,
            report.Response.FailedCount,
            report.Response.UpToDateCount,
            report.Response.SkippedCount,
            report.Response.ErrorCount,
            report.Response.WarningCount);
    }
}
