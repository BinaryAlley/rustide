using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// End-to-end tests of <see cref="LanguageWorkspace.OpenSolutionAsync"/> and <see cref="LanguageWorkspace.CloseSolution"/>:
/// a real solution, loaded with the MSBuild of the .NET SDK the host locates, as the evaluation tests locate it.
/// </summary>
public sealed class LanguageWorkspaceSolutionTests : IDisposable
{
    private readonly SampleSolution _solution = new();
    private readonly LanguageWorkspace _workspace = new();

    public LanguageWorkspaceSolutionTests()
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
    }

    public void Dispose()
    {
        _workspace.Dispose();
        _solution.Dispose();
    }

    [Fact]
    public async Task OpenSolutionAsync_WhenATypeOfAReferencedProjectIsUsed_ShouldClassifyTheUseByItsKind()
    {
        // Act
        EvaluationCompletion completion = await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(completion);
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, SampleSolution.UseDocumentText);
        Assert.Equal("type.class", await ClassificationOfShelfAsync(1));
        Assert.Equal("namespace", await ClassificationOfAsync(1, "using Models;", "Models"));
    }

    [Fact]
    public async Task OpenSolutionAsync_WhenADocumentWasOpenedBefore_ShouldKeepTheFrontendTextInItsProject()
    {
        // Arrange: as a loose file, the document cannot see the other project's class.
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, SampleSolution.UseDocumentText);
        Assert.Null(await ClassificationOfShelfAsync(1));

        // Act
        EvaluationCompletion completion = await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(completion);
        Assert.Equal("type.class", await ClassificationOfShelfAsync(1));
    }

    [Fact]
    public async Task OpenSolutionAsync_WhenTheDocumentChangesAfterTheLoad_ShouldClassifyTheNewVersionInItsProject()
    {
        // Arrange
        Assert.IsType<EvaluationCompletion.Completed>(await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken));
        const string Before = "using Models;\n\nnamespace App;\n\ninternal sealed class Use;\n";
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, Before);
        uint end = (uint)Before.Length;

        // Act
        bool changed = _workspace.ChangeDocument(_solution.UseDocumentPath, 2, [new DocumentChange(end, end, "internal sealed class Other(Shelf shelf);\n")]);

        // Assert
        Assert.True(changed);
        string after = Before + "internal sealed class Other(Shelf shelf);\n";
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(_solution.UseDocumentPath, 2, 0, (uint)after.Length, true, true, TestContext.Current.CancellationToken);
        Assert.Equal("type.class", ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(outcome), after, "(Shelf shelf)", "Shelf"));
    }

    [Fact]
    public async Task CloseSolution_WhenADocumentIsOpen_ShouldTurnItIntoALooseFile()
    {
        // Arrange
        Assert.IsType<EvaluationCompletion.Completed>(await _workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken));
        _workspace.OpenDocument(_solution.UseDocumentPath, 1, SampleSolution.UseDocumentText);
        Assert.Equal("type.class", await ClassificationOfShelfAsync(1));

        // Act
        _workspace.CloseSolution();

        // Assert
        Assert.Null(await ClassificationOfShelfAsync(1));
        Assert.Equal("type.class", await ClassificationOfAsync(1, "internal sealed class Use", "Use"));
    }

    [Fact]
    public async Task OpenSolutionAsync_WhenTheSolutionFileIsMissing_ShouldReturnFailed()
    {
        // Act
        EvaluationCompletion completion = await _workspace.OpenSolutionAsync(_solution.PathOf("Missing.slnx"), TestContext.Current.CancellationToken);

        // Assert
        EvaluationCompletion.Failed failed = Assert.IsType<EvaluationCompletion.Failed>(completion);
        Assert.False(string.IsNullOrWhiteSpace(failed.Message));
    }

    [Fact]
    public async Task OpenSolutionAsync_WhenCancelledBeforeItStarts_ShouldReturnCancelled()
    {
        // Arrange
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        EvaluationCompletion completion = await _workspace.OpenSolutionAsync(_solution.SolutionPath, cancellation.Token);

        // Assert
        Assert.IsType<EvaluationCompletion.Cancelled>(completion);
    }

    private Task<string?> ClassificationOfShelfAsync(ulong version) => ClassificationOfAsync(version, "public Shelf Stored", "Shelf");

    private async Task<string?> ClassificationOfAsync(ulong version, string context, string piece)
    {
        string text = SampleSolution.UseDocumentText;
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(_solution.UseDocumentPath, version, 0, (uint)text.Length, true, true, TestContext.Current.CancellationToken);
        return ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(outcome), text, context, piece);
    }
}
