using Rustide.Host.Building;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Building;

/// <summary>Tests for <see cref="BuildPlan"/>: which projects a build covers, in which configuration, and what they need.</summary>
public sealed class BuildPlanTests : IDisposable
{
    private const string PairsProperty = "CurrentSolutionConfigurationContents";

    private readonly BuildSolution _solution = new("App/App.csproj");

    [Fact]
    public void Read_WhenAProjectOutsideTheSolutionIsNeeded_ShouldCoverItInThePairOfTheOneThatNeedsIt()
    {
        // Arrange: App needs Core, which needs Base; only App is in the solution.
        _solution.WriteLibrary("App", "", references: ["Core"]);
        string corePath = _solution.WriteLibrary("Core", "", references: ["Base"]);
        string basePath = _solution.WriteLibrary("Base", "");

        // Act
        BuildPlan plan = Read("release", null);

        // Assert
        Assert.Equal([_solution.PathOf("App/App.csproj"), corePath, basePath], plan.Projects.Select(project => project.Path));
        Assert.All(plan.Projects, project => Assert.Equal(("Release", "AnyCPU", true), (project.Configuration, project.Platform, project.IsReadable)));
        Assert.Equal(["1", "2", ""], plan.Needs.Select(needs => string.Join(',', needs)));
        Assert.False(plan.GlobalPropertiesOf(plan.Projects[0]).ContainsKey(PairsProperty), "every reference gets the right pair by itself");
    }

    [Fact]
    public void Read_WhenAReferenceIsForOneTargetFrameworkOnly_ShouldFindIt()
    {
        // Arrange
        string corePath = _solution.WriteLibrary("Core", "");
        _solution.WriteFile("App/App.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFrameworks>{BuildSolution.TargetFramework};net10.0</TargetFrameworks></PropertyGroup>
              <ItemGroup Condition="'$(TargetFramework)' == 'net10.0'"><ProjectReference Include="..\Core\Core.csproj" /></ItemGroup>
            </Project>
            """);

        // Act
        BuildPlan plan = Read(null, null);

        // Assert
        Assert.Equal([1], plan.Needs[0]);
        Assert.Equal(corePath, plan.Projects[1].Path);
    }

    [Fact]
    public void Read_WhenTheSolutionMapsProjectsDifferently_ShouldListThePairsThatReferencesWouldGetWrong()
    {
        // Arrange: App needs Core and Left, which have other pairs than App, and Left and Unused take no part.
        _solution.WriteFile("Shop.slnx", """
            <Solution>
              <Configurations><BuildType Name="Debug" /><BuildType Name="Release" /><Platform Name="x64" /></Configurations>
              <Project Path="App/App.csproj"><Platform Project="x64" /></Project>
              <Project Path="Core/Core.csproj"><BuildType Solution="Release|*" Project="Shipping" /><Platform Project="x64" /></Project>
              <Project Path="Left/Left.csproj"><Platform Project="x86" /><Build Project="false" /></Project>
              <Project Path="Unused/Unused.csproj"><Build Project="false" /></Project>
            </Solution>
            """);
        _solution.WriteLibrary("App", "", references: ["Core", "Left"]);
        _solution.WriteLibrary("Core", "");
        _solution.WriteLibrary("Left", "");
        _solution.WriteLibrary("Unused", "");

        // Act
        BuildPlan plan = Read("Release", "x64");

        // Assert
        Assert.Equal(
            [("App.csproj", "Release", "x64"), ("Core.csproj", "Shipping", "x64"), ("Left.csproj", "Release", "x86")],
            plan.Projects.Select(project => (Path.GetFileName(project.Path), project.Configuration, project.Platform)));
        Assert.Equal(["Unused.csproj"], plan.ProjectsLeftOut.Select(project => Path.GetFileName(project.Path)));
        string pairs = plan.GlobalPropertiesOf(plan.Projects[0])[PairsProperty];
        Assert.Contains(">Shipping|x64<", pairs, StringComparison.Ordinal);
        Assert.Contains(">Release|x86<", pairs, StringComparison.Ordinal);
        Assert.DoesNotContain("App.csproj", pairs, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("Shipping", null)]
    [InlineData(null, "x64")]
    public void Read_WhenTheSolutionDoesNotHaveThePair_ShouldThrow(string? configuration, string? platform)
    {
        // Act
        void ReadPair() => Read(configuration, platform);

        // Assert
        InvalidDataException exception = Assert.Throws<InvalidDataException>(ReadPair);
        Assert.Contains((configuration ?? platform)!, exception.Message, StringComparison.Ordinal);
    }

    [Fact]
    public void Read_WhenAProjectCannotBeRead_ShouldCoverItAllTheSame()
    {
        // Arrange
        _solution.WriteFile("App/App.csproj", "<Project>");

        // Act
        BuildPlan plan = Read(null, null);

        // Assert
        Assert.False(Assert.Single(plan.Projects).IsReadable);
    }

    /// <summary>BUILD-015: the chosen project and what it needs, and nothing of the others. It takes no part itself.</summary>
    [Fact]
    public void ReadForProjects_WhenAProjectIsChosen_ShouldCoverItAndWhatItNeedsOnly()
    {
        // Arrange
        _solution.WriteFile("Shop.slnx", """
            <Solution>
              <Project Path="App/App.csproj"><BuildDependency Project="Tools/Tools.csproj" /><BuildDependency Project="Left/Left.csproj" /><Build Project="false" /></Project>
              <Project Path="Core/Core.csproj" /><Project Path="Tools/Tools.csproj" /><Project Path="Left/Left.csproj"><Build Project="false" /></Project>
              <Project Path="Other/Other.csproj" />
            </Solution>
            """);
        string appPath = _solution.WriteLibrary("App", "", references: ["Core"], properties: "<IsPackable>false</IsPackable>");
        string corePath = _solution.WriteLibrary("Core", "");
        string toolsPath = _solution.WriteLibrary("Tools", "");
        _solution.WriteLibrary("Left", "");
        _solution.WriteLibrary("Other", "");

        // Act
        BuildPlan plan = ReadForProjects(BuildTask.Build, appPath, appPath);

        // Assert
        Assert.Equal([(appPath, true, false), (corePath, false, true), (toolsPath, false, true)], plan.Projects.Select(project => (project.Path, project.IsChosen, project.IsPackable)));
        Assert.Equal([1, 2], plan.Needs[0].Order());
        Assert.Empty(plan.ProjectsLeftOut);
    }

    /// <summary>BUILD-015: cleaning a project cleans nothing that it needs.</summary>
    [Fact]
    public void ReadForProjects_WhenTheTaskIsToClean_ShouldCoverTheChosenProjectOnly()
    {
        // Arrange
        string appPath = _solution.WriteLibrary("App", "", references: ["Core"]);
        _solution.WriteLibrary("Core", "");

        // Act
        BuildPlan plan = ReadForProjects(BuildTask.Clean, appPath);

        // Assert
        Assert.Equal(appPath, Assert.Single(plan.Projects).Path);
        Assert.Empty(plan.Needs[0]);
    }

    /// <summary>BUILD-015: a path that names no project of the solution, or a shared project, is refused with the reason.</summary>
    [Theory]
    [InlineData("Missing/Missing.csproj", "no project")]
    [InlineData("Shared/Shared.shproj", "shared project")]
    public void ReadForProjects_WhenTheProjectCannotBeBuiltByItself_ShouldThrow(string relativePath, string expected)
    {
        // Arrange
        _solution.WriteFile("Shop.slnx", """<Solution><Project Path="App/App.csproj" /><Project Path="Shared/Shared.shproj" /></Solution>""");
        _solution.WriteLibrary("App", "");

        // Act
        void ReadProject() => ReadForProjects(BuildTask.Build, _solution.PathOf(relativePath));

        // Assert
        InvalidDataException exception = Assert.Throws<InvalidDataException>(ReadProject);
        Assert.Contains(expected, exception.Message, StringComparison.Ordinal);
        Assert.Contains(_solution.PathOf(relativePath), exception.Message, StringComparison.Ordinal);
    }

    /// <summary>SECTX-048: an unloaded project is in no list of the plan, whoever needs it, and those that need it are built all the same.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void Read_WhenAProjectIsUnloaded_ShouldOnlyNameItAsNeeded(bool isForRestoring)
    {
        // Arrange
        _solution.WriteFile("Shop.slnx", """<Solution><Project Path="App/App.csproj" /><Project Path="Core/Core.csproj" /><Project Path="Tools/Tools.csproj" /></Solution>""");
        string appPath = _solution.WriteLibrary("App", "", references: ["Core"]);
        string corePath = _solution.WriteLibrary("Core", "");
        string toolsPath = _solution.WriteLibrary("Tools", "");
        Assert.True(MSBuildRegistration.TryRegister(_solution.Folder, out string? failure), failure);

        // Act
        BuildPlan plan = isForRestoring
            ? BuildPlan.ReadForRestoring(_solution.SolutionPath, null, null, TestContext.Current.CancellationToken, [corePath, toolsPath])
            : BuildPlan.Read(_solution.SolutionPath, null, null, TestContext.Current.CancellationToken, [corePath, toolsPath]);

        // Assert
        Assert.Equal(appPath, Assert.Single(plan.Projects).Path);
        Assert.Empty(plan.Needs[0]);
        Assert.Empty(plan.ProjectsLeftOut);
        Assert.Equal([corePath], plan.NeededUnloadedProjects);
    }

    /// <summary>SECTX-058: an unloaded project cannot be built by itself, and the reason is given.</summary>
    [Fact]
    public void ReadForProjects_WhenTheProjectIsUnloaded_ShouldThrow()
    {
        // Arrange
        _solution.WriteFile("Shop.slnx", """<Solution><Project Path="App/App.csproj" /></Solution>""");
        string appPath = _solution.WriteLibrary("App", "");
        Assert.True(MSBuildRegistration.TryRegister(_solution.Folder, out string? failure), failure);
        BuildSolutionRequest request = BuildProgram.RequestFor(_solution) with { UnloadedProjectPaths = [appPath] };

        // Act
        void ReadProject() => BuildPlan.ReadForProjects(request, [appPath], TestContext.Current.CancellationToken);

        // Assert
        Assert.Contains("unloaded", Assert.Throws<InvalidDataException>(ReadProject).Message, StringComparison.Ordinal);
    }

    public void Dispose() => _solution.Dispose();

    private BuildPlan ReadForProjects(string task, params string[] projectPaths)
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.Folder, out string? failure), failure);
        BuildSolutionRequest request = BuildProgram.RequestFor(_solution) with { Task = task };
        return BuildPlan.ReadForProjects(request, projectPaths, TestContext.Current.CancellationToken);
    }

    private BuildPlan Read(string? configuration, string? platform)
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.Folder, out string? failure), failure);
        return BuildPlan.Read(_solution.SolutionPath, configuration, platform, TestContext.Current.CancellationToken);
    }
}
