using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.HighlightSymbolAsync"/> (specs/editor/symbol-highlights.md).
/// <see cref="CompletionCode.Caret"/> marks the position asked about, <c>«name»</c> a definition that the answer must have
/// and <c>‹name›</c> a reference; the answer must have these and no others, in order.
/// </summary>
public sealed class LanguageWorkspaceSymbolHighlightTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    private static uint ShelfPosition => (uint)ClassifiedText.OffsetOf(SampleCode.ShelfAndUse, "class Shelf", "Shelf");

    [Theory]
    [InlineData("field", "class Shelf { int «$$_count»; void Fill() { ‹_count› = ‹_count› + 1; this.‹_count› = 2; } }")]
    [InlineData("field, asked at a use", "class Shelf { int «_count»; void Fill() { ‹_count› = ‹$$_count› + 1; this.‹_count› = 2; } }")]
    [InlineData("property", "class Shelf { int «$$Count» { get; set; } int Twice => ‹Count› * 2; string Name => nameof(‹Count›); }")]
    [InlineData("first overload", "class Shelf { void «$$Add»(int size) { } void Add(string name) { } void Fill() { ‹Add›(1); Add(\"a\"); ‹Add›(2); } }")]
    [InlineData("second overload, asked at a use", "class Shelf { void Add(int size) { } void «Add»(string name) { } void Fill() { Add(1); ‹$$Add›(\"a\"); Add(2); } }")]
    [InlineData("type with a constructor", "class «$$Shelf» { public ‹Shelf›(int size) { } } class Use { ‹Shelf› _shelf = new ‹Shelf›(1); }")]
    [InlineData("type with a constructor, asked at a use", "class «Shelf» { public ‹Shelf›(int size) { } } class Use { ‹$$Shelf› _shelf = new ‹Shelf›(1); }")]
    [InlineData("type named in a documentation comment", "class «$$Shelf»;\n/// <summary>A <see cref=\"‹Shelf›\"/>.</summary>\nclass Use;")]
    [InlineData("partial type declared twice", "partial class «$$Shelf» { } partial class «Shelf» { } class Use { ‹Shelf› _shelf; }")]
    [InlineData("parameter", "class Shelf\n{\n    /// <param name=\"‹size›\">As <paramref name=\"‹size›\"/> says.</param>\n    void Add(int «$$size») { int twice = ‹size› * 2; }\n    void Fill() { Add(‹size›: 1); }\n}\n")]
    [InlineData("parameter, asked in its documentation comment", "class Shelf\n{\n    /// <param name=\"‹$$size›\">As <paramref name=\"‹size›\"/> says.</param>\n    void Add(int «size») { int twice = ‹size› * 2; }\n    void Fill() { Add(‹size›: 1); }\n}\n")]
    [InlineData("local", "class Shelf { void Add() { int «count» = 1; ‹$$count›++; } void Take() { int count = 2; count++; } }")]
    [InlineData("label", "class Shelf { void Add() { «$$again»: goto ‹again›; } }")]
    [InlineData("type parameter", "/// <typeparam name=\"‹T›\">What is in it.</typeparam>\nclass Bin<«$$T»> { ‹T› _first; }\nclass Box<T> { T _first; }")]
    [InlineData("namespace", "namespace «$$Tools» { class Saw; } class Use { ‹Tools›.Saw _saw; }")]
    [InlineData("names written alike", "class Shelf { int «$$count»; void Add(int count) { this.‹count› = count; string text = \"count\"; } /* count */ }")]
    [InlineData("type declared in another file", "using Models; class Use { ‹$$Shelf› _first; ‹Shelf› _second = new ‹Shelf›(); }")]
    [InlineData("symbol of .NET", "using System; class Use { void Say() { ‹$$Console›.Write(1); ‹Console›.Write(\"a\"); } }")]
    [InlineData("uses before the declaration", "class Use { ‹Shelf› _first; ‹Shelf› _second; } class «$$Shelf»;")]
    [InlineData("after a character outside the basic plane", "/* é𝄞 */ class «$$Shelf»; class Use { ‹Shelf› _shelf; }")]
    public async Task HighlightSymbolAsync_WhenASymbolIsAtThePosition_ShouldReturnEveryPlaceThatMeansTheSame(string symbol, string marked) =>
        await AssertHighlightsAsync(marked, $"SYMHIGH-001, SYMHIGH-030, SYMHIGH-031 {symbol}");

    [Theory]
    [InlineData("in the middle of the declaration", "class «She$$lf»; class Use { ‹Shelf› _shelf; }")]
    [InlineData("directly behind the declaration", "class «Shelf$$»; class Use { ‹Shelf› _shelf; }")]
    [InlineData("at the beginning of a use", "class «Shelf»; class Use { ‹$$Shelf› _shelf; }")]
    [InlineData("in the middle of a use", "class «Shelf»; class Use { ‹S$$helf› _shelf; }")]
    [InlineData("directly behind a use", "class «Shelf»; class Use { ‹Shelf$$› _shelf; }")]
    [InlineData("directly behind a, in a.b", "class Bin { Bin «a»; int b; int Get() => ‹a$$›.b; }")]
    [InlineData("directly before b, in a.b", "class Bin { Bin a; int «b»; int Get() => a.‹$$b›; }")]
    public async Task HighlightSymbolAsync_WhenThePositionIsInANameOrDirectlyBehindIt_ShouldReturnThePlacesOfThatName(string place, string marked) =>
        await AssertHighlightsAsync(marked, $"SYMHIGH-031 {place}");

    [Theory]
    [InlineData("a keyword", "public $$class Shelf; class Use { Shelf _shelf; }")]
    [InlineData("the middle of a keyword", "public cl$$ass Shelf; class Use { Shelf _shelf; }")]
    [InlineData("a comment", "// the She$$lf\nclass Shelf; class Use { Shelf _shelf; }")]
    [InlineData("a string", "class Shelf { string _name = \"She$$lf\"; }")]
    [InlineData("white space", "class  $$  Shelf; class Use { Shelf _shelf; }")]
    [InlineData("a number", "class Shelf { int _count = 1$$2; }")]
    [InlineData("the end of the file", "class Shelf; class Use { Shelf _shelf; }\n$$")]
    [InlineData("an empty text", "$$")]
    public async Task HighlightSymbolAsync_WhenNoSymbolIsAtThePosition_ShouldReturnNoPlaces(string place, string marked) =>
        await AssertHighlightsAsync(marked, $"SYMHIGH-030 {place}");

    /// <summary>Covers SYMHIGH-005 and SYMHIGH-030: in a loose file, and in its text as it is now, which no file has.</summary>
    [Fact]
    public async Task HighlightSymbolAsync_WhenALooseDocumentChanged_ShouldReturnThePlacesInTheNewText()
    {
        // Arrange
        (string text, IReadOnlyList<HighlightedRange> expected) =
            HighlightedText.Parse("class «Shelf»;\nclass Use { ‹Shelf› s; }\nclass More { ‹Shelf› t; }\n");
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        workspace.OpenDocument(Path.ChangeExtension(SampleCode.LoosePath, ".other.cs"), 1, "class Other { Shelf a; }\n");
        uint end = (uint)SampleCode.ShelfAndUse.Length;
        Assert.True(workspace.ChangeDocument(SampleCode.LoosePath, 2, [new DocumentChange(end, end, text[(int)end..])]));

        // Act
        HighlightSymbolOutcome outcome = await HighlightLooseAsync(workspace, 2, ShelfPosition);

        // Assert
        HighlightedText.AssertHighlights(expected, outcome, "the changed text");
    }

    [Theory]
    [InlineData("older than the document's", 1UL, true)]
    [InlineData("newer than the document's", 3UL, true)]
    [InlineData("of a path that is not open", 2UL, false)]
    public async Task HighlightSymbolAsync_WhenTheHostDoesNotHaveTheVersion_ShouldReturnCancelled(string versionKind, ulong version, bool isOpen)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        if (isOpen)
        {
            workspace.OpenDocument(SampleCode.LoosePath, 2, SampleCode.ShelfAndUse);
        }

        // Act
        HighlightSymbolOutcome outcome = await HighlightLooseAsync(workspace, version, ShelfPosition);

        // Assert
        Assert.True(outcome is HighlightSymbolOutcome.Cancelled, $"SYMHIGH-005 version {versionKind}: got {outcome}");
    }

    /// <summary>Covers SYMHIGH-030.</summary>
    [Theory]
    [InlineData(1U)]
    [InlineData(uint.MaxValue)]
    public async Task HighlightSymbolAsync_WhenThePositionIsBehindTheEnd_ShouldReturnFailed(uint distance)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        uint position = (uint)Math.Min(uint.MaxValue, (ulong)SampleCode.ShelfAndUse.Length + distance);

        // Act
        HighlightSymbolOutcome outcome = await HighlightLooseAsync(workspace, 1, position);

        // Assert
        Assert.NotEmpty(Assert.IsType<HighlightSymbolOutcome.Failed>(outcome).Message);
    }

    /// <summary>Covers SYMHIGH-005 and SYMHIGH-030.</summary>
    [Fact]
    public async Task HighlightSymbolAsync_WhenTheRequestIsAlreadyCancelled_ShouldReturnCancelled()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        HighlightSymbolOutcome outcome = await workspace.HighlightSymbolAsync(SampleCode.LoosePath, 1, ShelfPosition, cancellation.Token);

        // Assert
        Assert.IsType<HighlightSymbolOutcome.Cancelled>(outcome);
    }

    private static Task<HighlightSymbolOutcome> HighlightLooseAsync(LanguageWorkspace workspace, ulong version, uint position) =>
        workspace.HighlightSymbolAsync(SampleCode.LoosePath, version, position, TestContext.Current.CancellationToken);

    private async Task AssertHighlightsAsync(string marked, string testCase)
    {
        // Arrange
        (string text, IReadOnlyList<HighlightedRange> expected) = HighlightedText.Parse(marked);
        OpenedText opened = solution.Open(text);

        // Act
        HighlightSymbolOutcome outcome =
            await solution.Workspace.HighlightSymbolAsync(solution.DocumentPath, opened.Version, opened.Position, TestContext.Current.CancellationToken);

        // Assert
        HighlightedText.AssertHighlights(expected, outcome, testCase);
    }
}
