using System.Diagnostics;
using System.Globalization;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Testing;

/// <summary>
/// Tests for what the host program does in its test mode when its input ends while tests run, which is what happens when
/// the frontend ends or gives the host up (TESTEXP-039 and TESTEXP-120), run as the frontend runs it, with the test
/// platform of the .NET SDK and a small built solution.
/// </summary>
public sealed class ClosedInputTests(TestedSolution solution) : IClassFixture<TestedSolution>
{
    /// <summary>
    /// TESTEXP-039 and TESTEXP-120: when the input ends before the request is answered, the work is ended first, with every
    /// program it started, and then the host ends, so that no process of a run stays behind when Rustide exits.
    /// </summary>
    [Fact]
    public async Task Run_WhenTheInputEndsWhileATestRuns_ShouldEndTheTestProgramAndThenItself()
    {
        // Arrange
        File.Delete(solution.SlowTestIdPath);
        using TestProgram program = new();
        await program.ReceiveAsync();
        TestProjectSelection slow = new(solution.ProjectPath("Shop.Slow"), TargetFramework: null, TestIdentifiers: null);
        program.Send(new RunTestsRequest(TestProgram.RequestId, solution.SolutionPath, Configuration: null, Platform: null, [slow]));
        await program.WaitForFileAsync(solution.SlowTestIdPath);
        int testProgramId = int.Parse(File.ReadAllText(solution.SlowTestIdPath), CultureInfo.InvariantCulture);

        // Act
        (int exitCode, _) = await program.CloseAsync();

        // Assert
        Assert.Equal(0, exitCode);
        Assert.True(HasEnded(testProgramId), "the test program still runs");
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
