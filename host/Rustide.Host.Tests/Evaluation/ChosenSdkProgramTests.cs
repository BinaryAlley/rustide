using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Evaluation;

/// <summary>
/// Tests of the real host program in the modes that need the .NET SDK of a solution, when a <c>global.json</c> chooses it.
/// The .NET runtime lists the installed SDKs on standard output when the chosen one is missing, which must never reach the
/// frontend. What it writes may come only when the program ends, so each test reads to the end.
/// </summary>
public sealed class ChosenSdkProgramTests
{
    private const string MissingVersion = "99.0.100";

    /// <summary>The edge case "no .NET SDK, or not the one the solution asks for" of specs/build/shared-behavior.md.</summary>
    [Fact]
    public async Task Build_WhenTheChosenSdkIsMissing_ShouldNameItAndWriteNothingButMessages()
    {
        // Arrange
        using BuildSolution solution = NewSolution();
        string file = Choose(solution, MissingVersion);
        using BuildProgram program = new();

        // Act
        BuildReport report = await program.BuildAsync(BuildProgram.RequestFor(solution));

        // Assert
        Assert.Equal("failed", report.Response.Outcome);
        string text = Assert.Single(report.Diagnostics).Diagnostic.Text;
        Assert.Contains(MissingVersion, text, StringComparison.Ordinal);
        Assert.Contains(file, text, StringComparison.Ordinal);
        AssertEndedQuietly(await program.CloseAndReadAsync());
    }

    /// <summary>What <c>discoverTestsResponse</c> says of the outcome <c>failed</c> in specs/test/test-explorer.md.</summary>
    [Fact]
    public async Task DiscoverTests_WhenTheChosenSdkIsMissing_ShouldNameItAndWriteNothingButMessages()
    {
        // Arrange
        using BuildSolution solution = NewSolution();
        string file = Choose(solution, MissingVersion);
        using TestProgram program = new();
        await program.ReceiveAsync();

        // Act
        program.Send(new DiscoverTestsRequest(HostProgram.RequestId, solution.SolutionPath, Configuration: null, Platform: null, ProjectPaths: null));
        TestReport report = await program.FollowAsync();

        // Assert
        Assert.Equal("failed", report.DiscoverResponse.Outcome);
        string text = Assert.Single(report.Outputs).Text;
        Assert.Contains(MissingVersion, text, StringComparison.Ordinal);
        Assert.Contains(file, text, StringComparison.Ordinal);
        AssertEndedQuietly(await program.CloseAsync());
    }

    /// <summary>Covers SYNTAX-082: loading the projects and opening the solution both say what is missing.</summary>
    [Fact]
    public async Task Load_WhenTheChosenSdkIsMissing_ShouldNameItAndWriteNothingButMessages()
    {
        // Arrange
        using BuildSolution solution = NewSolution();
        string file = Choose(solution, MissingVersion);
        using LanguageProgram program = new();

        // Act
        (EvaluationCompletion evaluated, EvaluationCompletion opened) = await LoadAsync(program, solution.SolutionPath);

        // Assert
        Assert.All([evaluated, opened], completion =>
        {
            string message = Assert.IsType<EvaluationCompletion.Failed>(completion).Message;
            Assert.Contains(MissingVersion, message, StringComparison.Ordinal);
            Assert.Contains(file, message, StringComparison.Ordinal);
        });
        AssertEndedQuietly(await program.CloseAsync());
    }

    /// <summary>
    /// Covers SYNTAX-082 for a file outside the solution's folder. Agents read the message too, and they are told no folder
    /// outside those they may use, so it says how to find the file without naming that folder.
    /// </summary>
    [Fact]
    public async Task Load_WhenAFileAboveTheSolutionChoosesAMissingSdk_ShouldSayWhereItIsWithoutTheFolder()
    {
        // Arrange
        using BuildSolution solution = NewSolution();
        Choose(solution, MissingVersion);
        string solutionPath = solution.WriteFile("Apps/Shop/Shop.slnx", "<Solution />");
        using LanguageProgram program = new();

        // Act
        (EvaluationCompletion evaluated, EvaluationCompletion opened) = await LoadAsync(program, solutionPath);

        // Assert
        Assert.All([evaluated, opened], completion =>
        {
            string message = Assert.IsType<EvaluationCompletion.Failed>(completion).Message;
            Assert.Contains(MissingVersion, message, StringComparison.Ordinal);
            Assert.Contains("global.json 2 folders above the solution's folder", message, StringComparison.Ordinal);
            Assert.DoesNotContain(Path.GetFileName(solution.Folder), message, StringComparison.Ordinal);
        });
        AssertEndedQuietly(await program.CloseAsync());
    }

    /// <summary>A <c>global.json</c> that chooses an installed SDK, which the second process finds and this one then uses.</summary>
    [Fact]
    public async Task EveryMode_WhenTheChosenSdkIsInstalled_ShouldUseIt()
    {
        // Arrange
        using BuildSolution solution = NewSolution();
        Choose(solution, InstalledVersion());
        using BuildProgram build = new();
        using LanguageProgram language = new();

        // Act
        BuildReport built = await build.BuildAsync(BuildProgram.RequestFor(solution));
        TestReport tests = await TestProgram.DiscoverAsync(solution.SolutionPath);
        (EvaluationCompletion evaluated, EvaluationCompletion opened) = await LoadAsync(language, solution.SolutionPath);

        // Assert
        Assert.Equal(("succeeded", 1U), (built.Response.Outcome, built.Response.SucceededCount));
        Assert.Equal("completed", tests.DiscoverResponse.Outcome);
        Assert.Equal((new EvaluationCompletion.Completed(), new EvaluationCompletion.Completed()), (evaluated, opened));
        AssertEndedQuietly(await build.CloseAndReadAsync());
        AssertEndedQuietly(await language.CloseAsync());
    }

    private static BuildSolution NewSolution()
    {
        BuildSolution solution = new("Shop.Core/Shop.Core.csproj");
        solution.WriteLibrary("Shop.Core", "public class Customer;");
        return solution;
    }

    // Returns the file that chooses the version.
    private static string Choose(BuildSolution solution, string version) =>
        solution.WriteFile("global.json", $$"""{ "sdk": { "version": "{{version}}", "rollForward": "disable" } }""");

    private static string InstalledVersion()
    {
        Assert.True(MSBuildRegistration.TryRegister(AppContext.BaseDirectory, out string? failure), failure);
        return Path.GetFileName(Path.TrimEndingDirectorySeparator(MSBuildRegistration.SdkFolder!));
    }

    // Asks for both at the same time, as the frontend does.
    private static async Task<(EvaluationCompletion Evaluated, EvaluationCompletion Opened)> LoadAsync(LanguageProgram program, string solutionPath)
    {
        string solutionFolder = Path.GetDirectoryName(solutionPath)!;
        Assert.IsType<HostReadyNotification>(await program.ReceiveAsync());
        program.Send(new EvaluateProjectsRequest(HostProgram.RequestId, solutionFolder, [Path.Combine(solutionFolder, "Shop.Core", "Shop.Core.csproj")]));
        program.Send(new OpenWorkspaceRequest(HostProgram.RequestId + 1, solutionPath));
        EvaluationCompletion? evaluated = null;
        EvaluationCompletion? opened = null;
        while (evaluated is null || opened is null)
        {
            switch (await program.ReceiveAsync())
            {
                case EvaluateProjectsResponse response:
                    evaluated = response.Completion;
                    break;
                case OpenWorkspaceResponse response:
                    opened = response.Completion;
                    break;
            }
        }
        return (evaluated, opened);
    }

    private static void AssertEndedQuietly((int ExitCode, string[] Lines) end)
    {
        Assert.Empty(end.Lines);
        Assert.Equal(0, end.ExitCode);
    }
}
