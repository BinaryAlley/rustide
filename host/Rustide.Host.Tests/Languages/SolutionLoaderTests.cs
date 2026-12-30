using Microsoft.CodeAnalysis;
using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests of <see cref="SolutionLoader"/> on solutions whose projects have different pairs and are loaded in parts: what is in the solution then, and what each
/// project refers to (BUILDCONFIG-024, BUILDCONFIG-026). Each project has a symbol that is named after the pair it was loaded in.
/// </summary>
public sealed class SolutionLoaderTests : IDisposable
{
    private static readonly string[] Pairs = ["Debug|Any CPU", "Release|Any CPU"];

    private SampleSolution? _solution;

    public void Dispose() => _solution?.Dispose();

    /// <summary>Each project is there once, in its own pair, and refers to the one that is there, not to the one that was loaded beside it in the other pair.</summary>
    [Fact]
    public async Task LoadAsync_WhenProjectsHaveDifferentPairs_ShouldHaveEachOnceAndReferToIt()
    {
        // Arrange
        WriteSolution(["Models", "App"], ProjectWith(), ProjectWith("""<ProjectReference Include="..\Models\Models.csproj" />"""), new PairMapping("App", "Debug|Any CPU", "Release", "x64"));

        // Act
        using Workspace workspace = await LoadAsync();

        // Assert
        Assert.Equal(["App: PAIR_Release_x64", "Models: PAIR_Debug_AnyCPU"], PairsOf(workspace));
        Project app = Assert.Single(workspace.CurrentSolution.Projects, project => project.Name == "App");
        Project models = Assert.Single(workspace.CurrentSolution.Projects, project => project.Name == "Models");
        Assert.Equal([models.Id], app.ProjectReferences.Select(reference => reference.ProjectId));
        Assert.DoesNotContain(app.MetadataReferences, reference => Path.GetFileName(reference.Display) == "Models.dll");
    }

    /// <summary>A project that is not in the solution has the pair of the same names, also when only a project with another pair needs it.</summary>
    [Fact]
    public async Task LoadAsync_WhenAMappedProjectNeedsOneOutsideTheSolution_ShouldLoadThatInThePairOfTheSameNames()
    {
        // Arrange
        WriteSolution(["App"], ProjectWith(), ProjectWith("""<ProjectReference Include="..\Models\Models.csproj" />"""), new PairMapping("App", "Debug|Any CPU", "Release", "x64"));

        // Act
        using Workspace workspace = await LoadAsync();

        // Assert
        Assert.Equal(["App: PAIR_Release_x64", "Models: PAIR_Debug_AnyCPU"], PairsOf(workspace));
    }

    /// <summary>
    /// Two projects that need each other only when each is taken in its own pair make a circle, with which Roslyn could not work: one of the two references is
    /// left out, and both projects are there.
    /// </summary>
    [Fact]
    public async Task LoadAsync_WhenThePairsMakeACircle_ShouldLeaveOutOneReference()
    {
        // Arrange
        WriteSolution(
            ["Models", "App"],
            ProjectWith("""<ProjectReference Include="..\App\App.csproj" Condition="'$(Configuration)' == 'Debug'" />"""),
            ProjectWith("""<ProjectReference Include="..\Models\Models.csproj" Condition="'$(Configuration)' == 'Release'" />"""),
            new PairMapping("App", "Debug|Any CPU", "Release", "x64"));

        // Act
        using Workspace workspace = await LoadAsync();

        // Assert
        Assert.Equal(["App: PAIR_Release_x64", "Models: PAIR_Debug_AnyCPU"], PairsOf(workspace));
        Assert.Single(workspace.CurrentSolution.Projects.SelectMany(project => project.ProjectReferences));
    }

    /// <summary>A project whose file is gone keeps none of the others from being loaded.</summary>
    [Fact]
    public async Task LoadAsync_WhenAProjectIsMissing_ShouldLoadTheOthersInTheirPairs()
    {
        // Arrange
        WriteSolution(["Models", "Gone", "App"], ProjectWith(), ProjectWith(), new PairMapping("App", "Debug|Any CPU", "Release", "x64"), new PairMapping("Gone", "Debug|Any CPU", "Release", "x64"));

        // Act
        using Workspace workspace = await LoadAsync();

        // Assert
        Assert.Equal(["App: PAIR_Release_x64", "Models: PAIR_Debug_AnyCPU"], PairsOf(workspace));
    }

    /// <summary>
    /// SECTX-048: an unloaded project is not there. What needs it gets its built file, or nothing where there is none, while the others are there as before.
    /// </summary>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task LoadAsync_WhenAProjectIsUnloaded_ShouldUseItsBuiltFile(bool isBuilt)
    {
        // Arrange
        WriteSolution(["Models", "App"], ProjectWith(), ProjectWith("""<ProjectReference Include="..\Models\Models.csproj" />"""));
        string modelsPath = _solution!.PathOf("Models/Models.csproj");
        if (isBuilt)
        {
            using Workspace complete = await LoadAsync();
            Project models = Assert.Single(complete.CurrentSolution.Projects, project => project.Name == "Models");
            string builtPath = models.OutputRefFilePath ?? models.OutputFilePath!;
            Directory.CreateDirectory(Path.GetDirectoryName(builtPath)!);
            File.Copy(typeof(SolutionLoaderTests).Assembly.Location, builtPath);
        }

        // Act
        using Workspace workspace = await LoadAsync(modelsPath);

        // Assert
        Project app = Assert.Single(workspace.CurrentSolution.Projects);
        Assert.Equal("App", app.Name);
        Assert.Empty(app.ProjectReferences);
        Assert.Equal(isBuilt, app.MetadataReferences.Any(reference => Path.GetFileName(reference.Display) == "Models.dll"));
    }

    /// <summary>SECTX-048: an unloaded project that nobody needs is not there either, and with all of them unloaded there is an empty workspace.</summary>
    [Fact]
    public async Task LoadAsync_WhenAllProjectsAreUnloaded_ShouldLoadNone()
    {
        // Arrange
        WriteSolution(["Models", "App"], ProjectWith(), ProjectWith());

        // Act
        using Workspace workspace = await LoadAsync(_solution!.PathOf("Models/Models.csproj"), _solution.PathOf("App/App.csproj"));

        // Assert
        Assert.Empty(workspace.CurrentSolution.Projects);
    }

    private static string ProjectWith(string item = "") => $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup>
            <TargetFramework>net{Environment.Version.Major}.0</TargetFramework>
            <DefineConstants>$(DefineConstants);PAIR_$(Configuration)_$(Platform)</DefineConstants>
          </PropertyGroup>
          <ItemGroup>{item}</ItemGroup>
        </Project>
        """;

    // Each project of the workspace with the symbol of the pair it was loaded in.
    private static string[] PairsOf(Workspace workspace) =>
    [
        .. workspace.CurrentSolution.Projects
            .Select(project => $"{project.Name}: {Assert.Single(project.ParseOptions!.PreprocessorSymbolNames, symbol => symbol.StartsWith("PAIR_", StringComparison.Ordinal))}")
            .Order(StringComparer.Ordinal),
    ];

    private void WriteSolution(string[] projects, string models, string app, params PairMapping[] mappings)
    {
        _solution = new SampleSolution(new Dictionary<string, string>
        {
            ["Mapped.slnx"] = MappedSolutionFile.TextOf("slnx", Pairs, projects, mappings),
            ["Models/Models.csproj"] = models,
            ["App/App.csproj"] = app,
        });
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
    }

    private Task<Workspace> LoadAsync(params string[] unloadedProjects) =>
        new SolutionLoader(_solution!.PathOf("Mapped.slnx"), null, null, unloadedProjects).LoadAsync(TestContext.Current.CancellationToken);
}
