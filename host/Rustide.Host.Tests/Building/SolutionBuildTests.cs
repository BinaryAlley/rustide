using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Building;

/// <summary>Tests for how <see cref="Rustide.Host.Building.SolutionBuild"/> ends MSBuild.</summary>
public sealed class SolutionBuildTests
{
    [Fact]
    public async Task RunAsync_WhenCancelledWhileAToolRuns_ShouldLetMSBuildEndItInsteadOfForce()
    {
        // Arrange: a project that has ended before, so that the build waits for the next one on another thread.
        using BuildSolution solution = new("Done/Done.csproj", "Endless/Endless.csproj");
        solution.WriteTasks("Done", """<Exec Command="echo done" />""");
        solution.WriteTasks("Endless", solution.WaitTask("id", "never"), "Done");
        using BuildProgram program = new();
        await program.ReceiveAsync();
        program.Send(BuildProgram.RequestFor(solution));
        await program.WaitForFileAsync(solution.PathOf("id"));

        // Act
        program.SendCancellation();
        BuildReport report = await program.FollowAsync([]);
        await program.CloseAsync();

        // Assert
        Assert.Equal("cancelled", report.Response.Outcome);
        Assert.DoesNotContain("by force", program.Diagnostics, StringComparison.Ordinal);
    }
}
