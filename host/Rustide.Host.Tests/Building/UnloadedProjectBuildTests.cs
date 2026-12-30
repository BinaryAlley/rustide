using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Building;

/// <summary>
/// Tests for what building makes of projects that the user has unloaded (SECTX-048), written from the specification. <c>Shop.Web</c> needs <c>Shop.Core</c>, which
/// needs <c>Shop.Base</c>. The build runs in the host program, as in <see cref="BuildProgramTests"/>.
/// </summary>
public sealed class UnloadedProjectBuildTests : IDisposable
{
    private const string OwnTargetsProperty = "CustomAfterMicrosoftCommonTargets";

    private const string WebCode = "public class Page : Customer;";

    private const string ChangedWebCode = "public class Page : Customer { public int Position; }";

    private readonly BuildSolution _solution = new("Shop.Web/Shop.Web.csproj", "Shop.Core/Shop.Core.csproj", "Shop.Base/Shop.Base.csproj");

    public UnloadedProjectBuildTests()
    {
        _solution.WriteLibrary("Shop.Web", WebCode, references: ["Shop.Core"]);
        _solution.WriteLibrary("Shop.Core", "public class Customer : Thing;", references: ["Shop.Base"]);
        _solution.WriteLibrary("Shop.Base", "public class Thing;");
    }

    /// <summary>SECTX-048: the middle one of a chain is unloaded. Both ends are built, the changed one below it too, and the file of the middle one stays as it was.</summary>
    [Fact]
    public async Task Build_WhenTheMiddleOfAChainIsUnloadedAndWasBuilt_ShouldBuildBothEnds()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);
        byte[] left = await File.ReadAllBytesAsync(AssemblyOf("Shop.Core"), TestContext.Current.CancellationToken);
        _solution.WriteFile("Shop.Core/Code.cs", "this does not compile");
        _solution.WriteFile("Shop.Base/Code.cs", "public class Thing { public int Number; }");
        _solution.WriteFile("Shop.Web/Code.cs", ChangedWebCode);

        // Act
        BuildReport report = await BuildWithoutAsync("Shop.Core");

        // Assert
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 2, Failed: 0, UpToDate: 0, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
        Assert.Equal(2U, report.Started.ProjectCount);
        Assert.Equal(["Shop.Base.csproj", "Shop.Web.csproj"], NamesOf(report));
        Assert.Equal(left, await File.ReadAllBytesAsync(AssemblyOf("Shop.Core"), TestContext.Current.CancellationToken));
    }

    /// <summary>SECTX-048: without a file of the middle one the project that needs it fails with the errors of the compiler, and is not skipped. The one below is built.</summary>
    [Fact]
    public async Task Build_WhenTheMiddleOfAChainIsUnloadedAndWasNeverBuilt_ShouldFailOnlyWhatNeedsIt()
    {
        // Act
        BuildReport report = await BuildWithoutAsync("Shop.Core");

        // Assert
        Assert.Equal(("failed", 1U, 1U, 0U), (report.Response.Outcome, report.Response.SucceededCount, report.Response.FailedCount, report.Response.SkippedCount));
        Assert.Equal(new ProjectBuildOutcome.Failed(), report.FinishedOf("Shop.Web.csproj").Outcome);
        Assert.Equal(new ProjectBuildOutcome.Succeeded(), report.FinishedOf("Shop.Base.csproj").Outcome);
        (BuildOutput Output, BuildDiagnostic Diagnostic)[] errors = [.. report.Diagnostics.Where(reported => reported.Diagnostic.Severity == "error")];
        Assert.Contains(errors, error => error.Diagnostic.Code is "CS0006" or "CS0246");
        Assert.All(errors, error => Assert.StartsWith("CS", error.Diagnostic.Code, StringComparison.Ordinal));
        Assert.False(File.Exists(AssemblyOf("Shop.Core")), "the unloaded project was built");
    }

    /// <summary>
    /// SECTX-048: a solution can name targets of its own in the property that MSBuild offers for it, in a file for all projects, in a project, or in the environment. They
    /// run although a project is unloaded, and the build uses the file that is there.
    /// </summary>
    [Theory]
    [InlineData("Directory.Build.props")]
    [InlineData("the project file")]
    [InlineData("the environment")]
    public async Task Build_WhenTheSolutionHasTargetsOfItsOwn_ShouldRunThemBesideAnUnloadedProject(string place)
    {
        // Arrange
        string targets = _solution.WriteFile("own/Shop.targets", """
            <Project>
              <Target Name="RecordShopBuild" AfterTargets="Build"><Touch Files="$(MSBuildThisFileDirectory)$(MSBuildProjectName).txt" AlwaysCreate="true" /></Target>
            </Project>
            """);
        string property = $"<{OwnTargetsProperty}>{targets}</{OwnTargetsProperty}>";
        if (place == "Directory.Build.props")
        {
            _solution.WriteFile("Directory.Build.props", $"<Project><PropertyGroup>{property}</PropertyGroup></Project>");
        }
        else if (place == "the project file")
        {
            _solution.WriteLibrary("Shop.Web", WebCode, references: ["Shop.Core"], properties: property);
        }
        (string, string)[] variables = place == "the environment" ? [(OwnTargetsProperty, targets)] : [];
        using (BuildProgram first = new(variables))
        {
            await first.BuildAsync(BuildProgram.RequestFor(_solution));
        }
        bool hasRunBefore = File.Exists(RecordOf("Shop.Web"));
        Array.ForEach(Directory.GetFiles(_solution.PathOf("own"), "*.txt"), File.Delete);
        _solution.WriteFile("Shop.Web/Code.cs", ChangedWebCode);

        // Act
        using BuildProgram program = new(variables);
        BuildReport report = await program.BuildAsync(RequestWithout("Shop.Core"));

        // Assert
        Assert.True(hasRunBefore, "the targets run while everything is loaded");
        Assert.Equal(("succeeded", 0U), (report.Response.Outcome, report.Response.ErrorCount));
        Assert.True(File.Exists(RecordOf("Shop.Web")), "the solution's own targets did not run");
        Assert.False(File.Exists(RecordOf("Shop.Core")), "something was done with the unloaded project");
    }

    /// <summary>SECTX-048: it makes no difference that one of the two names its frameworks as a list, for which MSBuild builds a project once for each.</summary>
    [Theory]
    [InlineData("Shop.Web")]
    [InlineData("Shop.Core")]
    public async Task Build_WhenAProjectListsItsFrameworks_ShouldUseTheBuiltFileOfTheUnloadedOne(string listing)
    {
        // Arrange
        string referenced = listing == "Shop.Web" ? "Shop.Core" : "Shop.Base";
        _solution.WriteFile($"{listing}/{listing}.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFrameworks>{BuildSolution.TargetFramework}</TargetFrameworks></PropertyGroup>
              <ItemGroup><ProjectReference Include="..\{referenced}\{referenced}.csproj" /></ItemGroup>
            </Project>
            """);
        BuildReport before = await BuildProgram.BuildAsync(_solution);
        _solution.WriteFile("Shop.Core/Code.cs", "this does not compile");
        _solution.WriteFile("Shop.Web/Code.cs", ChangedWebCode);

        // Act
        BuildReport report = await BuildWithoutAsync("Shop.Core");

        // Assert
        Assert.Equal("succeeded", before.Response.Outcome);
        Assert.Equal(("succeeded", 0U, 0U), (report.Response.Outcome, report.Response.FailedCount, report.Response.SkippedCount));
        Assert.Equal(["Shop.Base.csproj", "Shop.Web.csproj"], NamesOf(report));
    }

    /// <summary>SECTX-048: nothing is done with an unloaded project, whatever the task is, so what its last build left stays there and can be used.</summary>
    [Theory]
    [InlineData(BuildTask.Rebuild)]
    [InlineData(BuildTask.Clean)]
    public async Task Build_WhenTheTaskDeletesFiles_ShouldKeepThoseOfTheUnloadedProject(string task)
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);

        // Act
        using BuildProgram program = new();
        BuildReport report = await program.BuildAsync(RequestWithout("Shop.Core") with { Task = task });

        // Assert
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 2, Failed: 0, UpToDate: 0, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
        Assert.True(File.Exists(AssemblyOf("Shop.Core")), "the file of the unloaded project was deleted");
        Assert.Equal(task == BuildTask.Rebuild, File.Exists(AssemblyOf("Shop.Web")));
    }

    /// <summary>SECTX-048 with BUILD-015: a chosen project is built without the unloaded one that it needs, which is not mentioned.</summary>
    [Fact]
    public async Task Build_WhenTheChosenProjectNeedsAnUnloadedOne_ShouldBuildItWithTheBuiltFile()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);
        _solution.WriteFile("Shop.Core/Code.cs", "this does not compile");
        _solution.WriteFile("Shop.Web/Code.cs", ChangedWebCode);

        // Act
        using BuildProgram program = new();
        BuildReport report = await program.BuildAsync(RequestWithout("Shop.Core") with { ProjectPaths = [_solution.PathOf("Shop.Web/Shop.Web.csproj")] });

        // Assert
        Assert.Equal(("succeeded", 0U, 0U), (report.Response.Outcome, report.Response.FailedCount, report.Response.SkippedCount));
        Assert.Equal(new ProjectBuildOutcome.Succeeded(), report.FinishedOf("Shop.Web.csproj").Outcome);
        Assert.DoesNotContain("Shop.Core.csproj", NamesOf(report));
    }

    /// <summary>SECTX-048: with every project unloaded there is nothing to build and nothing to count.</summary>
    [Fact]
    public async Task Build_WhenEveryProjectIsUnloaded_ShouldCountNothing()
    {
        // Act
        BuildReport report = await BuildWithoutAsync("Shop.Web", "Shop.Core", "Shop.Base");

        // Assert
        Assert.Empty(report.Finished);
        BuildSolutionResponse response = report.Response;
        Assert.Equal((0U, 0U, 0U, 0U, 0U), (response.SucceededCount, response.FailedCount, response.UpToDateCount, response.SkippedCount, response.ErrorCount));
    }

    /// <summary>SECTX-048 and SOLSTATE-014: paths that no project of the solution has are passed over, whatever they look like, and one that is named twice counts once.</summary>
    [Fact]
    public async Task Build_WhenUnloadedPathsAreNoProjectsOrNamedTwice_ShouldBuildAllTheOthers()
    {
        // Arrange
        await BuildProgram.BuildAsync(_solution);
        _solution.WriteFile("Shop.Web/Code.cs", ChangedWebCode);
        string core = _solution.PathOf("Shop.Core/Shop.Core.csproj");
        string[] hostile = ["", " ", "\0", "Shop.Web.csproj", "a|b<c>?*.csproj", "é𝄞\r\n;%3B$(Configuration).csproj", new string('a', 40_000), _solution.PathOf("Gone/Gone.csproj"), _solution.SolutionPath, _solution.Folder];

        // Act
        using BuildProgram program = new();
        BuildReport report = await program.BuildAsync(BuildProgram.RequestFor(_solution) with { UnloadedProjectPaths = [core, .. hostile, core] });

        // Assert
        Assert.Equal(new BuildCounts("succeeded", Succeeded: 1, Failed: 0, UpToDate: 1, Skipped: 0, Errors: 0, Warnings: 0), BuildCounts.Of(report));
        Assert.Equal(["Shop.Base.csproj", "Shop.Web.csproj"], NamesOf(report));
    }

    public void Dispose() => _solution.Dispose();

    /// <summary>Returns the names of the project files that the host said something of at their end, sorted.</summary>
    private static string[] NamesOf(BuildReport report) => [.. report.Finished.Select(finished => Path.GetFileName(finished.Project.Path)).Order(StringComparer.Ordinal)];

    private string AssemblyOf(string name) => _solution.PathOf($"{name}/bin/Debug/{BuildSolution.TargetFramework}/{name}.dll");

    private string RecordOf(string name) => _solution.PathOf($"own/{name}.txt");

    private BuildSolutionRequest RequestWithout(params string[] names) =>
        BuildProgram.RequestFor(_solution) with { UnloadedProjectPaths = [.. names.Select(name => _solution.PathOf($"{name}/{name}.csproj"))] };

    private async Task<BuildReport> BuildWithoutAsync(params string[] names)
    {
        using BuildProgram program = new();
        return await program.BuildAsync(RequestWithout(names));
    }
}
