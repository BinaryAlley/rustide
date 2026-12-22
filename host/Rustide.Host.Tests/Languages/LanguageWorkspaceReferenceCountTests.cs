using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.CountReferencesAsync"/> within one file (specs/editor/reference-hints.md).
/// <see cref="CompletionCode.Caret"/> marks the position asked about.
/// </summary>
public sealed class LanguageWorkspaceReferenceCountTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    private const string ThreeUses = "class $$Shelf; class Use { Shelf _first; Shelf _second; Shelf _third; }";

    private static uint ShelfPosition => (uint)ClassifiedText.OffsetOf(SampleCode.ShelfAndUse, "class Shelf", "Shelf");

    [Theory]
    [InlineData("never used", "class $$Shelf;", 0U)]
    [InlineData("used once", "class $$Shelf; class Use { Shelf _shelf; }", 1U)]
    [InlineData("after a character outside the basic plane", "/* é𝄞 */ class $$Shelf; class Use { Shelf _shelf; }", 1U)]
    [InlineData("type, also where it is created", "class $$Shelf { public Shelf(int size) { } } class Use { Shelf _shelf = new Shelf(1); }", 2U)]
    [InlineData("interface that is implemented", "interface $$IBin; class Bin : IBin;", 1U)]
    [InlineData("delegate", "delegate void $$Notify(); class Use { Notify _first; void Set(Notify next) { _first = next; } }", 2U)]
    [InlineData("constructor", "class Shelf { public $$Shelf(int size) { } } class Use { Shelf _first = new Shelf(1); Shelf _second = new Shelf(2); }", 2U)]
    [InlineData("constructor beside another", "class Shelf { public $$Shelf(int size) { } public Shelf(string name) { } } class Use { Shelf _first = new Shelf(1); Shelf _second = new Shelf(\"a\"); Shelf _third = new Shelf(\"b\"); }", 1U)]
    [InlineData("property, read and written", "class Shelf { int $$Count { get; set; } void Fill() { Count = Count + 1; } }", 2U)]
    [InlineData("indexer", "class Bin { int $$this[int index] => index; static int Sum(Bin bin) => bin[0] + bin[1]; }", 2U)]
    [InlineData("first overload", "class Shelf { void $$Add(int size) { } void Add(string name) { } void Fill() { Add(1); Add(\"a\"); Add(\"b\"); } }", 1U)]
    [InlineData("second overload", "class Shelf { void Add(int size) { } void $$Add(string name) { } void Fill() { Add(1); Add(\"a\"); Add(\"b\"); } }", 2U)]
    [InlineData("interface method", "interface IBin { void $$Take(); } class Bin : IBin { public void Take() { } static void Use(IBin bin) { bin.Take(); } }", 1U)]
    [InlineData("method used through its interface", "interface IBin { void Take(); } class Bin : IBin { public void $$Take() { } static void Use(IBin bin) { bin.Take(); } }", 1U)]
    [InlineData("method used through its base class", "class Bin { public virtual void Take() { } } class Box : Bin { public override void $$Take() { } static void Use(Bin bin) { bin.Take(); } }", 1U)]
    [InlineData("referenced from a documentation comment", "class $$Shelf; /// <summary>See <see cref=\"Shelf\"/>.</summary>\nclass Use { }", 1U)]
    [InlineData("type, also where it is created with a target-typed new", "class $$Shelf { public Shelf(int size) { } } class Use { Shelf _shelf = new(1); }", 2U)]
    public async Task CountReferencesAsync_WhenASymbolIsDeclaredAtThePosition_ShouldCountItsUsesWithoutItsDeclaration(string symbol, string marked, uint expected)
    {
        // Arrange
        OpenedText opened = solution.Open(marked);

        // Act
        CountReferencesOutcome outcome = await CountAsync(opened, 99);

        // Assert
        Assert.True(new CountReferencesOutcome.Completed(expected, false) == outcome, $"REFHINT-020 {symbol}: expected {expected}, got {outcome}");
    }

    [Theory]
    [InlineData("more than there are", ThreeUses, 4U, 3U, false)]
    [InlineData("exactly as many as there are", ThreeUses, 3U, 3U, false)]
    [InlineData("one fewer than there are", ThreeUses, 2U, 2U, true)]
    [InlineData("none, where there are some", ThreeUses, 0U, 0U, true)]
    [InlineData("none, where there are none", "class $$Shelf;", 0U, 0U, false)]
    [InlineData("the largest", ThreeUses, uint.MaxValue, 3U, false)]
    public async Task CountReferencesAsync_WhenThereIsALimit_ShouldCountUpToItAndSayWhetherThereAreMore(
        string limitKind,
        string marked,
        uint limit,
        uint expected,
        bool hasMore)
    {
        // Arrange
        OpenedText opened = solution.Open(marked);

        // Act
        CountReferencesOutcome outcome = await CountAsync(opened, limit);

        // Assert
        Assert.True(new CountReferencesOutcome.Completed(expected, hasMore) == outcome, $"REFHINT-030, REFHINT-031 limit {limitKind}: got {outcome}");
    }

    [Theory]
    [InlineData("a use", "class Shelf; class Use { $$Shelf _shelf; }")]
    [InlineData("a keyword", "public $$class Shelf; class Use { Shelf _shelf; }")]
    [InlineData("a comment", "// the $$Shelf\nclass Shelf; class Use { Shelf _shelf; }")]
    [InlineData("the end of the text", "class Shelf; class Use { Shelf _shelf; }\n$$")]
    [InlineData("an empty text", "$$")]
    public async Task CountReferencesAsync_WhenNoSymbolIsDeclaredAtThePosition_ShouldCompleteWithoutANumber(string place, string marked)
    {
        // Arrange
        OpenedText opened = solution.Open(marked);

        // Act
        CountReferencesOutcome outcome = await CountAsync(opened, 99);

        // Assert
        Assert.True(outcome is CountReferencesOutcome.Completed { Count: null }, $"REFHINT-030 {place}: got {outcome}");
    }

    /// <summary>Covers REFHINT-021.</summary>
    [Fact]
    public async Task CountReferencesAsync_WhenTheFileIsLoose_ShouldCountThePlacesInThatFile()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        workspace.OpenDocument(Path.ChangeExtension(SampleCode.LoosePath, ".other.cs"), 1, "class Other { Shelf a; Shelf b; }\n");

        // Act
        CountReferencesOutcome outcome = await CountLooseAsync(workspace, 1, ShelfPosition);

        // Assert
        Assert.Equal(new CountReferencesOutcome.Completed(1, false), outcome);
    }

    /// <summary>Covers REFHINT-022.</summary>
    [Fact]
    public async Task CountReferencesAsync_WhenTheDocumentChanged_ShouldCountInTheNewText()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        uint end = (uint)SampleCode.ShelfAndUse.Length;
        Assert.True(workspace.ChangeDocument(SampleCode.LoosePath, 2, [new DocumentChange(end, end, "class More { Shelf t; }\n")]));

        // Act
        CountReferencesOutcome outcome = await CountLooseAsync(workspace, 2, ShelfPosition);

        // Assert
        Assert.Equal(new CountReferencesOutcome.Completed(2, false), outcome);
    }

    [Theory]
    [InlineData("older than the document's", 1UL, true)]
    [InlineData("newer than the document's", 3UL, true)]
    [InlineData("of a path that is not open", 2UL, false)]
    public async Task CountReferencesAsync_WhenTheHostDoesNotHaveTheVersion_ShouldReturnCancelled(string versionKind, ulong version, bool isOpen)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        if (isOpen)
        {
            workspace.OpenDocument(SampleCode.LoosePath, 2, SampleCode.ShelfAndUse);
        }

        // Act
        CountReferencesOutcome outcome = await CountLooseAsync(workspace, version, ShelfPosition);

        // Assert
        Assert.True(outcome is CountReferencesOutcome.Cancelled, $"REFHINT-031 version {versionKind}: got {outcome}");
    }

    /// <summary>Covers REFHINT-031.</summary>
    [Theory]
    [InlineData(1U)]
    [InlineData(uint.MaxValue)]
    public async Task CountReferencesAsync_WhenThePositionIsBehindTheEnd_ShouldReturnFailed(uint distance)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        uint position = (uint)Math.Min(uint.MaxValue, (ulong)SampleCode.ShelfAndUse.Length + distance);

        // Act
        CountReferencesOutcome outcome = await CountLooseAsync(workspace, 1, position);

        // Assert
        Assert.NotEmpty(Assert.IsType<CountReferencesOutcome.Failed>(outcome).Message);
    }

    /// <summary>Covers REFHINT-014 and REFHINT-030.</summary>
    [Fact]
    public async Task CountReferencesAsync_WhenTheRequestIsAlreadyCancelled_ShouldReturnCancelled()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        CountReferencesOutcome outcome = await workspace.CountReferencesAsync(SampleCode.LoosePath, 1, ShelfPosition, 99, cancellation.Token);

        // Assert
        Assert.IsType<CountReferencesOutcome.Cancelled>(outcome);
    }

    private static Task<CountReferencesOutcome> CountLooseAsync(LanguageWorkspace workspace, ulong version, uint position) =>
        workspace.CountReferencesAsync(SampleCode.LoosePath, version, position, 99, TestContext.Current.CancellationToken);

    private Task<CountReferencesOutcome> CountAsync(OpenedText opened, uint limit) =>
        solution.Workspace.CountReferencesAsync(solution.DocumentPath, opened.Version, opened.Position, limit, TestContext.Current.CancellationToken);
}
