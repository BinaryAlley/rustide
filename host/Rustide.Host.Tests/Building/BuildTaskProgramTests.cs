using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Building;

/// <summary>
/// Tests for what the host program's build mode does besides building the whole solution: rebuilding, cleaning and packing, and all that with some projects only.
/// They run it as <see cref="BuildProgramTests"/> do.
/// </summary>
public sealed class BuildTaskProgramTests : IDisposable
{
    private readonly BuildSolution _solution = new("Shop.Web/Shop.Web.csproj", "Shop.Core/Shop.Core.csproj", "Shop.Tools/Shop.Tools.csproj");

    public BuildTaskProgramTests()
    {
        _solution.WriteLibrary("Shop.Web", "public class Page : Customer;", references: ["Shop.Core"]);
        _solution.WriteLibrary("Shop.Core", "public class Customer;");
        _solution.WriteLibrary("Shop.Tools", "public class Tool;");
    }

    /// <summary>BUILD-013: everything is built from scratch, although nothing had changed, and in the order of the references.</summary>
    [Fact]
    public async Task Rebuild_WhenEverythingIsUpToDate_ShouldBuildAllAgain()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);
        string left = _solution.WriteFile($"{OutputFolderOf("Shop.Core")}/notes.txt", "mine");

        // Act
        BuildReport report = await BuildProgram.RunAsync(_solution, BuildTask.Rebuild);

        // Assert
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 3, Failed: 0, UpToDate: 0, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
        Assert.All(report.Finished, finished => Assert.True(finished.IsCompiled, $"{finished.Project.Path} was not compiled"));
        Assert.True(HasAssembly("Shop.Web") && HasAssembly("Shop.Core") && HasAssembly("Shop.Tools"), "an assembly is missing");
        Assert.True(File.Exists(left), "cleaning deleted a file that no build made");
    }

    /// <summary>BUILD-015: only the chosen project is built from scratch, and nothing is said of the one that has nothing to do with it.</summary>
    [Fact]
    public async Task Rebuild_WhenOneProjectIsChosen_ShouldBuildWhatItNeedsOnlyWhereItIsOutOfDate()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);

        // Act
        BuildReport report = await BuildProgram.RunAsync(_solution, BuildTask.Rebuild, "Shop.Web");

        // Assert
        Assert.Equal(2U, report.Started.ProjectCount);
        Assert.Equal(["Shop.Core.csproj", "Shop.Web.csproj"], report.Finished.Select(finished => Path.GetFileName(finished.Project.Path)));
        Assert.Equal([new ProjectBuildOutcome.UpToDate(), new ProjectBuildOutcome.Succeeded()], report.Finished.Select(finished => finished.Outcome));
    }

    /// <summary>
    /// SECTX-048: an unloaded project is neither built nor counted, also when its code has changed. What needs it is built with the file that the last build left.
    /// </summary>
    [Fact]
    public async Task Build_WhenANeededProjectIsUnloadedAndWasBuilt_ShouldUseItsBuiltFile()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);
        _solution.WriteFile("Shop.Core/Code.cs", "this does not compile");
        _solution.WriteFile("Shop.Web/Code.cs", "public class Page : Customer { public int Number; }");

        // Act
        BuildReport report = await BuildWithoutCoreAsync();

        // Assert
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 1, Failed: 0, UpToDate: 1, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
        Assert.Equal(2U, report.Started.ProjectCount);
        Assert.DoesNotContain(report.Finished, finished => Path.GetFileName(finished.Project.Path) == "Shop.Core.csproj");
    }

    /// <summary>SECTX-048: where the unloaded project was never built, the compiler says that its file and the names in it are missing.</summary>
    [Fact]
    public async Task Build_WhenANeededProjectIsUnloadedAndWasNeverBuilt_ShouldFailWithTheErrorsOfTheCompiler()
    {
        // Act
        BuildReport report = await BuildWithoutCoreAsync();

        // Assert
        Assert.Equal(("failed", 1U, 1U, 0U), (report.Response.Outcome, report.Response.SucceededCount, report.Response.FailedCount, report.Response.SkippedCount));
        Assert.Contains(report.Diagnostics, reported => reported.Diagnostic.Code is "CS0006" or "CS0246");
        Assert.False(HasAssembly("Shop.Core"), "the unloaded project was built");
    }

    /// <summary>SECTX-048: with nothing changed, everything is up to date, although an unloaded project is needed.</summary>
    [Fact]
    public async Task Build_WhenNothingChangedBesideAnUnloadedProject_ShouldCompileNothing()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);

        // Act
        BuildReport report = await BuildWithoutCoreAsync();

        // Assert
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 0, Failed: 0, UpToDate: 2, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
    }

    /// <summary>BUILD-013: a project that cannot be cleaned has failed, and those that need it are skipped.</summary>
    [Fact]
    public async Task Rebuild_WhenAProjectCannotBeCleaned_ShouldFailItWithoutBuildingIt()
    {
        // Arrange
        string corePath = _solution.WriteFile("Shop.Core/Shop.Core.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>{BuildSolution.TargetFramework}</TargetFramework></PropertyGroup>
              <Target Name="Refuse" BeforeTargets="Clean"><Error Code="KEEP" Text="nothing is deleted here" /></Target>
            </Project>
            """);

        // Act
        BuildReport report = await BuildProgram.RunAsync(_solution, BuildTask.Rebuild);

        // Assert
        Assert.Equal(("failed", 1U, 1U, 1U), (report.Response.Outcome, report.Response.SucceededCount, report.Response.FailedCount, report.Response.SkippedCount));
        Assert.Equal(new ProjectBuildOutcome.Failed(), report.FinishedOf("Shop.Core.csproj").Outcome);
        Assert.Equal(new ProjectBuildOutcome.Skipped(new SkipReason.DependencyFailed(corePath)), report.FinishedOf("Shop.Web.csproj").Outcome);
        Assert.Null(Assert.Single(report.Diagnostics, reported => reported.Diagnostic.Code == "KEEP").Output.ProjectNumber);
        Assert.False(HasAssembly("Shop.Core"), "the project was built all the same");
    }

    /// <summary>BUILD-014: the assemblies go, and nothing is restored or built. Cleaning again counts as done too.</summary>
    [Fact]
    public async Task Clean_WhenTheSolutionWasBuilt_ShouldDeleteWhatTheBuildMade()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);

        // Act
        BuildReport first = await BuildProgram.RunAsync(_solution, BuildTask.Clean);
        BuildReport second = await BuildProgram.RunAsync(_solution, BuildTask.Clean);

        // Assert
        Assert.All([first, second], report => Assert.Equal(new BuildCounts("succeeded", Succeeded: 3, Failed: 0, UpToDate: 0, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report)));
        Assert.All(first.Finished, finished => Assert.False(finished.IsCompiled, $"{finished.Project.Path} was compiled"));
        Assert.DoesNotContain(first.Outputs, output => output.Text.Contains("restore", StringComparison.OrdinalIgnoreCase));
        Assert.False(HasAssembly("Shop.Web") || HasAssembly("Shop.Core") || HasAssembly("Shop.Tools"), "an assembly was left");
    }

    /// <summary>BUILD-015: cleaning one project leaves the ones it needs as they are.</summary>
    [Fact]
    public async Task Clean_WhenOneProjectIsChosen_ShouldLeaveTheOthersAlone()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);

        // Act
        BuildReport report = await BuildProgram.RunAsync(_solution, BuildTask.Clean, "Shop.Web");

        // Assert
        Assert.Equal("Shop.Web.csproj", Path.GetFileName(Assert.Single(report.Finished).Project.Path));
        Assert.Equal((false, true, true), (HasAssembly("Shop.Web"), HasAssembly("Shop.Core"), HasAssembly("Shop.Tools")));
    }

    /// <summary>BUILD-015: a project is built with those it needs, and the others are not mentioned.</summary>
    [Fact]
    public async Task Build_WhenOneProjectIsChosen_ShouldBuildItWithWhatItNeeds()
    {
        // Act
        BuildReport report = await BuildProgram.RunAsync(_solution, BuildTask.Build, "Shop.Web");

        // Assert
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 2, Failed: 0, UpToDate: 0, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
        Assert.Equal((true, true, false), (HasAssembly("Shop.Web"), HasAssembly("Shop.Core"), HasAssembly("Shop.Tools")));
    }

    /// <summary>BUILD-015: a project that the solution does not have is refused before anything starts.</summary>
    [Fact]
    public async Task Build_WhenTheChosenProjectIsNotInTheSolution_ShouldFailAndNameIt()
    {
        // Act
        BuildReport report = await BuildProgram.RunAsync(_solution, BuildTask.Build, "Elsewhere");

        // Assert
        Assert.Equal("failed", report.Response.Outcome);
        Assert.Empty(report.Finished);
        Assert.Contains("Elsewhere.csproj", Assert.Single(report.Diagnostics).Diagnostic.Text, StringComparison.Ordinal);
    }

    /// <summary>BUILD-019: the chosen project becomes a package, those it needs are only built.</summary>
    [Fact]
    public async Task Pack_WhenAProjectIsChosen_ShouldMakeItsPackageOnly()
    {
        // Act
        BuildReport report = await BuildProgram.RunAsync(_solution, BuildTask.Pack, "Shop.Web");

        // Assert
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 2, Failed: 0, UpToDate: 0, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
        Assert.Equal("Shop.Web.1.0.0.nupkg", Path.GetFileName(Assert.Single(Packages())));
    }

    /// <summary>BUILD-019: a project of which no package can be made is built, and a warning says that there is no package.</summary>
    [Fact]
    public async Task Pack_WhenTheProjectIsNotPackable_ShouldWarnThatThereIsNoPackage()
    {
        // Arrange
        _solution.WriteLibrary("Shop.Tools", "public class Tool;", properties: "<IsPackable>false</IsPackable>");

        // Act
        BuildReport report = await BuildProgram.RunAsync(_solution, BuildTask.Pack, "Shop.Tools");

        // Assert
        (BuildOutput output, BuildDiagnostic warning) = Assert.Single(report.Diagnostics);
        Assert.Equal(("warning", report.FinishedOf("Shop.Tools.csproj").Project.Number), (warning.Severity, output.ProjectNumber));
        Assert.Contains("IsPackable", warning.Text, StringComparison.Ordinal);
        Assert.Equal(("succeeded", 1U, 1U), (report.Response.Outcome, report.Response.SucceededCount, report.Response.WarningCount));
        Assert.Empty(Packages());
    }

    public void Dispose() => _solution.Dispose();

    private static string OutputFolderOf(string name) => $"{name}/bin/Debug/{BuildSolution.TargetFramework}";

    private bool HasAssembly(string name) => File.Exists(_solution.PathOf($"{OutputFolderOf(name)}/{name}.dll"));

    private async Task<BuildReport> BuildWithoutCoreAsync()
    {
        using BuildProgram program = new();
        return await program.BuildAsync(BuildProgram.RequestFor(_solution) with { UnloadedProjectPaths = [_solution.PathOf("Shop.Core/Shop.Core.csproj")] });
    }

    private string[] Packages() => Directory.GetFiles(_solution.Folder, "*.nupkg", SearchOption.AllDirectories);
}
