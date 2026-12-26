using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// End-to-end tests of BUILDCONFIG-026: <see cref="LanguageWorkspace.OpenSolutionAsync"/> on a solution whose file gives its two projects different pairs. In
/// each project a type is another kind of type in each pair, so the kind that a use of it has says which symbols its project was loaded with:
/// <c>Models.Shelf</c>, used across the reference, and <c>App.Own</c>, used in its own project.
/// </summary>
public sealed class LanguageWorkspaceMappedPairTests : IDisposable
{
    private const string Text = "using Models;\n\nnamespace App;\n\ninternal sealed class Use(Shelf stored, Own kept);\n";

    private static readonly string[] Pairs = ["Debug|Any CPU", "Debug|x64", "Release|Any CPU", "Release|x64"];

    private readonly SampleSolution _solution;
    private readonly LanguageWorkspace _workspace = new();

    public LanguageWorkspaceMappedPairTests()
    {
        PairMapping[] mappings =
        [
            new("Models", "Debug|Any CPU", "Release", "x64"),
            new("App", "Debug|Any CPU", "Shipping", "x86"),
            new("Models", "Debug|x64", "Shipping", "x86", IsBuilt: false),
            new("App", "Debug|x64", "Debug", "AnyCPU"),
            new("Models", "Release|Any CPU", "Release", "x64"),
            new("App", "Release|Any CPU", "Debug", "AnyCPU"),
            new("Models", "Release|x64", "Debug", "AnyCPU"),
            new("App", "Release|x64", "Release", "x64"),
        ];
        _solution = new SampleSolution(new Dictionary<string, string>
        {
            ["Mapped.sln"] = MappedSolutionFile.TextOf("sln", Pairs, ["Models", "App"], mappings),
            ["Mapped.slnx"] = MappedSolutionFile.TextOf("slnx", Pairs, ["Models", "App"], mappings),
            ["Models/Models.csproj"] = ProjectWith(""),
            ["Models/Shelf.cs"] = TypeOfEachPair("Models", "public", "Shelf"),
            ["App/App.csproj"] = ProjectWith("""<ItemGroup><ProjectReference Include="..\Models\Models.csproj" /></ItemGroup>"""),
            ["App/Own.cs"] = TypeOfEachPair("App", "internal", "Own"),
        });
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
    }

    public void Dispose()
    {
        _workspace.Dispose();
        _solution.Dispose();
    }

    /// <summary>
    /// Covers BUILDCONFIG-026 and BUILDCONFIG-024: each project has the symbols of its own pair, also one that is not built in the pair of the solution, and a
    /// type of the one is known in the other whatever pairs the two have. Without a pair, the solution's default counts (BUILDCONFIG-020).
    /// </summary>
    [Theory]
    [InlineData("sln", "Release", "x64", "type.class", "type.struct")]
    [InlineData("slnx", "Release", "x64", "type.class", "type.struct")]
    [InlineData("sln", "Release", "Any CPU", "type.struct", "type.class")]
    [InlineData("slnx", "Release", "Any CPU", "type.struct", "type.class")]
    [InlineData("sln", "Debug", "x64", "type.enum", "type.class")]
    [InlineData("slnx", "Debug", "x64", "type.enum", "type.class")]
    [InlineData("sln", "debug", "any cpu", "type.struct", "type.enum")]
    [InlineData("slnx", "debug", "any cpu", "type.struct", "type.enum")]
    [InlineData("sln", null, null, "type.struct", "type.enum")]
    [InlineData("slnx", null, null, "type.struct", "type.enum")]
    public async Task OpenSolutionAsync_WhenProjectsHaveDifferentPairs_ShouldUseTheSymbolsOfEachProjectsOwn(
        string format, string? configuration, string? platform, string kindInModels, string kindInApp)
    {
        // Act
        EvaluationCompletion completion = await OpenAsync(format, configuration, platform);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(completion);
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, Text);
        Assert.Equal((kindInModels, kindInApp), await KindsAsync());
    }

    /// <summary>Covers BUILDCONFIG-026 and BUILDCONFIG-021: another pair of the solution gives both projects their symbols of that one, in documents that are open too.</summary>
    [Fact]
    public async Task OpenSolutionAsync_WhenAnotherPairIsChosen_ShouldUseWhatTheFileSaysForThatOne()
    {
        // Arrange
        await OpenAsync("slnx", "Release", "x64");
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, Text);

        // Act
        await OpenAsync("slnx", "Release", "Any CPU");

        // Assert
        Assert.Equal(("type.struct", "type.class"), await KindsAsync());
    }

    /// <summary>Covers BUILDCONFIG-024: a pair that the solution file does not have is one of which it says nothing, so the projects have the pair of the same names.</summary>
    [Theory]
    [InlineData("sln")]
    [InlineData("slnx")]
    public async Task OpenSolutionAsync_WhenTheSolutionLacksThePair_ShouldUseThePairOfTheSameNames(string format)
    {
        // Act
        EvaluationCompletion completion = await OpenAsync(format, "Shipping", "x86");

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(completion);
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, Text);
        Assert.Equal(("type.enum", "type.enum"), await KindsAsync());
    }

    // The symbol of a project is named after its pair, such as PAIR_Debug_AnyCPU.
    private static string ProjectWith(string items) => $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup>
            <TargetFramework>net{Environment.Version.Major}.0</TargetFramework>
            <DefineConstants>$(DefineConstants);PAIR_$(Configuration)_$(Platform)</DefineConstants>
          </PropertyGroup>
          {items}
        </Project>
        """;

    private static string TypeOfEachPair(string space, string access, string name) => $$"""
        namespace {{space}};

        #if PAIR_Debug_AnyCPU
        {{access}} class {{name}};
        #elif PAIR_Release_x64
        {{access}} struct {{name}};
        #elif PAIR_Shipping_x86
        {{access}} enum {{name}} { Plain }
        #else
        {{access}} interface {{name}};
        #endif
        """;

    private Task<EvaluationCompletion> OpenAsync(string format, string? configuration, string? platform) =>
        _workspace.OpenSolutionAsync(_solution.PathOf($"Mapped.{format}"), TestContext.Current.CancellationToken, configuration, platform);

    // Returns how the uses of Models.Shelf and of App.Own are classified: null for a type that is not known.
    private async Task<(string? Shelf, string? Own)> KindsAsync()
    {
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(_solution.UseDocumentPath, 1, 0, (uint)Text.Length, true, true, TestContext.Current.CancellationToken);
        IReadOnlyList<ClassifiedRange> ranges = ClassifiedText.RangesOf(outcome);
        return (ClassifiedText.ClassificationOf(ranges, Text, "Shelf stored", "Shelf"), ClassifiedText.ClassificationOf(ranges, Text, "Own kept", "Own"));
    }
}
