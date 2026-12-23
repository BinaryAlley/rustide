using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Tests.Testing;

/// <summary>
/// Tests for a test that reports several results in one run, such as cases that are known only while it runs (the edge
/// case of that name in specs/test/test-explorer.md, with TESTEXP-125), run as the frontend runs the host program in its
/// test mode, with the test platform of the .NET SDK and a small built solution.
/// </summary>
public sealed class SeveralResultsTests(CasesSolution solution) : IClassFixture<CasesSolution>
{
    /// <summary>
    /// The edge case "A test that reports several results in one run" and TESTEXP-125: the test gets exactly one result,
    /// which is the worst of its cases, failed before skipped before passed, with the message of the case that failed.
    /// This fails: the result of the first case, which passed, is passed on as the test's result, and that another case
    /// failed is only written to the output, so a failing test is shown as passed.
    /// </summary>
    [Fact]
    public async Task Run_WhenATestReportsSeveralResults_ShouldReportTheWorstOfThemAsItsOneResult()
    {
        // Act
        TestReport report = await TestProgram.RunAsync(solution.SolutionPath, [new TestProjectSelection(solution.ProjectPath, TargetFramework: null, TestIdentifiers: null)]);

        // Assert
        DiscoveredTest test = Assert.Single(report.Tests);
        TestResult result = Assert.Single(report.Results);
        Assert.Equal(test.Identifier, result.TestIdentifier);
        Assert.Equal("failed", result.Outcome);
        Assert.Contains(CasesSolution.Failure, result.Message, StringComparison.Ordinal);
        Assert.Equal("completed", report.RunResponse.Outcome);
    }
}
