using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for the preparation of documents for completion (COMPLETION-181): <see cref="LanguageWorkspace.OpenDocument"/>
/// and <see cref="LanguageWorkspace.OpenSolutionAsync"/> start it in the background, and the requests, changes and
/// closings that come while it runs must behave as they do without it. How much sooner the first list comes is measured
/// by hand, not asserted (AGENTS.md rule 41).
/// </summary>
public sealed class LanguageWorkspaceWarmUpTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    private static readonly CompletionTrigger Invoked = new CompletionTrigger.Invoked();

    /// <summary>Covers COMPLETION-181.</summary>
    [Fact]
    public async Task OpenDocument_WhenAListIsAskedForWhileTheDocumentIsPrepared_ShouldOfferTheSameEntriesAsLaterLists()
    {
        // Arrange (COMPLETION-181): the request comes at once, while the preparation the opening started runs.
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        CompletionOutcome first = await CompleteAsync(opened.Version, opened.Position);
        CompletionOutcome later = await CompleteAsync(opened.Version, opened.Position);

        // Assert
        Assert.Equal(DisplayTextsOf(later), DisplayTextsOf(first));
        CompletionResults.EntryOf(first, "Bed", "class");
        Assert.True(CompletionResults.EntryOf(first, "StringBuilder", "class").IsFromUnimportedNamespace);
    }

    /// <summary>Covers COMPLETION-181.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenTheFirstListIsCommittedWhileTheDocumentIsPrepared_ShouldReplaceTheWordAtTheCaret()
    {
        // Arrange (COMPLETION-181): a workspace of its own, so the first preparation, which also loads Roslyn's
        // completion, runs while the list is made and committed. Roslyn gives the items it caches the span of the
        // latest list they were added to, in any workspace, so neither the preparation nor other tests may move them.
        using SampleSolution sample = new();
        using LanguageWorkspace workspace = new();
        Assert.True(MSBuildRegistration.TryRegister(sample.SolutionFolder, out string? failure), failure);
        Assert.IsType<EvaluationCompletion.Completed>(await workspace.OpenSolutionAsync(sample.SolutionPath, TestContext.Current.CancellationToken));
        (string text, uint position) = CompletionCode.WithoutCaret(CompletionCode.InBody("        StrBu$$"));
        workspace.OpenDocument(sample.UseDocumentPath, 1, text);

        // Act
        CompletionOutcome list = await workspace.CompleteAsync(sample.UseDocumentPath, 1, position, Invoked, TestContext.Current.CancellationToken);
        CompletionEntry builder = CompletionResults.EntryOf(list, "StringBuilder", "class");
        CompletionCommitOutcome outcome = await workspace.CommitCompletionAsync(sample.UseDocumentPath, 1, builder.Id, null, TestContext.Current.CancellationToken);

        // Assert
        CompletionCommitOutcome.Committed committed = Assert.IsType<CompletionCommitOutcome.Committed>(outcome);
        string edited = CompletionResults.Apply(text, committed.Edits);
        Assert.Contains("        StringBuilder\n", edited, StringComparison.Ordinal);
        Assert.DoesNotContain("StrBu\n", edited, StringComparison.Ordinal);
        Assert.Single(edited.Split('\n'), line => line == "using System.Text;");
    }

    /// <summary>Covers COMPLETION-181.</summary>
    [Fact]
    public async Task ChangeDocument_WhenTheDocumentChangesWhileItIsPrepared_ShouldOfferTheNamesOfTheNewText()
    {
        // Arrange (COMPLETION-181)
        OpenedText opened = solution.Open(CompletionCode.InBody("        $$"));
        const string Declaration = "int planted = 1;\n        ";

        // Act
        ulong changed = solution.Change(new DocumentChange(opened.Position, opened.Position, Declaration));
        CompletionOutcome outcome = await CompleteAsync(changed, opened.Position + (uint)Declaration.Length);

        // Assert
        CompletionResults.EntryOf(outcome, "planted", "localOrParameter");
        Assert.IsType<CompletionOutcome.Cancelled>(await CompleteAsync(opened.Version, opened.Position));
    }

    /// <summary>Covers COMPLETION-181.</summary>
    [Fact]
    public async Task OpenDocument_WhenTheDocumentIsReopenedWhileItIsPrepared_ShouldOfferTheNamesOfTheNewText()
    {
        // Arrange (COMPLETION-181)
        OpenedText replaced = solution.Open(CompletionCode.InBody("        int planted = 1;\n        $$"));

        // Act
        OpenedText reopened = solution.Open(CompletionCode.InBody("        int harvested = 1;\n        $$"));
        CompletionOutcome outcome = await CompleteAsync(reopened.Version, reopened.Position);

        // Assert
        CompletionResults.EntryOf(outcome, "harvested", "localOrParameter");
        Assert.Empty(CompletionResults.EntriesNamed(outcome, "planted"));
        Assert.IsType<CompletionOutcome.Cancelled>(await CompleteAsync(replaced.Version, replaced.Position));
    }

    /// <summary>Covers COMPLETION-181.</summary>
    [Fact]
    public async Task CloseDocument_WhenTheDocumentIsClosedWhileItIsPrepared_ShouldCancelItsRequestsUntilItIsOpenedAgain()
    {
        // Arrange (COMPLETION-181)
        OpenedText closed = solution.Open(CompletionCode.InBody("        $$"));

        // Act
        solution.Workspace.CloseDocument(solution.DocumentPath);
        CompletionOutcome whileClosed = await CompleteAsync(closed.Version, closed.Position);
        OpenedText reopened = solution.Open(CompletionCode.InBody("        $$"));
        CompletionOutcome afterReopening = await CompleteAsync(reopened.Version, reopened.Position);

        // Assert
        Assert.IsType<CompletionOutcome.Cancelled>(whileClosed);
        CompletionResults.EntryOf(afterReopening, "Bed", "class");
    }

    /// <summary>Covers COMPLETION-181.</summary>
    [Fact]
    public void Dispose_WhenADocumentIsBeingPrepared_ShouldNotThrow()
    {
        // Arrange (COMPLETION-181)
        LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.Orchard);

        // Act
        Exception? thrown = Record.Exception(workspace.Dispose);

        // Assert
        Assert.Null(thrown);
    }

    /// <summary>Covers COMPLETION-181.</summary>
    [Fact]
    public async Task OpenSolutionAsync_WhenADocumentWasOpenedBefore_ShouldOfferTheReferencedProjectsTypesWhileItIsPrepared()
    {
        // Arrange (COMPLETION-181): as a loose file, the document cannot see the other project's class.
        using SampleSolution sample = new();
        using LanguageWorkspace workspace = new();
        Assert.True(MSBuildRegistration.TryRegister(sample.SolutionFolder, out string? failure), failure);
        (string text, uint position) = CompletionCode.WithoutCaret("using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    void Tend()\n    {\n        $$\n    }\n}\n");
        workspace.OpenDocument(sample.UseDocumentPath, 1, text);
        Assert.Empty(CompletionResults.EntriesNamed(await workspace.CompleteAsync(sample.UseDocumentPath, 1, position, Invoked, TestContext.Current.CancellationToken), "Shelf"));

        // Act
        EvaluationCompletion completion = await workspace.OpenSolutionAsync(sample.SolutionPath, TestContext.Current.CancellationToken);
        CompletionOutcome outcome = await workspace.CompleteAsync(sample.UseDocumentPath, 1, position, Invoked, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<EvaluationCompletion.Completed>(completion);
        CompletionResults.EntryOf(outcome, "Shelf", "class");
    }

    /// <summary>Covers COMPLETION-181.</summary>
    [Fact]
    public async Task CloseSolution_WhenTheSolutionIsClosedWhileItsDocumentsArePrepared_ShouldCompleteThemAsLooseFiles()
    {
        // Arrange (COMPLETION-181)
        using SampleSolution sample = new();
        using LanguageWorkspace workspace = new();
        Assert.True(MSBuildRegistration.TryRegister(sample.SolutionFolder, out string? failure), failure);
        (string text, uint position) = CompletionCode.WithoutCaret("using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    void Tend()\n    {\n        $$\n    }\n}\n");
        Assert.IsType<EvaluationCompletion.Completed>(await workspace.OpenSolutionAsync(sample.SolutionPath, TestContext.Current.CancellationToken));
        workspace.OpenDocument(sample.UseDocumentPath, 1, text);

        // Act
        workspace.CloseSolution();
        CompletionOutcome outcome = await workspace.CompleteAsync(sample.UseDocumentPath, 1, position, Invoked, TestContext.Current.CancellationToken);

        // Assert
        CompletionResults.EntryOf(outcome, "Use", "class");
        Assert.Empty(CompletionResults.EntriesNamed(outcome, "Shelf"));
    }

    private static string[] DisplayTextsOf(CompletionOutcome outcome) =>
        [.. CompletionResults.Completed(outcome).Entries.Select(entry => $"{entry.Kind} {entry.DisplayText}").Order(StringComparer.Ordinal)];

    private Task<CompletionOutcome> CompleteAsync(ulong version, uint position) =>
        solution.Workspace.CompleteAsync(solution.DocumentPath, version, position, Invoked, TestContext.Current.CancellationToken);
}
