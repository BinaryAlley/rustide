using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.FindSymbolLocationsAsync"/> (specs/editor/go-to-definition.md).
/// <see cref="LocatedText"/> marks the position asked about with <c>$$</c> and each expected destination with <c>«name»</c>.
/// </summary>
public sealed class LanguageWorkspaceSymbolLocationTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    private static uint ShelfPosition => (uint)ClassifiedText.OffsetOf(SampleCode.ShelfAndUse, "class Shelf", "Shelf");

    [Theory]
    [InlineData("type named in a use", "class «Shelf»;\nclass Use { $$Shelf s; }")]
    [InlineData("method named in a use", "class Shelf { void «Add»() { } void Fill() { $$Add(); } }")]
    [InlineData("in the middle of a use", "class «Shelf»;\nclass Use { S$$helf s; }")]
    [InlineData("directly behind a use", "class «Shelf»;\nclass Use { Shelf$$ s; }")]
    [InlineData("in the middle of the declaration", "class «Sh$$elf»;\nclass Use { Shelf s; }")]
    [InlineData("type with several declarations", "partial class «Shelf» { }\npartial class «Shelf» { }\nclass Use { $$Shelf s; }")]
    [InlineData("type with a constructor, named in a creation", "class «Shelf» { public Shelf() { } }\nclass Use { Shelf s = new $$Shelf(); }")]
    public async Task FindSymbolLocationsAsync_WhenTheRelationIsDefinition_ShouldReturnTheDeclarations(string symbol, string marked) =>
        await AssertInLooseAsync("definition", marked, $"GODEF-002 {symbol}");

    [Theory]
    [InlineData("a class", "class «Base»;\nclass $$Derived : Base { }")]
    [InlineData("an interface a class implements", "interface «IRun» { void Go(); }\nclass $$Runner : IRun { }")]
    [InlineData("an interface another interface extends", "interface «IBase» { }\ninterface $$IDerived : IBase { }")]
    [InlineData("an overridden method", "class Base { public virtual void «Go»() { } }\nclass Derived : Base { public override void $$Go() { } }")]
    [InlineData("an interface member a class implements", "interface IRun { void «Go»(); }\nclass Runner : IRun { public void $$Go() { } }")]
    public async Task FindSymbolLocationsAsync_WhenTheRelationIsBase_ShouldReturnTheBaseSymbols(string symbol, string marked) =>
        await AssertInLooseAsync("base", marked, $"GODEF-003 {symbol}");

    [Theory]
    [InlineData("an interface a class implements", "interface IShape { }\nclass «Circle» : IShape { }\nclass Use { $$IShape shape; }")]
    [InlineData("a member of an interface", "interface IShape { void $$Area(); }\nclass Circle : IShape { public void «Area»() { } }")]
    [InlineData("an abstract member", "abstract class Shape { public abstract void $$Draw(); }\nclass Circle : Shape { public override void «Draw»() { } }")]
    [InlineData("a class another class derives from", "class «Derived» : Base { }\nclass Base { }\nclass Use { $$Base b; }")]
    public async Task FindSymbolLocationsAsync_WhenTheRelationIsImplementation_ShouldReturnTheImplementations(string symbol, string marked) =>
        await AssertInLooseAsync("implementation", marked, $"GODEF-004 {symbol}");

    /// <summary>
    /// Covers GODEF-004: a symbol that nothing implements is found where it is declared, which the frontend asks for once it knows the name of the symbol and no
    /// implementation.
    /// </summary>
    [Theory]
    [InlineData("an extension method, called on a value", "static class Labels { public static string «ToLabel»(this int value) => \"\"; }\nclass Use { string _label = 1.$$ToLabel(); }")]
    [InlineData("an extension method, called on its class", "static class Labels { public static string «ToLabel»(this int value) => \"\"; }\nclass Use { string _label = Labels.$$ToLabel(1); }")]
    [InlineData("a generic extension method, its type given", "static class Labels { public static T «Same»<T>(this T value) => value; }\nclass Use { int _same = 1.$$Same<int>(); }")]
    [InlineData("a static method", "class Shelf { static void «Add»() { } void Fill() { Shelf.$$Add(); } }")]
    [InlineData("a constructor, which stands for its type", "class «Shelf» { public Shelf(int size) { } }\nclass Use { Shelf s = new $$Shelf(1); }")]
    [InlineData("a property", "class Shelf { int «Size» { get; } int Twice() => $$Size * 2; }")]
    [InlineData("a field", "class Shelf { int «_size»; int Twice() => $$_size * 2; }")]
    [InlineData("a local variable", "class Shelf { int Twice() { int «size» = 1; return $$size * 2; } }")]
    [InlineData("a parameter", "class Shelf { int Twice(int «size») => $$size * 2; }")]
    [InlineData("a method that nothing overrides, called through base", "class Base { public virtual void «Go»() { } }\nclass Derived : Base { void Run() { base.$$Go(); } }")]
    [InlineData("a member of an interface that nothing implements", "interface IRun { void «Go»(); }\nclass Use { void Run(IRun run) { run.$$Go(); } }")]
    public async Task FindSymbolLocationsAsync_WhenNothingImplementsTheSymbol_ShouldNameItAndFindItsDeclaration(string symbol, string marked)
    {
        // Arrange
        (string text, uint position, IReadOnlyList<SymbolLocation> expected) = LocatedText.Parse(SampleCode.LoosePath, marked);
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, text);

        // Act
        SymbolLocationOutcome implementations =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, SymbolRelation.Implementation, TestContext.Current.CancellationToken);
        SymbolLocationOutcome definitions =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, SymbolRelation.Definition, TestContext.Current.CancellationToken);

        // Assert
        LocatedText.AssertLocations([], implementations, $"GODEF-004 {symbol}");
        Assert.NotEmpty(Assert.IsType<SymbolLocationOutcome.Completed>(implementations).Symbol);
        LocatedText.AssertLocations(expected, definitions, $"GODEF-004 {symbol}");
    }

    /// <summary>Covers GODEF-004: the same for a generic extension method whose type is inferred, which only works where the basic types are known.</summary>
    [Fact]
    public async Task FindSymbolLocationsAsync_WhenTheTypeOfAnExtensionMethodIsInferred_ShouldNameItAndFindItsDeclaration()
    {
        // Arrange
        const string marked = "static class Labels { public static T «Same»<T>(this T value) => value; }\nclass Use { int _same = 1.$$Same(); }";
        (_, uint position, IReadOnlyList<SymbolLocation> expected) = LocatedText.Parse(solution.DocumentPath, marked);
        OpenedText opened = solution.Open(marked.Replace("«", "", StringComparison.Ordinal).Replace("»", "", StringComparison.Ordinal));

        // Act
        SymbolLocationOutcome implementations = await solution.Workspace.FindSymbolLocationsAsync(
            solution.DocumentPath, opened.Version, position, SymbolRelation.Implementation, TestContext.Current.CancellationToken);
        SymbolLocationOutcome definitions = await solution.Workspace.FindSymbolLocationsAsync(
            solution.DocumentPath, opened.Version, position, SymbolRelation.Definition, TestContext.Current.CancellationToken);

        // Assert
        LocatedText.AssertLocations([], implementations, "GODEF-004 implementations");
        Assert.Equal("Same", Assert.IsType<SymbolLocationOutcome.Completed>(implementations).Symbol);
        LocatedText.AssertLocations(expected, definitions, "GODEF-004 definitions");
    }

    /// <summary>Covers GODEF-004: the part of a partial member with the body implements it.</summary>
    [Theory]
    [InlineData("a call of a partial method", "partial class Shelf { partial void Add(); }\npartial class Shelf { partial void «Add»() { } void Fill() { $$Add(); } }")]
    [InlineData("the declaration of a partial method", "partial class Shelf { partial void $$Add(); }\npartial class Shelf { partial void «Add»() { } }")]
    [InlineData("a use of a partial property", "partial class Shelf { public partial int Size { get; } }\npartial class Shelf { public partial int «Size» => 1; int Twice() => $$Size * 2; }")]
    public async Task FindSymbolLocationsAsync_WhenTheMemberIsPartial_ShouldReturnThePartWithItsBody(string symbol, string marked) =>
        await AssertInLooseAsync("implementation", marked, $"GODEF-004 {symbol}");

    /// <summary>Covers GODEF-011: no symbol at the position gives no places.</summary>
    [Theory]
    [InlineData("a keyword", "public $$class Shelf;")]
    [InlineData("the middle of a keyword", "public cl$$ass Shelf;")]
    [InlineData("a comment", "// the She$$lf\nclass Shelf;")]
    [InlineData("a string", "class Shelf { string _name = \"She$$lf\"; }")]
    [InlineData("white space", "class  $$  Shelf;")]
    [InlineData("a number", "class Shelf { int _count = 1$$2; }")]
    [InlineData("the end of the file", "class Shelf;\n$$")]
    [InlineData("an empty text", "$$")]
    public async Task FindSymbolLocationsAsync_WhenNoSymbolIsAtThePosition_ShouldReturnNoPlaces(string place, string marked)
    {
        // Arrange
        (string text, uint position, _) = LocatedText.Parse(SampleCode.LoosePath, marked);
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, text);

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, SymbolRelation.Definition, TestContext.Current.CancellationToken);

        // Assert
        LocatedText.AssertLocations([], outcome, $"GODEF-011 {place}");
    }

    /// <summary>Covers GODEF-011: a class without a base in source, a method no one overrides, and a class with nothing derived have no places.</summary>
    [Theory]
    [InlineData("base of a class with no source base", "class $$Solo;", "base")]
    [InlineData("implementations of a method no one overrides", "class Shelf { void $$Add() { } }", "implementation")]
    [InlineData("implementations of a sealed class", "sealed class $$Solo;", "implementation")]
    public async Task FindSymbolLocationsAsync_WhenThereIsNoDestination_ShouldReturnNoPlaces(string caseName, string marked, string relation)
    {
        // Arrange
        (string text, uint position, _) = LocatedText.Parse(SampleCode.LoosePath, marked);
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, text);

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, relation, TestContext.Current.CancellationToken);

        // Assert
        LocatedText.AssertLocations([], outcome, caseName);
    }

    /// <summary>Covers GODEF-002, GODEF-011 and GODEF-013: in a loose file, and in its text as it is now, which no file has.</summary>
    [Fact]
    public async Task FindSymbolLocationsAsync_WhenALooseDocumentChanged_ShouldFindThePlacesInTheNewText()
    {
        // Arrange
        (string text, _, IReadOnlyList<SymbolLocation> expected) = LocatedText.Parse(SampleCode.LoosePath, "class «Shelf»;\nclass Use { Shelf s; }\nclass More { Shelf t; }\n");
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        uint end = (uint)SampleCode.ShelfAndUse.Length;
        Assert.True(workspace.ChangeDocument(SampleCode.LoosePath, 2, [new DocumentChange(end, end, text[(int)end..])]));
        uint position = (uint)text.IndexOf("Shelf s", StringComparison.Ordinal) + 1;

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 2, position, SymbolRelation.Definition, TestContext.Current.CancellationToken);

        // Assert
        LocatedText.AssertLocations(expected, outcome, "the changed text");
    }

    /// <summary>Covers GODEF-002, GODEF-010 and GODEF-011: definitions in another project of the solution.</summary>
    [Fact]
    public async Task FindSymbolLocationsAsync_WhenTheDefinitionIsInAnotherFile_ShouldReturnThatFile()
    {
        // Arrange
        string modelPath = Path.GetFullPath(Path.Combine(Path.GetDirectoryName(solution.DocumentPath)!, "..", "Models", "Shelf.cs"));
        const string marked = "using Models;\n\nclass Use { $$Shelf s; }\n";
        (string text, uint position, _) = LocatedText.Parse(solution.DocumentPath, marked);
        OpenedText opened = solution.Open(marked);
        SymbolLocation expected = new(modelPath, 3, 14, 3, 19, [new DescriptionPart("class", "keyword"), new DescriptionPart(" ", null), new DescriptionPart("Shelf", "type.class")]);

        // Act
        SymbolLocationOutcome outcome =
            await solution.Workspace.FindSymbolLocationsAsync(solution.DocumentPath, opened.Version, position, SymbolRelation.Definition, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(text, opened.Text);
        SymbolLocationOutcome.Completed completed = Assert.IsType<SymbolLocationOutcome.Completed>(outcome);
        Assert.Equal("Shelf", completed.Symbol);
        Assert.Equal(expected, Assert.Single(completed.Locations));
    }

    /// <summary>Covers GODEF-011: the answer names the symbol and labels each place with its declaration.</summary>
    [Fact]
    public async Task FindSymbolLocationsAsync_WhenTheRelationIsImplementation_ShouldGiveTheSymbolNameAndDeclarationLabels()
    {
        // Arrange
        const string marked = "interface IShape { }\nclass «Circle» : IShape { }\nclass «Ellipse» : IShape { }\nclass Use { $$IShape shape; }";
        (string text, uint position, _) = LocatedText.Parse(SampleCode.LoosePath, marked);
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, text);

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, SymbolRelation.Implementation, TestContext.Current.CancellationToken);

        // Assert
        SymbolLocationOutcome.Completed completed = Assert.IsType<SymbolLocationOutcome.Completed>(outcome);
        Assert.Equal("IShape", completed.Symbol);
        Assert.Equal(["class Circle", "class Ellipse"], completed.Locations.Select(location => string.Concat(location.Code.Select(part => part.Text))));
    }

    /// <summary>
    /// Covers GODEF-011 and GODEF-015: the label of a place is in parts, each with the shared classification name of its kind, or none for spaces and
    /// for kinds without a shared name.
    /// </summary>
    [Theory]
    [InlineData("a class", "class $$Shape { }\nclass Circle : Shape { }", "class|keyword,  |, Circle|type.class")]
    [InlineData("an interface with a type parameter", "interface $$IBox<T> { }\ninterface ISmallBox<T> : IBox<T> { }\nclass Crate<TItem> : ISmallBox<TItem> { }", "class|keyword,  |, Crate|type.class, <|punctuation, TItem|type.parameter, >|punctuation")]
    [InlineData("a struct", "interface $$IShape { }\nstruct Dot : IShape { }", "struct|keyword,  |, Dot|type.struct")]
    [InlineData("a record struct", "interface $$IShape { }\nrecord struct Dot : IShape;", "record|keyword,  |, struct|keyword,  |, Dot|type.record-struct")]
    public async Task FindSymbolLocationsAsync_WhenAPlaceIsFound_ShouldGiveItsLabelInPartsWithTheirClassifications(string kind, string marked, string expected)
    {
        // Arrange
        (string text, uint position, _) = LocatedText.Parse(SampleCode.LoosePath, marked);
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, text);

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, SymbolRelation.Implementation, TestContext.Current.CancellationToken);

        // Assert
        SymbolLocationOutcome.Completed completed = Assert.IsType<SymbolLocationOutcome.Completed>(outcome);
        SymbolLocation found = Assert.Single(completed.Locations);
        Assert.True(expected == string.Join(", ", found.Code.Select(part => $"{part.Text}|{part.Classification}")), $"{kind}: {string.Join(", ", found.Code.Select(part => $"{part.Text}|{part.Classification}"))}");
    }

    /// <summary>Covers GODEF-011 and GODEF-015: the label of a member is its display in parts, the member's name with the shared name of its kind.</summary>
    [Fact]
    public async Task FindSymbolLocationsAsync_WhenAPlaceIsAMethod_ShouldGiveItsNameAsAMethodAndItsKeywordsAsKeywords()
    {
        // Arrange
        const string marked = "abstract class Shape { public abstract void $$Draw(int size); }\nclass Circle : Shape { public override void Draw(int size) { } }";
        (string text, uint position, _) = LocatedText.Parse(SampleCode.LoosePath, marked);
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, text);

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, SymbolRelation.Implementation, TestContext.Current.CancellationToken);

        // Assert
        SymbolLocationOutcome.Completed completed = Assert.IsType<SymbolLocationOutcome.Completed>(outcome);
        IReadOnlyList<DescriptionPart> code = Assert.Single(completed.Locations).Code;
        Assert.Contains(new DescriptionPart("Draw", "method"), code);
        Assert.Contains(new DescriptionPart("void", "keyword"), code);
        Assert.Contains(new DescriptionPart("int", "keyword"), code);
        Assert.Contains(new DescriptionPart(" ", null), code);
        Assert.DoesNotContain(code, part => part.Text.Length == 0);
        Assert.Contains("Draw(int", string.Concat(code.Select(part => part.Text)), StringComparison.Ordinal);
    }

    /// <summary>Covers GODEF-011: two places are the same when their paths, ranges and the parts of their labels are, also when the labels are two lists.</summary>
    [Fact]
    public void Equals_WhenTwoPlacesHaveTheSamePartsInTwoLists_ShouldBeTrueAndFalseWhenAPartDiffers()
    {
        // Arrange
        SymbolLocation first = new("p", 1, 2, 3, 4, [new DescriptionPart("class", "keyword"), new DescriptionPart(" ", null)]);
        SymbolLocation same = new("p", 1, 2, 3, 4, [new DescriptionPart("class", "keyword"), new DescriptionPart(" ", null)]);
        SymbolLocation otherPart = new("p", 1, 2, 3, 4, [new DescriptionPart("class", "keyword"), new DescriptionPart(" ", "punctuation")]);
        SymbolLocation otherPlace = new("p", 1, 2, 3, 5, [new DescriptionPart("class", "keyword"), new DescriptionPart(" ", null)]);

        // Act
        bool isSame = first.Equals(same);

        // Assert
        Assert.True(isSame);
        Assert.Equal(first.GetHashCode(), same.GetHashCode());
        Assert.NotEqual(first, otherPart);
        Assert.NotEqual(first, otherPlace);
        Assert.Equal(default(SymbolLocation), default(SymbolLocation));
    }

    /// <summary>Covers GODEF-012: a document not open at the version asked about is cancelled.</summary>
    [Theory]
    [InlineData("older than the document's", 1UL, true)]
    [InlineData("newer than the document's", 3UL, true)]
    [InlineData("of a path that is not open", 2UL, false)]
    public async Task FindSymbolLocationsAsync_WhenTheHostDoesNotHaveTheVersion_ShouldReturnCancelled(string versionKind, ulong version, bool isOpen)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        if (isOpen)
        {
            workspace.OpenDocument(SampleCode.LoosePath, 2, SampleCode.ShelfAndUse);
        }

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, version, ShelfPosition, SymbolRelation.Definition, TestContext.Current.CancellationToken);

        // Assert
        Assert.True(outcome is SymbolLocationOutcome.Cancelled, $"GODEF-012 version {versionKind}: got {outcome}");
    }

    /// <summary>Covers GODEF-012.</summary>
    [Theory]
    [InlineData(1U)]
    [InlineData(uint.MaxValue)]
    public async Task FindSymbolLocationsAsync_WhenThePositionIsBehindTheEnd_ShouldReturnFailed(uint distance)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        uint position = (uint)Math.Min(uint.MaxValue, (ulong)SampleCode.ShelfAndUse.Length + distance);

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, SymbolRelation.Definition, TestContext.Current.CancellationToken);

        // Assert
        Assert.NotEmpty(Assert.IsType<SymbolLocationOutcome.Failed>(outcome).Message);
    }

    /// <summary>Covers GODEF-010 and GODEF-012.</summary>
    [Fact]
    public async Task FindSymbolLocationsAsync_WhenTheRequestIsAlreadyCancelled_ShouldReturnCancelled()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, ShelfPosition, SymbolRelation.Definition, cancellation.Token);

        // Assert
        Assert.IsType<SymbolLocationOutcome.Cancelled>(outcome);
    }

    private async Task AssertInLooseAsync(string relation, string marked, string testCase)
    {
        // Arrange
        (string text, uint position, IReadOnlyList<SymbolLocation> expected) = LocatedText.Parse(SampleCode.LoosePath, marked);
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, text);

        // Act
        SymbolLocationOutcome outcome =
            await workspace.FindSymbolLocationsAsync(SampleCode.LoosePath, 1, position, relation, TestContext.Current.CancellationToken);

        // Assert
        LocatedText.AssertLocations(expected, outcome, testCase);
    }
}
