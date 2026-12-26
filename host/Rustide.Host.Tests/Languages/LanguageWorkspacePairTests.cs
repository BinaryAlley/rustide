using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// End-to-end tests of the configuration and platform in which <see cref="LanguageWorkspace.OpenSolutionAsync"/> loads the projects of a solution: a real
/// solution, one of whose projects defines a symbol only for the pair that it calls <c>Debug|AnyCPU</c>.
/// </summary>
public sealed class LanguageWorkspacePairTests : IDisposable
{
    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Models/Models.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>net{Environment.Version.Major}.0</TargetFramework>
              </PropertyGroup>
              <PropertyGroup Condition="'$(Configuration)|$(Platform)' == 'Debug|AnyCPU'">
                <DefineConstants>$(DefineConstants);SHELVES</DefineConstants>
              </PropertyGroup>
            </Project>
            """,
        ["Models/Shelf.cs"] = "namespace Models;\n\n#if SHELVES\npublic class Shelf;\n#endif\n",
    });
    private readonly LanguageWorkspace _workspace = new();

    public LanguageWorkspacePairTests()
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
    }

    public void Dispose()
    {
        _workspace.Dispose();
        _solution.Dispose();
    }

    /// <summary>Covers BUILDCONFIG-021: the solution's platform "Any CPU" is the one that projects call <c>AnyCPU</c>, so it brings the symbols that no pair brings.</summary>
    [Theory]
    [InlineData(null, null, true)]
    [InlineData("Debug", "Any CPU", true)]
    [InlineData("Debug", "any cpu", true)]
    [InlineData("Debug", "x64", false)]
    [InlineData("Release", "Any CPU", false)]
    public async Task OpenSolutionAsync_WhenThePairOfTheSolutionIsGiven_ShouldUseTheSymbolsOfThatPairInTheProjects(string? configuration, string? platform, bool isDefined)
    {
        // Act
        EvaluationCompletion completion = await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken, configuration, platform);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(completion);
        const string Text = SampleSolution.UseDocumentText;
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, Text);
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(_solution.UseDocumentPath, 1, 0, (uint)Text.Length, true, true, TestContext.Current.CancellationToken);
        string? classification = ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(outcome), Text, "public Shelf Stored", "Shelf");
        Assert.Equal(isDefined ? "type.class" : null, classification);
    }
}
