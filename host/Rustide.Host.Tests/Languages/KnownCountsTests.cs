using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="KnownCounts"/>: what is still known of a counted name after edits (REFHINT-017).</summary>
public sealed class KnownCountsTests : IDisposable
{
    private const string ShelfText = "namespace Models;\n\npublic class Shelf\n{\n    public int Size { get; set; }\n    public void Fill() { }\n}\n";
    private const string UseText = "namespace Models;\n\npublic class Use\n{\n    int Read(Shelf shelf) { return shelf.Size; }\n}\n";
    private const uint Limit = 10;

    private readonly AdhocWorkspace _workspace = new();
    private readonly KnownCounts _counts = new();
    private readonly Solution _solution;
    private readonly DocumentId _shelfId;
    private readonly DocumentId _useId;

    public KnownCountsTests()
    {
        ProjectId projectId = ProjectId.CreateNewId();
        _shelfId = DocumentId.CreateNewId(projectId);
        _useId = DocumentId.CreateNewId(projectId);
        _solution = _workspace.CurrentSolution
            .AddProject(projectId, "Models", "Models", LanguageNames.CSharp)
            .AddDocument(_shelfId, "Shelf.cs", ShelfText, filePath: "Shelf.cs")
            .AddDocument(_useId, "Use.cs", UseText, filePath: "Use.cs");
    }

    private static CancellationToken Cancellation => TestContext.Current.CancellationToken;

    public void Dispose() => _workspace.Dispose();

    [Fact]
    public async Task FindAsync_WhenNothingChanged_ShouldKnowEverything()
    {
        // Arrange
        KnownCounts.CountedName name = await KeepSizeAsync(hasMore: false);

        // Act
        KnownCounts.KnownPart? known = await _counts.FindAsync(_solution, name, Cancellation);

        // Assert
        Assert.NotNull(known);
        Assert.Empty(known.Outdated);
        Assert.False(known.HasMore);
        Assert.Equal(3, known.CountByPath.Values.Sum());
    }

    [Fact]
    public async Task FindAsync_WhenABodyWasEdited_ShouldLeaveOutOnlyTheEditedDocument()
    {
        // Arrange
        KnownCounts.CountedName name = await KeepSizeAsync(hasMore: false);
        Solution edited = Edit(_solution, _useId, UseText.Replace("return shelf.Size;", "return shelf.Size + shelf.Size;", StringComparison.Ordinal));

        // Act
        KnownCounts.KnownPart? known = await _counts.FindAsync(edited, name, Cancellation);

        // Assert
        Assert.NotNull(known);
        Assert.Equal([_useId], known.Outdated.Select(document => document.Id));
        Assert.Equal(["Shelf.cs"], known.CountByPath.Keys);
    }

    [Theory]
    [InlineData("a member was added", "    int _more;\n    int Read(")]
    [InlineData("a signature was changed", "    long Read(")]
    public async Task FindAsync_WhenADeclarationWasEdited_ShouldKnowNothing(string testCase, string replacement)
    {
        // Arrange
        KnownCounts.CountedName name = await KeepSizeAsync(hasMore: false);
        Solution edited = Edit(_solution, _useId, UseText.Replace("    int Read(", replacement, StringComparison.Ordinal));

        // Act
        KnownCounts.KnownPart? known = await _counts.FindAsync(edited, name, Cancellation);

        // Assert
        Assert.True(known is null, testCase);
    }

    [Fact]
    public async Task FindAsync_WhenTheSolutionChangedOtherwise_ShouldKnowNothing()
    {
        // Arrange
        KnownCounts.CountedName name = await KeepSizeAsync(hasMore: false);
        Solution another = _solution.RemoveDocument(_useId);

        // Act
        KnownCounts.KnownPart? known = await _counts.FindAsync(another, name, Cancellation);

        // Assert
        Assert.Null(known);
    }

    /// <summary>A search that was stopped at the limit has not seen every place, so what is left of it after an edit says something only while it is above the limit.</summary>
    [Theory]
    [InlineData(1U, true)]
    [InlineData(2U, false)]
    public async Task FindAsync_WhenTheSearchWasStoppedAndABodyWasEdited_ShouldKnowThatThereAreMoreOnlyAboveTheLimit(uint limit, bool isKnown)
    {
        // Arrange
        // Two places are left without the edited document.
        KnownCounts.CountedName name = await KeepSizeAsync(hasMore: true, limit);
        Solution edited = Edit(_solution, _useId, UseText.Replace("return shelf.Size;", "return 0;", StringComparison.Ordinal));

        // Act
        KnownCounts.KnownPart? known = await _counts.FindAsync(edited, name, Cancellation);

        // Assert
        Assert.Equal(isKnown, known is not null);
        Assert.Equal(isKnown, known?.HasMore ?? false);
    }

    [Fact]
    public async Task FindAsync_WhenEverythingWasForgotten_ShouldKnowNothing()
    {
        // Arrange
        KnownCounts.CountedName name = await KeepSizeAsync(hasMore: false);

        // Act
        _counts.Clear();

        // Assert
        Assert.Null(await _counts.FindAsync(_solution, name, Cancellation));
    }

    [Fact]
    public async Task NameAtAsync_WhenABodyAboveWasEdited_ShouldReturnTheSameName()
    {
        // Arrange
        string text = "class Shelf\n{\n    void Fill() { }\n    void Clear() { }\n}\n";
        string editedText = text.Replace("Fill() { }", "Fill() { int count = 1; }", StringComparison.Ordinal);

        // Act
        KnownCounts.CountedName? before = await NameAtAsync(text, "void Clear", "Clear");
        KnownCounts.CountedName? after = await NameAtAsync(editedText, "void Clear", "Clear");

        // Assert
        Assert.NotNull(before);
        Assert.Equal(before, after);
        Assert.NotEqual(before, await NameAtAsync(text, "void Fill", "Fill"));
        Assert.NotEqual(before, await NameAtAsync(text, "class Shelf", "Shelf"));
    }

    [Theory]
    [InlineData("a keyword", "void Fill", "void")]
    [InlineData("the middle of a name", "void Fill", "ill")]
    [InlineData("a local variable", "int count", "count")]
    public async Task NameAtAsync_WhenThereIsNoNameOfAMember_ShouldReturnNull(string testCase, string context, string piece)
    {
        // Act
        KnownCounts.CountedName? name = await NameAtAsync("class Shelf\n{\n    void Fill() { int count = 1; }\n}\n", context, piece);

        // Assert
        Assert.True(name is null, testCase);
    }

    // Keeps two places of `Size` in one file and one in the other, as if they had been counted.
    private async Task<KnownCounts.CountedName> KeepSizeAsync(bool hasMore, uint limit = Limit)
    {
        // The workspace has always parsed what it searched, and an edit is compared with that.
        await _solution.GetDocument(_useId)!.GetSyntaxTreeAsync(Cancellation);
        KnownCounts.CountedName? name =
            await KnownCounts.NameAtAsync(_solution.GetDocument(_shelfId)!, ClassifiedText.OffsetOf(ShelfText, "int Size", "Size"), limit, Cancellation);
        Assert.NotNull(name);
        ImmutableDictionary<string, int> countByPath = ImmutableDictionary<string, int>.Empty.Add("Shelf.cs", 2).Add("Use.cs", 1);
        _counts.Keep(_solution, name, countByPath, hasMore);
        return name;
    }

    private Solution Edit(Solution before, DocumentId documentId, string text)
    {
        Solution after = before.WithDocumentText(documentId, SourceText.From(text));
        _counts.FollowEdit(before, after, [documentId]);
        return after;
    }

    private Task<KnownCounts.CountedName?> NameAtAsync(string text, string context, string piece)
    {
        Document document = _solution.WithDocumentText(_shelfId, SourceText.From(text)).GetDocument(_shelfId)!;
        return KnownCounts.NameAtAsync(document, ClassifiedText.OffsetOf(text, context, piece), Limit, Cancellation);
    }
}
