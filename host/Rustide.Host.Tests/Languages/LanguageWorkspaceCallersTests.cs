using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="LanguageWorkspace.FindCallersAsync"/> (REFHINT-033, REFHINT-034).</summary>
public sealed class LanguageWorkspaceCallersTests(ReferenceSolution solution) : IClassFixture<ReferenceSolution>
{
    private const string Scoop = "Models/Scoop.cs";

    private const string AppProject = "App/App.csproj";

    [Theory]
    [InlineData("a method, each caller once, with lambdas and types in types", "int Fill", "Fill", "App.Checks.ScoopChecks.Fills App.Checks.ScoopChecks.FillsLater App.Checks.ScoopChecks.Inner.Fills")]
    [InlineData("a method that calls it for a test is no test", "int Twice", "Twice", "App.Checks.ScoopChecks.Doubles")]
    [InlineData("a property that only its own type uses", "int Size", "Size", "")]
    [InlineData("a method that nothing uses", "void Rest", "Rest", "")]
    [InlineData("a type", "class Scoop", "Scoop", "")]
    public async Task FindCallersAsync_WhenAskedAboutAProject_ShouldReturnTheMethodsWithAnAttributeThatUseTheMemberThemselves(
        string description,
        string declaration,
        string name,
        string expected)
    {
        // Act
        FindCallersOutcome outcome = await solution.FindCallersAsync(Scoop, declaration, name, AppProject);

        // Assert
        FindCallersOutcome.Completed completed = Assert.IsType<FindCallersOutcome.Completed>(outcome);
        string found = string.Join(' ', completed.Callers.Select(caller => $"{caller.TypeName}.{caller.MethodName}").Order(StringComparer.Ordinal));
        Assert.True(expected == found, $"{description}: got {found}");
        Assert.All(completed.Callers, caller => Assert.Equal(solution.PathOf(AppProject), caller.ProjectPath, ignoreCase: true));
    }

    [Theory]
    [InlineData("no project")]
    [InlineData("a project without callers", "Many/Many.csproj")]
    public async Task FindCallersAsync_WhenTheCallersAreInOtherProjects_ShouldReturnNone(string description, params string[] projects)
    {
        // Act
        FindCallersOutcome outcome = await solution.FindCallersAsync(Scoop, "int Fill", "Fill", projects);

        // Assert
        Assert.True(outcome is FindCallersOutcome.Completed { Callers.Count: 0 }, $"{description}: got {outcome}");
    }

    [Fact]
    public async Task FindCallersAsync_WhenABodyWasEditedSince_ShouldFindTheNewCaller()
    {
        // Arrange
        const string path = "App/ScoopEdits.cs";
        string saved = await File.ReadAllTextAsync(solution.PathOf(path), TestContext.Current.CancellationToken);
        solution.Open(path, saved);
        FindCallersOutcome before = await solution.FindCallersAsync(Scoop, "void Rest", "Rest", AppProject);
        solution.Open(path, saved.Replace("Changes() { }", "Changes() { new Scoop(1).Rest(); }", StringComparison.Ordinal));

        // Act
        FindCallersOutcome after = await solution.FindCallersAsync(Scoop, "void Rest", "Rest", AppProject);
        solution.Open(path, saved);

        // Assert
        Assert.Empty(Assert.IsType<FindCallersOutcome.Completed>(before).Callers);
        Assert.Equal("Changes", Assert.Single(Assert.IsType<FindCallersOutcome.Completed>(after).Callers).MethodName);
    }

    [Fact]
    public async Task FindCallersAsync_WhenTheVersionOrThePositionIsWrong_ShouldAnswerAsCountingDoes()
    {
        // Arrange
        string text = await File.ReadAllTextAsync(solution.PathOf(Scoop), TestContext.Current.CancellationToken);
        ulong version = solution.Open(Scoop, text);
        string[] projects = [solution.PathOf(AppProject)];

        // Act
        FindCallersOutcome unknown = await solution.Workspace.FindCallersAsync(solution.PathOf(Scoop), ulong.MaxValue, 0, projects, TestContext.Current.CancellationToken);
        FindCallersOutcome outside = await solution.Workspace.FindCallersAsync(solution.PathOf(Scoop), version, uint.MaxValue, projects, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<FindCallersOutcome.Cancelled>(unknown);
        Assert.IsType<FindCallersOutcome.Failed>(outside);
    }
}
