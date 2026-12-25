using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for the documents of <see cref="LanguageWorkspace"/>: the frontend's text, mirrored through
/// <see cref="LanguageWorkspace.OpenDocument"/>, <see cref="LanguageWorkspace.ChangeDocument"/> and
/// <see cref="LanguageWorkspace.CloseDocument"/>, and the versions and ranges <see cref="LanguageWorkspace.ClassifyAsync"/>
/// accepts (ADR 0003, decision 5).
/// </summary>
public sealed class LanguageWorkspaceDocumentTests : IDisposable
{
    private static readonly string DocumentPath = SampleCode.LoosePath;

    private readonly LanguageWorkspace _workspace = new();

    public void Dispose() => _workspace.Dispose();

    [Fact]
    public async Task ClassifyAsync_WhenTheDocumentIsOpen_ShouldClassifyTheFrontendText()
    {
        // Arrange
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);

        // Act
        ClassifyOutcome outcome = await ClassifyWholeAsync(1, SampleCode.ShelfAndUse);

        // Assert
        Assert.Equal("type.class", ClassificationOf(outcome, SampleCode.ShelfAndUse, "Shelf s;", "Shelf"));
    }

    [Fact]
    public async Task ClassifyAsync_WhenTextHasCharactersOutsideTheBasicPlane_ShouldCountOffsetsInUtf16CodeUnits()
    {
        // Arrange
        const string Text = "// é𝄞 𝄞𝄞\nclass Shelf;\nclass Use { Shelf s; }\n";
        _workspace.OpenDocument(DocumentPath, 1, Text);

        // Act
        ClassifyOutcome outcome = await ClassifyWholeAsync(1, Text);

        // Assert
        Assert.Equal("type.class", ClassificationOf(outcome, Text, "Shelf s;", "Shelf"));
        Assert.Equal("comment", ClassificationOf(outcome, Text, "// é𝄞 𝄞𝄞", "// é𝄞 𝄞𝄞"));
    }

    /// <summary>Covers DIAG-009: the other services go on working in a script.</summary>
    [Fact]
    public async Task ClassifyAsync_WhenTheDocumentIsAScript_ShouldClassifyItsNames()
    {
        // Arrange
        const string Text = "#r \"Sample.dll\"\nclass Shelf { }\nShelf stored = new Shelf();\nstored";
        string path = Path.ChangeExtension(DocumentPath, ".csx");
        _workspace.OpenDocument(path, 1, Text);

        // Act
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(path, 1, 0, (uint)Text.Length, true, true, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal("type.class", ClassificationOf(outcome, Text, "Shelf stored", "Shelf"));
    }

    [Fact]
    public async Task OpenDocument_WhenTheDocumentIsAlreadyOpen_ShouldReplaceItsTextAndVersion()
    {
        // Arrange
        const string Replacement = "class Crate;\nclass Use { Crate c; }\n";
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);

        // Act
        _workspace.OpenDocument(DocumentPath, 5, Replacement);

        // Assert
        ClassifyOutcome outcome = await ClassifyWholeAsync(5, Replacement);
        Assert.Equal("type.class", ClassificationOf(outcome, Replacement, "Crate c;", "Crate"));
        Assert.IsType<ClassifyOutcome.Cancelled>(await ClassifyWholeAsync(1, SampleCode.ShelfAndUse));
    }

    [Fact]
    public async Task ChangeDocument_WhenTheChangeFits_ShouldReturnTrueAndClassifyTheNewText()
    {
        // Arrange
        const string Before = "class Shelf;\nclass Use { Crate c; }\n";
        const string After = "class Crate;\nclass Use { Crate c; }\n";
        _workspace.OpenDocument(DocumentPath, 1, Before);

        // Act
        bool changed = _workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(6, 11, "Crate")]);

        // Assert
        Assert.True(changed);
        ClassifyOutcome outcome = await ClassifyWholeAsync(2, After);
        Assert.Equal("type.class", ClassificationOf(outcome, After, "Crate c;", "Crate"));
    }

    [Fact]
    public async Task ChangeDocument_WhenSeveralChangesMakeOneVersion_ShouldApplyEachAtItsPlaceInThePreviousText()
    {
        // Arrange: both ranges refer to the text before the change. The first change makes the text longer, so applying
        // the second one at its offset in the already changed text would cut `class` instead of replacing `Beta`.
        const string Before = "class Alpha;\nclass Beta { Gamma2 g; }\n";
        const string After = "class Gamma2;\nclass Beta /* é𝄞 */ { Gamma2 g; }\n";
        _workspace.OpenDocument(DocumentPath, 1, Before);
        DocumentChange[] changes =
        [
            new((uint)Before.IndexOf("Alpha", StringComparison.Ordinal), (uint)(Before.IndexOf("Alpha", StringComparison.Ordinal) + 5), "Gamma2"),
            new((uint)Before.IndexOf("Beta", StringComparison.Ordinal), (uint)(Before.IndexOf("Beta", StringComparison.Ordinal) + 4), "Beta /* é𝄞 */"),
        ];

        // Act
        bool changed = _workspace.ChangeDocument(DocumentPath, 2, changes);

        // Assert
        Assert.True(changed);
        ClassifyOutcome outcome = await ClassifyWholeAsync(2, After);
        Assert.Equal("type.class", ClassificationOf(outcome, After, "Gamma2 g;", "Gamma2"));
        Assert.Equal("comment", ClassificationOf(outcome, After, "/* é𝄞 */", "/* é𝄞 */"));
    }

    [Fact]
    public async Task ChangeDocument_WhenAChangeFollowsCharactersOutsideTheBasicPlane_ShouldCountItsRangeInUtf16CodeUnits()
    {
        // Arrange
        const string Before = "// 𝄞𝄞\nclass Shelf;\nclass Use { Crate c; }\n";
        const string After = "// 𝄞𝄞\nclass Crate;\nclass Use { Crate c; }\n";
        _workspace.OpenDocument(DocumentPath, 1, Before);
        uint start = (uint)Before.IndexOf("Shelf", StringComparison.Ordinal);

        // Act
        bool changed = _workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(start, start + 5, "Crate")]);

        // Assert
        Assert.True(changed);
        ClassifyOutcome outcome = await ClassifyWholeAsync(2, After);
        Assert.Equal("type.class", ClassificationOf(outcome, After, "Crate c;", "Crate"));
    }

    [Fact]
    public async Task ChangeDocument_WhenChangesFollowEachOtherOverVersions_ShouldApplyEachToTheTextBefore()
    {
        // Arrange
        const string Final = "class Crate;\nclass Use { Crate c; }\n";
        _workspace.OpenDocument(DocumentPath, 1, "");

        // Act
        bool first = _workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(0, 0, "class Use { Crate c; }\n")]);
        bool second = _workspace.ChangeDocument(DocumentPath, 3, [new DocumentChange(0, 0, "class Crate;\n")]);

        // Assert
        Assert.True(first);
        Assert.True(second);
        ClassifyOutcome outcome = await ClassifyWholeAsync(3, Final);
        Assert.Equal("type.class", ClassificationOf(outcome, Final, "Crate c;", "Crate"));
    }

    [Fact]
    public void ChangeDocument_WhenTheDocumentIsNotOpen_ShouldReturnFalse()
    {
        // Act
        bool changed = _workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(0, 0, "class A;")]);

        // Assert
        Assert.False(changed);
    }

    [Theory]
    [InlineData("end after the text", 0u, 1_000u)]
    [InlineData("start and end after the text", 1_000u, 1_001u)]
    [InlineData("start after end", 5u, 2u)]
    [InlineData("end one past the text", 0u, 37u)]
    public async Task ChangeDocument_WhenAChangeDoesNotFit_ShouldReturnFalseAndCloseTheDocument(string kind, uint start, uint end)
    {
        // Arrange: the text is 36 code units long.
        Assert.Equal(36, SampleCode.ShelfAndUse.Length);
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);

        // Act
        bool changed = _workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(start, end, "x")]);

        // Assert
        Assert.False(changed, kind);
        Assert.IsType<ClassifyOutcome.Cancelled>(await ClassifyWholeAsync(1, SampleCode.ShelfAndUse));
        Assert.IsType<ClassifyOutcome.Cancelled>(await _workspace.ClassifyAsync(DocumentPath, 2, 0, 0, true, true, TestContext.Current.CancellationToken));
    }

    [Fact]
    public async Task ChangeDocument_WhenALaterChangeOfTheSameVersionDoesNotFit_ShouldReturnFalseAndCloseTheDocument()
    {
        // Arrange
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);

        // Act
        bool changed = _workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(0, 5, "struct"), new DocumentChange(30, 1_000, "")]);

        // Assert
        Assert.False(changed);
        Assert.IsType<ClassifyOutcome.Cancelled>(await ClassifyWholeAsync(1, SampleCode.ShelfAndUse));
        Assert.IsType<ClassifyOutcome.Cancelled>(await _workspace.ClassifyAsync(DocumentPath, 2, 0, 0, true, true, TestContext.Current.CancellationToken));
    }

    [Fact]
    public async Task ChangeDocument_WhenTheChangeEndsAtTheEndOfTheText_ShouldReturnTrue()
    {
        // Arrange
        string after = SampleCode.ShelfAndUse + "class Crate;\n";
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);
        uint end = (uint)SampleCode.ShelfAndUse.Length;

        // Act
        bool changed = _workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(end, end, "class Crate;\n")]);

        // Assert
        Assert.True(changed);
        Assert.IsType<ClassifyOutcome.Classified>(await ClassifyWholeAsync(2, after));
    }

    [Fact]
    public async Task CloseDocument_WhenTheDocumentIsOpen_ShouldAnswerLaterRequestsAsCancelled()
    {
        // Arrange
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);

        // Act
        _workspace.CloseDocument(DocumentPath);

        // Assert
        Assert.IsType<ClassifyOutcome.Cancelled>(await ClassifyWholeAsync(1, SampleCode.ShelfAndUse));
        Assert.False(_workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(0, 0, "")]));
    }

    [Fact]
    public async Task OpenDocument_WhenTheDocumentWasClosed_ShouldTakeTheNewText()
    {
        // Arrange
        const string Reopened = "class Crate;\nclass Use { Crate c; }\n";
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);
        _workspace.CloseDocument(DocumentPath);

        // Act
        _workspace.OpenDocument(DocumentPath, 1, Reopened);

        // Assert
        ClassifyOutcome outcome = await ClassifyWholeAsync(1, Reopened);
        Assert.Equal("type.class", ClassificationOf(outcome, Reopened, "Crate c;", "Crate"));
    }

    [Fact]
    public async Task ClassifyAsync_WhenTheVersionIsOlderThanTheDocuments_ShouldReturnCancelled()
    {
        // Arrange
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);
        Assert.True(_workspace.ChangeDocument(DocumentPath, 2, [new DocumentChange(0, 0, "// ")]));

        // Act
        ClassifyOutcome outcome = await ClassifyWholeAsync(1, SampleCode.ShelfAndUse);

        // Assert
        Assert.IsType<ClassifyOutcome.Cancelled>(outcome);
    }

    [Theory]
    [InlineData(2UL)]
    [InlineData(ulong.MaxValue)]
    [InlineData(0UL)]
    public async Task ClassifyAsync_WhenTheVersionIsNotTheDocuments_ShouldReturnCancelled(ulong version)
    {
        // Arrange
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);

        // Act
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(DocumentPath, version, 0, 1, true, true, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<ClassifyOutcome.Cancelled>(outcome);
    }

    [Fact]
    public async Task ClassifyAsync_WhenTheDocumentIsNotOpen_ShouldReturnCancelled()
    {
        // Arrange
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);
        string otherPath = Path.Combine(Path.GetDirectoryName(DocumentPath)!, "Other.cs");

        // Act
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(otherPath, 1, 0, 1, true, true, TestContext.Current.CancellationToken);

        // Assert
        Assert.IsType<ClassifyOutcome.Cancelled>(outcome);
    }

    [Fact]
    public async Task ClassifyAsync_WhenTheRequestIsAlreadyCancelled_ShouldReturnCancelled()
    {
        // Arrange
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(DocumentPath, 1, 0, (uint)SampleCode.ShelfAndUse.Length, true, true, cancellation.Token);

        // Assert
        Assert.IsType<ClassifyOutcome.Cancelled>(outcome);
    }

    [Theory]
    [InlineData("end one past the text", 0u, 37u)]
    [InlineData("start and end after the text", 100u, 200u)]
    [InlineData("start after end", 10u, 5u)]
    [InlineData("largest offsets", uint.MaxValue, uint.MaxValue)]
    public async Task ClassifyAsync_WhenTheRangeDoesNotFitTheText_ShouldReturnFailed(string kind, uint start, uint end)
    {
        // Arrange: the text is 36 code units long.
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);

        // Act
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(DocumentPath, 1, start, end, true, true, TestContext.Current.CancellationToken);

        // Assert
        ClassifyOutcome.Failed failed = Assert.IsType<ClassifyOutcome.Failed>(outcome);
        Assert.False(string.IsNullOrWhiteSpace(failed.Message), kind);
    }

    [Theory]
    [InlineData(0u)]
    [InlineData(20u)]
    [InlineData(36u)]
    public async Task ClassifyAsync_WhenTheRangeIsEmpty_ShouldReturnNoRanges(uint offset)
    {
        // Arrange
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.ShelfAndUse);

        // Act
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(DocumentPath, 1, offset, offset, true, true, TestContext.Current.CancellationToken);

        // Assert
        Assert.Empty(ClassifiedText.RangesOf(outcome));
    }

    [Fact]
    public async Task ClassifyAsync_WhenTheRangeCutsThroughTokens_ShouldReturnOrderedRangesInsideIt()
    {
        // Arrange: the range starts inside `Shelf` of `Shelf sum` and ends inside `fruit` of `return fruit`.
        _workspace.OpenDocument(DocumentPath, 1, SampleCode.Orchard);
        uint start = (uint)ClassifiedText.OffsetOf(SampleCode.Orchard, "Shelf sum", "Shelf") + 2;
        uint end = (uint)ClassifiedText.OffsetOf(SampleCode.Orchard, "return fruit", "fruit") + 3;

        // Act
        ClassifyOutcome outcome = await _workspace.ClassifyAsync(DocumentPath, 1, start, end, true, true, TestContext.Current.CancellationToken);

        // Assert
        IReadOnlyList<ClassifiedRange> ranges = ClassifiedText.RangesOf(outcome);
        ClassifiedText.AssertWellFormed(ranges, start, end);
        Assert.Equal("variable.local", ClassifiedText.ClassificationOf(ranges, SampleCode.Orchard, "= shelf + _shelf", "shelf"));
        Assert.Equal("type.class", ClassifiedText.ClassificationAt(ranges, (int)start, 3));
        Assert.Equal("variable.parameter", ClassifiedText.ClassificationAt(ranges, (int)end - 3, 3));
    }

    private Task<ClassifyOutcome> ClassifyWholeAsync(ulong version, string text) =>
        _workspace.ClassifyAsync(DocumentPath, version, 0, (uint)text.Length, true, true, TestContext.Current.CancellationToken);

    private static string? ClassificationOf(ClassifyOutcome outcome, string text, string context, string piece) =>
        ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(outcome), text, context, piece);
}
