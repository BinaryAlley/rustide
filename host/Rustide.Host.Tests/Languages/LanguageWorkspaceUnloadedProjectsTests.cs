using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.CountReferencesAsync"/> while projects of the solution could not be loaded
/// (REFHINT-016 in specs/editor/reference-hints.md). <c>Shop.Core</c> is always fine, and <c>Shop.Web</c> is not.
/// </summary>
public sealed class LanguageWorkspaceUnloadedProjectsTests : IDisposable
{
    private const string CoreText = "public class Customer;\n";

    private const string Properties = $"<PropertyGroup><TargetFramework>{BuildSolution.TargetFramework}</TargetFramework></PropertyGroup>";

    private readonly LanguageWorkspace _workspace = new();
    private readonly List<BuildSolution> _solutions = [];

    public void Dispose()
    {
        _workspace.Dispose();
        _solutions.ForEach(solution => solution.Dispose());
    }

    /// <summary>Covers REFHINT-016: uses could lie in the project that is missing, so that nothing was found says nothing.</summary>
    [Theory]
    [InlineData("the file is not there", null)]
    [InlineData("the file is cut off", "<Project Sdk=\"Microsoft.NET.Sdk\"><Prop")]
    [InlineData("the SDK is not there", "<Project Sdk=\"No.Such.Sdk/1.0.0\"></Project>")]
    [InlineData("the framework is not there", "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net47</TargetFramework></PropertyGroup></Project>")]
    public async Task CountReferencesAsync_WhenAProjectCouldNotBeLoaded_ShouldFailAndNameTheProject(string name, string? project)
    {
        // Arrange
        BuildSolution solution = SolutionWith("Shop.Web/Shop.Web.csproj", project);
        await OpenAsync(solution);

        // Act
        CountReferencesOutcome outcome = await CountAsync(solution, 1);

        // Assert
        string message = Assert.IsType<CountReferencesOutcome.Failed>(outcome).Message;
        Assert.True(message.Contains("Shop.Web", StringComparison.Ordinal) && !message.Contains("Shop.Core", StringComparison.Ordinal), $"{name}: {message}");
        Assert.DoesNotContain(solution.Folder, message, StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>Covers REFHINT-016: what was found in the projects that were loaded is there, whatever is missing beside them.</summary>
    [Fact]
    public async Task CountReferencesAsync_WhenUsesWereFoundWithoutAProject_ShouldGiveTheirNumber()
    {
        // Arrange
        const string UsedText = CoreText + "public class Order { Customer _buyer; }\n";
        BuildSolution solution = SolutionWith("Shop.Web/Shop.Web.csproj", null);
        solution.WriteLibrary("Shop.Core", UsedText);
        await OpenAsync(solution);

        // Act
        CountReferencesOutcome outcome = await CountAsync(solution, 1, UsedText);

        // Assert
        Assert.Equal(new CountReferencesOutcome.Completed(1, false), outcome);
    }

    /// <summary>Covers REFHINT-016: these projects have no C# code that could use anything, or are only not restored.</summary>
    [Theory]
    [InlineData("another language", "Shop.Web/Shop.Web.sqlproj", "<Project></Project>")]
    [InlineData("no C# files", "Shop.Web/Shop.Web.csproj", $"<Project Sdk=\"Microsoft.NET.Sdk\">{Properties}<PropertyGroup><EnableDefaultCompileItems>false</EnableDefaultCompileItems><GenerateAssemblyInfo>false</GenerateAssemblyInfo><GenerateTargetFrameworkAttribute>false</GenerateTargetFrameworkAttribute></PropertyGroup></Project>")]
    [InlineData("not restored", "Shop.Web/Shop.Web.csproj", $"<Project Sdk=\"Microsoft.NET.Sdk\">{Properties}</Project>")]
    public async Task CountReferencesAsync_WhenNoCodeIsMissing_ShouldCount(string name, string path, string project)
    {
        // Arrange
        BuildSolution solution = SolutionWith(path, project);
        await OpenAsync(solution);

        // Act
        CountReferencesOutcome outcome = await CountAsync(solution, 1);

        // Assert
        Assert.True(new CountReferencesOutcome.Completed(0, false) == outcome, $"{name}: {outcome}");
    }

    /// <summary>Covers REFHINT-016: a solution that could not be loaded leaves every document alone, and so its number unknown.</summary>
    [Theory]
    [InlineData("the file is cut off", "<Solution><Proj")]
    [InlineData("the file is not there", null)]
    public async Task CountReferencesAsync_WhenTheSolutionCouldNotBeLoaded_ShouldFailUntilItIsClosed(string name, string? text)
    {
        // Arrange
        BuildSolution solution = SolutionWith("Shop.Web/Shop.Web.csproj", $"<Project Sdk=\"Microsoft.NET.Sdk\">{Properties}</Project>");
        if (text is null)
        {
            File.Delete(solution.SolutionPath);
        }
        else
        {
            solution.WriteFile("Shop.slnx", text);
        }
        EvaluationCompletion completion = await _workspace.OpenSolutionAsync(solution.SolutionPath, TestContext.Current.CancellationToken);

        // Act
        CountReferencesOutcome outcome = await CountAsync(solution, 1);

        // Assert
        Assert.IsType<EvaluationCompletion.Failed>(completion);
        Assert.True(outcome is CountReferencesOutcome.Failed, $"{name}: {outcome}");
        _workspace.CloseSolution();
        Assert.Equal(new CountReferencesOutcome.Completed(0, false), await CountAsync(solution, 2));
    }

    /// <summary>Covers REFHINT-016: once the project can be loaded, the solution is loaded again, and there is a number.</summary>
    [Fact]
    public async Task CountReferencesAsync_WhenALaterLoadHasTheProject_ShouldCount()
    {
        // Arrange
        BuildSolution solution = SolutionWith("Shop.Web/Shop.Web.csproj", null);
        await OpenAsync(solution);
        CountReferencesOutcome before = await CountAsync(solution, 1);
        solution.WriteLibrary("Shop.Web", "public class Page { Customer _buyer; }\n", ["Shop.Core"]);
        await OpenAsync(solution);

        // Act
        CountReferencesOutcome outcome = await CountAsync(solution, 2);

        // Assert
        Assert.IsType<CountReferencesOutcome.Failed>(before);
        Assert.Equal(new CountReferencesOutcome.Completed(1, false), outcome);
    }

    /// <summary>Covers SECTX-048 and REFHINT-016: the user took the project out of the session, so its uses are not missed.</summary>
    [Fact]
    public async Task CountReferencesAsync_WhenTheUserUnloadedAProject_ShouldCountTheOthers()
    {
        // Arrange
        BuildSolution solution = SolutionWith("Shop.Web/Shop.Web.csproj", null);
        solution.WriteLibrary("Shop.Web", "public class Page { Customer _buyer; }\n", ["Shop.Core"]);
        EvaluationCompletion completion = await _workspace.OpenSolutionAsync(
            solution.SolutionPath, TestContext.Current.CancellationToken, unloadedProjects: [solution.PathOf("Shop.Web/Shop.Web.csproj")]);

        // Act
        CountReferencesOutcome outcome = await CountAsync(solution, 1);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(completion);
        Assert.Equal(new CountReferencesOutcome.Completed(0, false), outcome);
    }

    /// <summary>Covers SECTX-058 and SOLSTATE-014: paths that no project has are passed over, and one that is named twice is left out all the same.</summary>
    [Fact]
    public async Task OpenSolutionAsync_WhenUnloadedPathsAreNoProjectsOrNamedTwice_ShouldLoadAllTheOthers()
    {
        // Arrange
        BuildSolution solution = SolutionWith("Shop.Web/Shop.Web.csproj", null);
        solution.WriteLibrary("Shop.Web", "public class Page { Customer _buyer; }\n", ["Shop.Core"]);
        string web = solution.PathOf("Shop.Web/Shop.Web.csproj");
        string[] hostile = ["", " ", "\0", "Shop.Core.csproj", "a|b<c>?*.csproj", "é𝄞\r\n.csproj", new string('a', 40_000), solution.PathOf("Gone/Gone.csproj"), solution.SolutionPath];

        // Act
        EvaluationCompletion withAll = await _workspace.OpenSolutionAsync(solution.SolutionPath, TestContext.Current.CancellationToken, unloadedProjects: hostile);
        CountReferencesOutcome all = await CountAsync(solution, 1);
        EvaluationCompletion without = await _workspace.OpenSolutionAsync(
            solution.SolutionPath, TestContext.Current.CancellationToken, unloadedProjects: [web, .. hostile, web]);
        CountReferencesOutcome others = await CountAsync(solution, 2);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(withAll);
        Assert.IsType<EvaluationCompletion.Completed>(without);
        Assert.Equal([new CountReferencesOutcome.Completed(1, false), new CountReferencesOutcome.Completed(0, false)], new[] { all, others });
    }

    private BuildSolution SolutionWith(string path, string? project)
    {
        BuildSolution solution = new("Shop.Core/Shop.Core.csproj", path);
        _solutions.Add(solution);
        Assert.True(MSBuildRegistration.TryRegister(solution.Folder, out string? failure), failure);
        solution.WriteLibrary("Shop.Core", CoreText);
        if (project is not null)
        {
            solution.WriteFile(path, project);
        }
        return solution;
    }

    private async Task OpenAsync(BuildSolution solution) =>
        Assert.IsType<EvaluationCompletion.Completed>(await _workspace.OpenSolutionAsync(solution.SolutionPath, TestContext.Current.CancellationToken));

    private Task<CountReferencesOutcome> CountAsync(BuildSolution solution, ulong version, string text = CoreText)
    {
        string path = solution.PathOf("Shop.Core/Code.cs");
        _workspace.OpenDocument(path, version, text);
        uint position = (uint)text.IndexOf("Customer", StringComparison.Ordinal);
        return _workspace.CountReferencesAsync(path, version, position, 99, TestContext.Current.CancellationToken);
    }
}
