using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="SymbolReferences"/>: which places are uses of a symbol, how each uses it, and which definition it belongs
/// to (FINDREF-002, FINDREF-010, FINDREF-025). What holds for every message is checked as it comes: see <see cref="ReferenceSearch"/>.
/// </summary>
public sealed class SymbolReferencesTests(ReferenceSolution solution) : IClassFixture<ReferenceSolution>
{
    private const string UseFile = "App/Use.cs";

    /// <summary>Covers FINDREF-002: every way to create an object is a use of the constructor, marked where the type or the keyword stands.</summary>
    [Theory]
    [InlineData("new without a type", "class ¦Basket { public Basket() { } }\nclass Use { «other|Basket» _first = «constructor|new»(); }\n")]
    [InlineData("a constructor that calls another", "class ¦Basket { public Basket() : «constructor|this»(1) { } public Basket(int size) { } }\n")]
    [InlineData("a constructor of a derived class", "class ¦Basket { public Basket(int size) { } }\nclass Small : «other|Basket» { public Small() : «constructor|base»(1) { } }\n")]
    [InlineData("a primary constructor of a derived class", "class ¦Basket(int size) { int _size = size; }\nclass Small() : «constructor|Basket»(1);\n")]
    [InlineData("a constructor that is not declared", "class ¦Basket;\nclass Use { object _first = new «constructor|Basket»(); }\n")]
    [InlineData("a structure without a constructor", "struct ¦Basket;\nclass Use { object _first = new «constructor|Basket»(); }\n")]
    [InlineData("a generic type", "class ¦Basket<T> { public Basket() { } }\nclass Use { object _first = new «constructor|Basket»<int>(); }\n")]
    [InlineData("a delegate", "delegate void ¦Notify();\nclass Use { object _first = new «constructor|Notify»(() => { }); }\n")]
    [InlineData("an attribute", "class ¦MarkAttribute : System.Attribute { }\n[«constructor|Mark»]\nclass Use;\n")]
    [InlineData("an array", "class ¦Basket { public Basket() { } }\nclass Use { object _first = new «other|Basket»[2]; }\n")]
    public async Task RunAsync_WhenATypeIsCreated_ShouldTellAConstructorPlace(string testCase, string code)
    {
        // Act
        (MarkedReferences marked, ReferenceSearch search) = await FindAsync(code);

        // Assert
        AssertPlaces(testCase, marked, search);
    }

    /// <summary>Covers FINDREF-001 and FINDREF-002: the name of a constructor stands for that constructor alone, whichever place of it is asked about.</summary>
    [Theory]
    [InlineData("its declaration", "class Basket { public ¦Basket(int size) { } public Basket(string name) { } }\nclass Use { Basket _first = new «constructor|Basket»(1); object _second = new Basket(\"a\"); }\n")]
    [InlineData("a use", "class Basket { public Basket(int size) { } public Basket(string name) { } }\nclass Use { Basket _first = new «constructor|¦Basket»(1); object _second = new Basket(\"a\"); }\n")]
    public async Task RunAsync_WhenTheNameIsThatOfAConstructor_ShouldFindTheUsesOfThatConstructor(string testCase, string code)
    {
        // Act
        (MarkedReferences marked, ReferenceSearch search) = await FindAsync(code);

        // Assert
        AssertPlaces(testCase, marked, search);
        Assert.Equal("Basket", search.Symbol);
        Assert.Equal("Basket.Basket(int)", Assert.Single(search.Definitions).Code);
    }

    /// <summary>Covers FINDREF-002: a constructor that nobody declared has nothing to search for but its type.</summary>
    [Fact]
    public async Task RunAsync_WhenTheConstructorIsNotDeclared_ShouldFindTheUsesOfTheType()
    {
        // Act
        (MarkedReferences marked, ReferenceSearch search) = await FindAsync("class Basket;\nclass Use { «other|Basket» _first = new «constructor|¦Basket»(); }\n");

        // Assert
        AssertPlaces("a constructor that is not declared", marked, search);
        Assert.Equal("class Basket", search.Definitions[0].Code);
    }

    /// <summary>Covers FINDREF-010.</summary>
    [Theory]
    [InlineData("an out argument", "class Use { int ¦count; void Go() { int.TryParse(\"1\", out «write|count»); } }\n")]
    [InlineData("a ref argument", "class Use { int ¦count; void Go() { Take(ref «readWrite|count»); } void Take(ref int value) { } }\n")]
    [InlineData("an in argument", "class Use { int ¦count; void Go() { Take(in «read|count»); } void Take(in int value) { } }\n")]
    [InlineData("a reference to a variable", "class Use { int ¦count; void Go() { ref int other = ref «readWrite|count»; } }\n")]
    [InlineData("set with others at once", "class Use { int ¦count; int more; void Go() { («write|count», this.more) = (1, 2); (more, (this.«write|count», _)) = (1, (2, 3)); } }\n")]
    [InlineData("set when it is null", "class Use { string ¦label; void Go() { «readWrite|label» ??= \"a\"; } }\n")]
    [InlineData("in parentheses", "class Use { int ¦count; void Go() { («write|count») = 1; («readWrite|count»)++; } }\n")]
    [InlineData("in front of a member that is set", "class Use { Use ¦next; int count; void Go() { «read|next».count = 1; «read|next»!.count++; } }\n")]
    [InlineData("in front of an element that is set", "class Use { int[] ¦all; void Go() { «read|all»[0] = 1; } }\n")]
    [InlineData("the index of an element that is set", "class Use { int[] all; int ¦count; void Go() { all[«read|count»] = 1; } }\n")]
    [InlineData("the value that is set", "class Use { int ¦count; int more; void Go() { more = «read|count»; more += «read|count»; } }\n")]
    [InlineData("a pattern", "class Use { int ¦Size { get; } bool Is(Use other) => other is { «read|Size»: 1 }; }\n")]
    [InlineData("a copy with a change", "record Use { public int ¦Size { get; init; } Use Copy() => this with { «write|Size» = 1 }; }\n")]
    [InlineData("a member behind a question mark", "class Use { int ¦Size { get; set; } int? Read(Use other) => other?.«read|Size»; }\n")]
    [InlineData("an event", "class Use { event System.Action ¦Done; void Go() { «readWrite|Done» += Go; «read|Done»?.Invoke(); } }\n")]
    [InlineData("a constant in a label", "class Use { const int ¦One = 1; bool Is(int value) { switch (value) { case «read|One»: return true; default: return false; } } }\n")]
    [InlineData("the name of an argument", "class Use { void Take(int ¦size) { } void Go() { Take(«other|size»: 1); } }\n")]
    [InlineData("a generic method", "class Use { void ¦Run<T>() { } void Go() { «read|Run»<int>(); this.«read|Run»<string>(); System.Action later = «name|Run»<int>; } }\n")]
    [InlineData("a method that an event gets", "class Use { event System.Action Done; void ¦Go() { Done += «name|Go»; Done -= this.«name|Go»; } }\n")]
    [InlineData("a method in a nameof", "class Use { void ¦Run() { } string Name() => nameof(Use.«name|Run»); }\n")]
    [InlineData("a type in front of the name in a nameof", "class ¦Use { void Run() { } string Name() => nameof(«name|Use».Run); }\n")]
    [InlineData("an argument of a method with the name nameof", "class Use { int ¦count; string nameof(int value) => \"\"; string Name() => nameof(«read|count»); }\n")]
    [InlineData("a type in a documentation comment", "class ¦Shelf;\n/// <summary>A Shelf is a <see cref=\"«other|Shelf»\"/>.</summary>\nclass Use;\n")]
    [InlineData("an extension method", "static class Use { static void ¦Shorten(this string text) { } static void Go() { \"a\".«read|Shorten»(); «read|Shorten»(\"b\"); } }\n")]
    [InlineData("an alias of a type", "using Box = «other|Shelf»;\nclass ¦Shelf { public Shelf() { } }\nclass Use { «other|Box» _first = new «constructor|Box»(); }\n")]
    public async Task RunAsync_WhenASymbolIsUsed_ShouldTellHow(string testCase, string code)
    {
        // Act
        (MarkedReferences marked, ReferenceSearch search) = await FindAsync(code);

        // Assert
        AssertPlaces(testCase, marked, search);
    }

    /// <summary>Covers FINDREF-010: a declaration with a value is no result.</summary>
    [Fact]
    public async Task RunAsync_WhenADeclarationHasAValue_ShouldNotTellIt()
    {
        // Act
        (_, ReferenceSearch search) = await FindAsync("class Use { int ¦count = 1; }\n");

        // Assert
        Assert.Empty(search.Places);
        Assert.Single(search.Definitions);
    }

    /// <summary>Covers FINDREF-002: a definition that belongs to the one that was asked about is told only when something uses it.</summary>
    [Fact]
    public async Task RunAsync_WhenNothingUsesARelatedDefinition_ShouldNotTellIt()
    {
        // Act
        (_, ReferenceSearch search) = await FindAsync(
            "interface IArea { int Size(); }\nclass Disc : IArea { public int ¦Size() => 1; }\nclass Ring : IArea { public int Size() => 2; }\nclass Use { int Of(IArea area) => area.Size(); }\n");

        // Assert
        Assert.Equal(["int Disc.Size()", "int IArea.Size()"], search.Definitions.Select(definition => definition.Code));
        Assert.Equal(1u, Assert.Single(search.Places).Definition);
    }

    /// <summary>Covers FINDREF-002: of several declarations the first one by path counts, then the first one by line.</summary>
    [Fact]
    public async Task RunAsync_WhenASymbolHasSeveralDeclarations_ShouldPlaceItsDefinitionAtTheFirst()
    {
        // Arrange
        const string Later = "namespace App;\n\npartial class Crane { }\npartial class Crane { }\n";
        solution.Open("App/Loader.cs", "namespace App;\n\n\npartial class Crane { }\n");
        MarkedReferences fromLater = MarkedReferences.Parse(Later.Replace("class Crane { }\n", "class ¦Crane { }\n", StringComparison.Ordinal));

        // Act
        ReferenceSearch acrossFiles = await solution.FindReferencesAsync("App/Scale.cs", Later, fromLater.Position);
        (_, ReferenceSearch inOneFile) = await FindAsync("partial class Winch { }\n\npartial class ¦Winch { }\n");

        // Assert
        FoundDefinition crane = Assert.Single(acrossFiles.Definitions);
        Assert.Equal((solution.PathOf("App/Loader.cs"), 4u, 15u), (crane.Path, crane.Line, crane.Column));
        Assert.Equal(1u, Assert.Single(inOneFile.Definitions).Line);
    }

    /// <summary>Covers FINDREF-002: code that a generator made and that is in no file is not searched.</summary>
    [Fact]
    public async Task RunAsync_WhenGeneratedCodeUsesTheSymbol_ShouldTellOnlyTheFiles()
    {
        // Act
        ReferenceSearch search = await solution.FindReferencesAsync("Models/Label.cs", "class Label", "Label");

        // Assert
        FoundPlace place = Assert.Single(search.Places);
        Assert.Equal((solution.PathOf("App/LabelNames.cs"), 6u), (place.Path, place.Line));
    }

    /// <summary>Covers FINDREF-002: each target framework of a project gives its results, under its name.</summary>
    [Fact]
    public async Task RunAsync_WhenAProjectHasSeveralTargetFrameworks_ShouldTellThePlacesOfEach()
    {
        // Arrange
        string framework = $"net{Environment.Version.Major}.0";

        // Act
        ReferenceSearch search = await solution.FindReferencesAsync("Many/Flask.cs", "class Flask", "Flask");

        // Assert
        Assert.Equal([$"Many ({framework})", $"Many ({framework}-windows)"], search.Places.Select(place => place.Project).Order(StringComparer.Ordinal));
        Assert.Single(search.Definitions);
    }

    /// <summary>Covers FINDREF-025: the limit of a line counts behind the white space at its beginning.</summary>
    [Fact]
    public async Task RunAsync_WhenALongLineIsMostlyIndentation_ShouldTellItWhole()
    {
        // Arrange
        string code = $"int Read() => count; {Comment(ReferenceSearch.MaximumCodeLength - 21)}";
        Assert.Equal(ReferenceSearch.MaximumCodeLength, code.Length);

        // Act
        (_, ReferenceSearch search) = await FindAsync($"class Use\n{{\n    int ¦count;\n{new string(' ', 600)}{code}\n}}\n");

        // Assert
        Assert.Equal(code, Assert.Single(search.Places).Code);
    }

    /// <summary>Covers FINDREF-025: the part of a long line never begins or ends inside a character.</summary>
    [Theory]
    [InlineData("whole characters", 0)]
    [InlineData("shifted by one unit", 1)]
    public async Task RunAsync_WhenALongLineHasCharactersOfTwoUnits_ShouldNotCutOne(string testCase, int shift)
    {
        // Arrange
        string clefs = string.Concat(Enumerable.Repeat("𝄞", 2_000));
        string line = $"/*{new string('x', shift)}{clefs}*/ count++; /*{clefs}*/";
        string text = $"class Use\n{{\n    int count;\n    void Go()\n    {{\n{line}\n    }}\n}}\n";
        solution.Open(UseFile, text);

        // Act
        ReferenceSearch search = await solution.FindReferencesAsync(UseFile, text, text.IndexOf("count", StringComparison.Ordinal));

        // Assert
        string code = Assert.Single(search.Places).Code;
        Assert.True(!char.IsLowSurrogate(code[0]) && !char.IsHighSurrogate(code[^1]), testCase);
        Assert.InRange(code.Length, ReferenceSearch.MaximumCodeLength - 2, ReferenceSearch.MaximumCodeLength);
    }

    /// <summary>Covers FINDREF-027: with exactly as many places as the host tells there are no more.</summary>
    [Fact]
    public async Task RunAsync_WhenThereAreAsManyPlacesAsTheLimit_ShouldNotSayThatThereAreMore()
    {
        // Arrange
        const int UsesInAMethod = 100;
        string uses = string.Concat(Enumerable.Repeat("total++;\n", UsesInAMethod));
        IEnumerable<string> methods = Enumerable.Range(0, SymbolReferences.MaximumPlaceCount / UsesInAMethod).Select(index => $"void Go{index}()\n{{\n{uses}}}\n");
        string text = $"class Use\n{{\nint total;\n{string.Concat(methods)}}}\n";

        // Act
        ReferenceSearch search = await solution.FindReferencesAsync(UseFile, text, text.IndexOf("total", StringComparison.Ordinal));

        // Assert
        Assert.Equal((SymbolReferences.MaximumPlaceCount, false), (search.Places.Count, search.HasMore));
    }

    /// <summary>Covers FINDREF-002: a file that belongs to no project is searched alone.</summary>
    [Fact]
    public async Task RunAsync_WhenTheFileIsLoose_ShouldFindThePlacesInThatFile()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        workspace.OpenDocument(Path.ChangeExtension(SampleCode.LoosePath, ".other.cs"), 1, "class Other { Shelf a; Shelf b; }\n");
        List<ReferencesFoundNotification> batches = [];
        uint position = (uint)ClassifiedText.OffsetOf(SampleCode.ShelfAndUse, "class Shelf", "Shelf");

        // Act
        FindReferencesOutcome outcome =
            await workspace.FindReferencesAsync(SampleCode.LoosePath, 1, position, new SymbolReferences(1, batches.Add), TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(new FindReferencesOutcome.Completed("Shelf", false), outcome);
        Assert.Equal(SampleCode.LoosePath, Assert.Single(batches.SelectMany(batch => batch.Places)).Path);
    }

    /// <summary>Covers FINDREF-027: what goes wrong while the places are told ends the search, and is not taken for its end.</summary>
    [Fact]
    public async Task RunAsync_WhenABatchCannotBeSent_ShouldEndWithTheError()
    {
        // Arrange
        ulong version = solution.Open(UseFile, "class Use { }\n");
        SymbolReferences references = new(1, _ => throw new IOException("nobody reads"));

        // Act
        Task<FindReferencesOutcome> finding = solution.Workspace.FindReferencesAsync(solution.PathOf(UseFile), version, 6, references, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal("nobody reads", (await Assert.ThrowsAsync<IOException>(() => finding)).Message);
    }

    private static string Comment(int length) => $"/*{new string('x', length - 4)}*/";

    private async Task<(MarkedReferences Marked, ReferenceSearch Search)> FindAsync(string code)
    {
        MarkedReferences marked = MarkedReferences.Parse(code);
        return (marked, await solution.FindReferencesAsync(UseFile, marked.Text, marked.Position));
    }

    private void AssertPlaces(string testCase, MarkedReferences marked, ReferenceSearch search)
    {
        string expected = ReferenceSearch.Describe(marked.Places);
        string actual = search.DescribePlacesIn(solution.PathOf(UseFile));
        Assert.True(expected == actual, $"{testCase}: expected\n{expected}\nbut got\n{actual}");
        Assert.Equal(marked.Places.Count, search.Places.Count);
    }
}
