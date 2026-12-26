using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// End-to-end tests of what <see cref="LanguageWorkspace"/> knows of a solution whose packages were not restored yet
/// (RESTORE-013 in specs/packages/restore-on-open.md).
/// </summary>
public sealed class LanguageWorkspaceMissingPackagesTests : IDisposable
{
    /// <summary>Uses a type of .NET, one of its own project and one of the other project.</summary>
    private const string UseText = """
        using System;

        namespace Shop;

        public sealed class Use
        {
            public DateTime Bought;

            public Own Mine;

            public Customer Buyer;
        }

        public struct Own;
        """;

    private readonly PackageSolution _packages = new("Shop.Core", "Shop.Web");
    private readonly LanguageWorkspace _workspace = new();

    public LanguageWorkspaceMissingPackagesTests()
    {
        Assert.True(MSBuildRegistration.TryRegister(_packages.Solution.Folder, out string? failure), failure);
    }

    public void Dispose()
    {
        _workspace.Dispose();
        _packages.Dispose();
    }

    /// <summary>Covers RESTORE-013: the types of .NET, of the project and of a referenced project are known in a project whose package is missing.</summary>
    [Theory]
    [InlineData("a type of .NET", "public DateTime", "DateTime", "type.struct")]
    [InlineData("a type of the project", "public Own Mine", "Own", "type.struct")]
    [InlineData("a type of a referenced project", "public Customer", "Customer", "type.class")]
    public async Task ClassifyAsync_WhenPackagesAreMissing_ShouldKnowEverythingElse(string name, string context, string piece, string expected)
    {
        // Arrange
        _packages.WriteLibrary("Shop.Core");
        string project = _packages.WriteLibrary("Shop.Web");
        string text = await File.ReadAllTextAsync(project, TestContext.Current.CancellationToken);
        const string Reference = """<ItemGroup><ProjectReference Include="../Shop.Core/Shop.Core.csproj" /></ItemGroup></Project>""";
        _packages.Solution.WriteFile("Shop.Web/Shop.Web.csproj", text.Replace("</Project>", Reference, StringComparison.Ordinal));
        string document = _packages.Solution.WriteFile("Shop.Web/Use.cs", UseText);
        EvaluationCompletion completion = await _workspace.OpenSolutionAsync(_packages.Solution.SolutionPath, TestContext.Current.CancellationToken);
        _workspace.OpenDocument(document, 1, UseText);

        // Act
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(document, 1, 0, (uint)UseText.Length, true, true, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(completion);
        Assert.False(File.Exists(_packages.ResultOf("Shop.Web")), "the packages were restored");
        string? classification = ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(outcome), UseText, context, piece);
        Assert.True(expected == classification, $"{name} should be {expected}, not {classification}");
    }
}
