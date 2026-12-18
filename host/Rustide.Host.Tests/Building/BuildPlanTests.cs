using Rustide.Host.Building;
using Rustide.Host.Evaluation;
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

    public void Dispose() => _solution.Dispose();

    private BuildPlan Read(string? configuration, string? platform)
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.Folder, out string? failure), failure);
        return BuildPlan.Read(_solution.SolutionPath, configuration, platform, TestContext.Current.CancellationToken);
    }
}
