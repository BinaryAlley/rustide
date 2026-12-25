using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> finds the references of a symbol and tells them (FINDREF-002, FINDREF-007, FINDREF-010 and
/// FINDREF-024 to FINDREF-027). What holds for every message is checked as it comes: see <see cref="ReferenceSearch"/>.
/// </summary>
public sealed class HostSessionFindReferencesTests(FindReferencesSolution solution) : IClassFixture<FindReferencesSolution>
{
    // More uses than four full batches hold, so that the host still has something to tell when it holds back.
    private const int ManyUses = 2_000;

    // The most places that the host tells.
    private const int PlaceLimit = 100_000;

    /// <summary>Covers FINDREF-002 and FINDREF-010: every use is found once, with what it does.</summary>
    [Theory]
    [InlineData("a field that is read", "int ¦count;\n    int Read() => «read|count» + 1;")]
    [InlineData("a local variable", "int Read()\n    {\n        int ¦total;\n        «write|total» = 1;\n        return «read|total»;\n    }")]
    [InlineData("a parameter twice in one line", "int Read(int ¦value) => «read|value» * «read|value»;")]
    [InlineData("a property", "string ¦Label { get; set; }\n    void Set() { «write|Label» = \"a\"; }\n    string Get() => this.«read|Label»;")]
    [InlineData("a property in an initializer", "string ¦Label { get; set; }\n    static Use Make() => new Use { «write|Label» = \"a\" };")]
    [InlineData("read and written at once", "int ¦count;\n    void Go() { «readWrite|count»++; --«readWrite|count»; «readWrite|count» += 2; }")]
    [InlineData("a call of a method", "void ¦Run() { }\n    void Go() { «read|Run»(); this.«read|Run»(); }")]
    [InlineData("one of two overloads", "void ¦Run(int value) { }\n    void Run(string value) { }\n    void Go() { «read|Run»(1); Run(\"a\"); }")]
    [InlineData("a method that is not called", "void ¦Run() { }\n    System.Action Later() => «name|Run»;")]
    [InlineData("nameof a field", "int ¦count;\n    string Name() => nameof(«name|count»);")]
    [InlineData("nameof a type", "class ¦Crate { }\n    string Name() => nameof(«name|Crate»);")]
    [InlineData("a type of a field, a parameter and a variable", "class ¦Crate { }\n    «other|Crate» _first;\n    void Take(«other|Crate» crate) { «other|Crate» other; }")]
    [InlineData("a type in other places", "class ¦Crate { }\n    System.Type Type() => typeof(«other|Crate»);\n    System.Collections.Generic.List<«other|Crate»> _all;")]
    [InlineData("a type that is created", "class ¦Crate { public Crate() { } }\n    «other|Crate» _first = new «constructor|Crate»();")]
    [InlineData("comments and strings", "int ¦count; // count\n    /* count */ string Text() => \"count\" + $\"count {«read|count»}\";")]
    [InlineData("behind characters of several units", "int ¦count;\n    string Text() => \"é𝄞\" + «read|count»;")]
    public async Task RunAsync_WhenASymbolIsUsed_ShouldTellEachUseWithItsKind(string testCase, string members)
    {
        // Arrange
        MarkedReferences marked = InClass(members);

        // Act
        ReferenceSearch search = await solution.FindAsync(marked);

        // Assert
        AssertPlaces(testCase, marked, search);
        Assert.False(search.HasMore, testCase);
    }

    /// <summary>Covers FINDREF-001 and FINDREF-002: the search is the same from the declaration and from a use.</summary>
    [Fact]
    public async Task RunAsync_WhenTheCaretIsAtAUse_ShouldFindWhatTheDeclarationFinds()
    {
        // Arrange
        MarkedReferences atDeclaration = InClass("int ¦count;\n    int Read() => «read|count» + «read|count»;");
        MarkedReferences atUse = InClass("int count;\n    int Read() => «read|count» + «read|¦count»;");

        // Act
        ReferenceSearch fromDeclaration = await solution.FindAsync(atDeclaration);
        ReferenceSearch fromUse = await solution.FindAsync(atUse);

        // Assert
        AssertPlaces("the declaration", atDeclaration, fromDeclaration);
        AssertPlaces("a use", atUse, fromUse);
        Assert.Equal("count", fromDeclaration.Symbol);
        Assert.Equal(fromDeclaration.Symbol, fromUse.Symbol);
        Assert.Equal(fromDeclaration.Definitions.Select(Header).Order(), fromUse.Definitions.Select(Header).Order());
    }

    /// <summary>Covers FINDREF-002, FINDREF-007 and FINDREF-025: the uses of a constructor stand under it, and not under the type as well.</summary>
    [Fact]
    public async Task RunAsync_WhenATypeIsCreated_ShouldTellItUnderTheConstructorOnly()
    {
        // Arrange
        MarkedReferences marked = MarkedReferences.Parse(
            "class ¦Basket\n{\n    public Basket(string label) { }\n}\n\nclass Use\n{\n    «other|Basket» _first = new «constructor|Basket»(\"a\");\n}\n");

        // Act
        ReferenceSearch search = await solution.FindAsync(marked);

        // Assert
        AssertPlaces("a type and its constructor", marked, search);
        FoundDefinition type = search.DefinitionOf(search.Places.Single(place => place.Kind == "other"));
        FoundDefinition constructor = search.DefinitionOf(search.Places.Single(place => place.Kind == "constructor"));
        Assert.Equal(("class Basket", 1u, 7u), (type.Code, type.Line, type.Column));
        Assert.Equal(("Basket.Basket(string)", 3u, 12u), (constructor.Code, constructor.Line, constructor.Column));
        Assert.All([type, constructor], definition => Assert.Equal(solution.UsePath, definition.Path));
        Assert.Equal("Basket", search.Symbol);
    }

    /// <summary>Covers FINDREF-007, FINDREF-025 and GODEF-015: the code of a definition, in the parts that it is colored by.</summary>
    [Fact]
    public async Task RunAsync_WhenADefinitionIsTold_ShouldTellItsCodeInColoredParts()
    {
        // Act
        ReferenceSearch ofType = await solution.FindAsync(MarkedReferences.Parse("class ¦Basket\n{\n    public string Label { get; set; }\n}\n"));
        ReferenceSearch ofProperty = await solution.FindAsync(MarkedReferences.Parse("class Basket\n{\n    public string ¦Label { get; set; }\n}\n"));

        // Assert
        Assert.Equal([new FoundPart("class", "keyword"), new FoundPart(" ", null), new FoundPart("Basket", "type.class")], DeclaredAt(ofType, 1, 7).Parts);
        FoundDefinition property = DeclaredAt(ofProperty, 3, 19);
        Assert.Equal("string Basket.Label { get; set; }", property.Code);
        Assert.Contains(new FoundPart("Basket", "type.class"), property.Parts);
    }

    /// <summary>Covers FINDREF-025: the icon of a definition is the name that the completion list has for its kind.</summary>
    [Theory]
    [InlineData("class", "class ¦A;")]
    [InlineData("class", "record ¦A;")]
    [InlineData("structure", "struct ¦A;")]
    [InlineData("structure", "record struct ¦A;")]
    [InlineData("interface", "interface ¦A;")]
    [InlineData("enum", "enum ¦A { One }")]
    [InlineData("enumMember", "enum A { ¦One }")]
    [InlineData("delegate", "delegate void ¦A();")]
    [InlineData("constant", "class A { const int ¦One = 1; }")]
    [InlineData("field", "class A { int ¦one; }")]
    [InlineData("event", "class A { event System.Action ¦One; }")]
    [InlineData("property", "class A { int ¦One { get; } }")]
    [InlineData("method", "class A { void ¦One() { } }")]
    [InlineData("extensionMethod", "static class A { static void ¦One(this string text) { } }")]
    [InlineData("localOrParameter", "class A { void One(int ¦value) { } }")]
    [InlineData("localOrParameter", "class A { void One() { int ¦value; } }")]
    public async Task RunAsync_WhenADefinitionIsTold_ShouldTellItsIcon(string icon, string code)
    {
        // Arrange
        MarkedReferences marked = MarkedReferences.Parse(code);

        // Act
        ReferenceSearch search = await solution.FindAsync(marked);

        // Assert
        Assert.Equal(icon, DeclaredAt(search, 1, (uint)marked.Position + 1).Icon);
    }

    /// <summary>Covers FINDREF-002: the members that belong together are found from each of them, each under its own heading.</summary>
    [Theory]
    [InlineData("an interface, from its member", "interface IArea { int ¦Size(); }\n\nclass Disc : IArea { public int Size() => 1; }\n")]
    [InlineData("an interface, from the class", "interface IArea { int Size(); }\n\nclass Disc : IArea { public int ¦Size() => 1; }\n")]
    [InlineData("an override, from the base", "abstract class IArea { public abstract int ¦Size(); }\n\nclass Disc : IArea { public override int Size() => 1; }\n")]
    [InlineData("an override, from the override", "abstract class IArea { public abstract int Size(); }\n\nclass Disc : IArea { public override int ¦Size() => 1; }\n")]
    public async Task RunAsync_WhenMembersBelongTogether_ShouldTellTheUsesOfEach(string testCase, string types)
    {
        // Arrange
        MarkedReferences marked = MarkedReferences.Parse(types + "\nclass Use { int Sum(IArea area, Disc disc) => area.«read|Size»() + disc.«read|Size»(); }\n");

        // Act
        ReferenceSearch search = await solution.FindAsync(marked);

        // Assert
        AssertPlaces(testCase, marked, search);
        uint?[] lines = [.. search.Places.OrderBy(place => place.StartColumn).Select(place => search.DefinitionOf(place).Line)];
        Assert.Equal([1u, 3u], lines);
    }

    /// <summary>Covers FINDREF-002 and FINDREF-025: every project of the solution is searched, also files that are not open.</summary>
    [Fact]
    public async Task RunAsync_WhenOtherProjectsUseTheSymbol_ShouldFindTheUsesInTheirFiles()
    {
        // Act
        ReferenceSearch search = await solution.FindOnDiskAsync("Core/Barrel.cs", "class Barrel", "Barrel");

        // Assert
        (string, string, string)[] expected =
        [
            ("App", solution.PathOf("App/Market.cs"), "7:5-11 other\n8:15-21 other\n8:28-34 other"),
            ("Core", solution.PathOf("Core/Barrel.cs"), "5:12-18 other"),
        ];
        Assert.Equal(expected, search.Places.GroupBy(place => (place.Project, place.Path)).Select(file => (file.Key.Project, file.Key.Path, search.DescribePlacesIn(file.Key.Path))).Order());
    }

    /// <summary>Covers FINDREF-002: the text of an open file counts as it is in the editor, and not as it is on disk.</summary>
    [Fact]
    public async Task RunAsync_WhenAnotherOpenFileIsNotSaved_ShouldSearchItsText()
    {
        // Arrange
        MarkedReferences unsaved = MarkedReferences.Parse("using Core;¦\n\nnamespace App;\n\ninternal class Pantry\n{\n    int _size;\n    «other|Jar» _first;\n    «other|Jar» _second;\n}\n");
        await solution.OpenAsync(solution.PathOf("App/Pantry.cs"), unsaved.Text);

        // Act
        ReferenceSearch search = await solution.FindOnDiskAsync("Core/Jar.cs", "class Jar", "Jar");

        // Assert
        Assert.Equal(ReferenceSearch.Describe(unsaved.Places), search.DescribePlacesIn(solution.PathOf("App/Pantry.cs")));
        Assert.Equal(unsaved.Places.Count, search.Places.Count);
    }

    /// <summary>Covers the edge case of a file that belongs to two projects.</summary>
    [Fact]
    public async Task RunAsync_WhenAFileBelongsToTwoProjects_ShouldTellItsUsesUnderBoth()
    {
        // Act
        ReferenceSearch search = await solution.FindOnDiskAsync("Shared/Token.cs", "class Token", "Token");

        // Assert
        Assert.Equal([("App", 7u, 5u), ("Linked", 7u, 5u)], search.Places.Select(place => (place.Project, place.Line, place.StartColumn)).Order());
    }

    /// <summary>Covers FINDREF-002 and FINDREF-025: a type of a library is searched too, and has no place of its own.</summary>
    [Fact]
    public async Task RunAsync_WhenTheSymbolIsOfALibrary_ShouldFindItsUsesInTheSolution()
    {
        // Arrange
        MarkedReferences marked = MarkedReferences.Parse("using System.Text;\n\nclass Use\n{\n    «other|¦StringBuilder» _first;\n    «other|StringBuilder» _second;\n}\n");

        // Act
        ReferenceSearch search = await solution.FindAsync(marked);

        // Assert
        AssertPlaces("a library", marked, search);
        Assert.Equal("StringBuilder", search.Symbol);
        Assert.All(search.Definitions, definition => Assert.Equal((null, null, null), (definition.Path, definition.Line, definition.Column)));
    }

    /// <summary>Covers FINDREF-012, FINDREF-025 and FINDREF-027: a symbol that nothing uses is told, with its short name.</summary>
    [Theory]
    [InlineData("a type", "Crate", "class ¦Crate;")]
    [InlineData("a generic type", "Crate", "class ¦Crate<T>;")]
    [InlineData("a method", "Run", "class Use { void ¦Run(int first, string second) { } }")]
    [InlineData("a property", "Label", "class Use { string ¦Label { get; } }")]
    public async Task RunAsync_WhenNothingUsesTheSymbol_ShouldTellItWithoutPlaces(string testCase, string name, string code)
    {
        // Arrange
        MarkedReferences marked = MarkedReferences.Parse(code);

        // Act
        ReferenceSearch search = await solution.FindAsync(marked);

        // Assert
        AssertPlaces(testCase, marked, search);
        Assert.Equal((name, false), (search.Symbol, search.HasMore));
        Assert.Equal(solution.UsePath, DeclaredAt(search, 1, (uint)marked.Position + 1).Path);
    }

    /// <summary>Covers FINDREF-012 and FINDREF-027: where no symbol is, the search is completed with nothing.</summary>
    [Theory]
    [InlineData("an empty text", "¦")]
    [InlineData("an empty line", "class Use { }\n¦\n")]
    [InlineData("a comment", "// Use ¦here\nclass Use { }\n")]
    [InlineData("a string", "class Use { string text = \"Use ¦here\"; }\n")]
    [InlineData("the end of the text", "class Use { }\n¦")]
    public async Task RunAsync_WhenNoSymbolIsAtThePosition_ShouldCompleteWithNothing(string testCase, string code)
    {
        // Act
        ReferenceSearch search = await solution.FindAsync(MarkedReferences.Parse(code));

        // Assert
        Assert.True((search.Symbol, search.HasMore) == ("", false), testCase);
        Assert.Equal((0, 0), (search.Definitions.Count, search.Places.Count));
    }

    /// <summary>Covers FINDREF-008 and FINDREF-025: the code of a place is its line without the white space before it, whatever that and the line ending are.</summary>
    [Theory]
    [InlineData("spaces", "        ", "\n")]
    [InlineData("tabs", "\t\t", "\n")]
    [InlineData("both, with carriage returns", " \t ", "\r\n")]
    [InlineData("nothing", "", "\n")]
    public async Task RunAsync_WhenALineIsIndented_ShouldTellItsCodeWithoutTheIndentation(string testCase, string indentation, string lineEnding)
    {
        // Arrange
        const string Code = "string Text() => \"é𝄞\" + total;";
        string text = $"class Use\n{{\n    int total;\n{indentation}{Code}\n}}\n".Replace("\n", lineEnding, StringComparison.Ordinal);

        // Act
        ReferenceSearch search = await solution.FindAsync(solution.UsePath, text, text.IndexOf("total", StringComparison.Ordinal));

        // Assert
        FoundPlace place = Assert.Single(search.Places);
        int start = Code.IndexOf("total", StringComparison.Ordinal);
        Assert.True(place.Code == Code, $"{testCase}: {place.Code}");
        Assert.Equal(((uint)start, (uint)start + 5), (place.CodeStart, place.CodeEnd));
        Assert.Equal((4u, (uint)(indentation.Length + start + 1)), (place.Line, place.StartColumn));
    }

    /// <summary>Covers FINDREF-008 and FINDREF-025: the parts of the code have the colors that the editor gives them.</summary>
    [Fact]
    public async Task RunAsync_WhenAPlaceIsTold_ShouldColorItsCode()
    {
        // Act
        ReferenceSearch search = await solution.FindAsync(InClass("class ¦Crate { }\n    private «other|Crate» _first;"));

        // Assert
        FoundPlace place = Assert.Single(search.Places);
        Assert.Contains(place.Parts, part => part is { Text: "private", Classification: "keyword" });
        Assert.Contains(place.Parts, part => part is { Text: "Crate", Classification: "type.class" });
    }

    /// <summary>Covers FINDREF-025: of a long line the 1,000 code units around the name are told, and a line of 1,000 whole.</summary>
    [Theory]
    [InlineData("exactly the limit", 498, 499)]
    [InlineData("one more than the limit", 499, 499)]
    [InlineData("the name at the beginning", 4, 5_000)]
    [InlineData("the name in the middle", 5_000, 5_000)]
    [InlineData("the name at the end", 5_000, 7)]
    [InlineData("a line of a megabyte", 524_288, 524_288)]
    public async Task RunAsync_WhenALineIsLong_ShouldTellThePartAroundTheName(string testCase, int before, int after)
    {
        // Arrange
        string line = $"{Comment(before)}one++{Comment(after - 3)};";
        string text = $"class Use\n{{\n    int one;\n    void Go()\n    {{\n{line}\n    }}\n}}\n";
        Assert.Equal(before + 3 + after, line.Length);

        // Act
        ReferenceSearch search = await solution.FindAsync(solution.UsePath, text, text.IndexOf("one", StringComparison.Ordinal));

        // Assert
        FoundPlace place = Assert.Single(search.Places);
        Assert.True(place.Code.Length == ReferenceSearch.MaximumCodeLength, $"{testCase}: {place.Code.Length} code units");
        Assert.Equal((uint)before + 1, place.StartColumn);
    }

    /// <summary>
    /// Covers FINDREF-026: with four batches that nobody has taken the host holds back, goes on by as many as were taken, and tells everything in the end.
    /// While it holds back it answers other requests.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenBatchesAreNotTaken_ShouldHoldBackUntilTheyAre()
    {
        // Arrange
        (ReferenceSearch search, string _) = await StartManyAsync();

        // Act
        await ReceiveBatchesAsync(search, 4);
        await solution.AssertNothingComesAsync();
        await solution.TakeAsync(search, 1);
        await ReceiveBatchesAsync(search, 1);
        await solution.AssertNothingComesAsync();
        await solution.TakeAsync(search, 4);
        await solution.FinishAsync(search);

        // Assert
        Assert.False(search.HasMore);
        Assert.Equal(ManyUses, search.Places.Select(place => place.Line).Distinct().Count());
        Assert.Equal(ManyUses, search.Places.Count);
        await solution.AssertNothingComesAsync();
    }

    /// <summary>Covers FINDREF-024 and FINDREF-026: a cancelled search ends at once, is answered once and tells nothing more, and the next one is as usual.</summary>
    [Fact]
    public async Task RunAsync_WhenASearchIsCancelled_ShouldEndItAndTellNothingMore()
    {
        // Arrange: while the host holds back, the search cannot have ended by itself.
        (ReferenceSearch search, string text) = await StartManyAsync();
        await ReceiveBatchesAsync(search, 4);
        string cancellation = FindReferencesSolution.CancellationLine(search.RequestId);

        // Act
        await solution.Host.SendAsync($"{cancellation}\n{cancellation}");
        bool isBatch = await solution.ReceiveAsync(search);

        // Assert
        Assert.False(isBatch, "a batch came behind the cancellation");
        Assert.Equal("""{"kind":"cancelled"}""", search.Outcome?.ToJsonString());
        await solution.TakeAsync(search, 4);
        await solution.AssertNothingComesAsync();
        ReferenceSearch next = await solution.FindAsync(solution.UsePath, text, text.IndexOf("total", StringComparison.Ordinal));
        Assert.Equal(ManyUses, next.Places.Count);
    }

    /// <summary>Covers FINDREF-005 and FINDREF-024: a search goes on in the texts that it began with when a text changes.</summary>
    [Fact]
    public async Task RunAsync_WhenATextChangesDuringASearch_ShouldGoOnInTheTextsOfItsBeginning()
    {
        // Arrange
        (ReferenceSearch search, string text) = await StartManyAsync();
        await ReceiveBatchesAsync(search, 4);

        // Act
        await solution.Host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "documentChangedNotification",
            body = new { path = solution.UsePath, version = solution.NextNumber(), changes = new[] { new { start = 0, end = text.Length, text = "class Use;\n" } } },
        }));
        await solution.TakeAsync(search, 4);
        await solution.FinishAsync(search);

        // Assert
        Assert.Equal(ManyUses, search.Places.Select(place => place.Line).Distinct().Count());
        Assert.False(search.HasMore);
    }

    /// <summary>Covers FINDREF-026: that batches were taken which nobody sent, or more than there were, does not end the host or the search.</summary>
    [Fact]
    public async Task RunAsync_WhenMoreBatchesAreTakenThanWereSent_ShouldGoOn()
    {
        // Arrange
        (ReferenceSearch search, string _) = await StartManyAsync();

        // Act
        await solution.Host.SendAsync(FindReferencesSolution.TakenLine(ulong.MaxValue, uint.MaxValue));
        await solution.TakeAsync(search, uint.MaxValue);
        await solution.TakeAsync(search, uint.MaxValue);
        await solution.FinishAsync(search);

        // Assert
        Assert.Equal(ManyUses, search.Places.Count);
    }

    /// <summary>Covers FINDREF-027 and the edge case of very many results: the host stops after 100,000 places and says that there are more.</summary>
    [Fact]
    public async Task RunAsync_WhenThereAreMorePlacesThanTheLimit_ShouldStopAndSaySo()
    {
        // Arrange: the uses are in many short methods, as in code that people write.
        const int UsesInAMethod = 100;
        string uses = string.Concat(Enumerable.Repeat("total++;\n", UsesInAMethod));
        IEnumerable<string> methods = Enumerable.Range(0, (PlaceLimit / UsesInAMethod) + 1).Select(index => $"void Go{index}()\n{{\n{uses}}}\n");
        string text = $"class Use\n{{\nint total;\n{string.Concat(methods)}}}\n";

        // Act
        ReferenceSearch search = await solution.FindAsync(solution.UsePath, text, text.IndexOf("total", StringComparison.Ordinal));

        // Assert
        Assert.True(search.HasMore);
        Assert.Equal(PlaceLimit, search.Places.Count);
        Assert.Equal(PlaceLimit, search.Places.Select(place => place.Line).Distinct().Count());
    }

    /// <summary>Covers FINDREF-027: a position outside the text, which has 21 units, or inside its character of two units at 2 is answered as failed.</summary>
    [Theory]
    [InlineData("behind the text", 22L)]
    [InlineData("the largest position", 4_294_967_295L)]
    [InlineData("inside a character", 3L)]
    public async Task RunAsync_WhenThePositionMakesNoSense_ShouldAnswerFailedAndGoOn(string testCase, long position)
    {
        // Arrange
        const string Text = "/*𝄞*/ class Use { }\n";
        Assert.Equal(21, Text.Length);
        ulong version = await solution.OpenAsync(solution.UsePath, Text);

        // Act
        ReferenceSearch search = await solution.FinishAsync(await solution.StartAsync(solution.UsePath, version, position));

        // Assert
        JsonNode? outcome = search.Outcome;
        Assert.True(outcome?["kind"]?.GetValue<string>() == "failed", $"{testCase}: {outcome?.ToJsonString()}");
        Assert.Equal(["kind", "message"], outcome!.AsObject().Select(property => property.Key));
        Assert.False(string.IsNullOrWhiteSpace(outcome["message"]?.GetValue<string>()), testCase);
        Assert.Equal((0, 0), (search.Definitions.Count, search.Places.Count));
        Assert.Equal("Use", (await solution.FinishAsync(await solution.StartAsync(solution.UsePath, version, 13))).Symbol);
    }

    /// <summary>Covers FINDREF-027: a version that the host does not have, older or newer, and a document that is not open are answered as cancelled.</summary>
    [Fact]
    public async Task RunAsync_WhenTheHostDoesNotHaveTheText_ShouldAnswerCancelled()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, "class Use { }\n");
        (string Case, string Path, ulong Version)[] cases =
        [
            ("the version before", solution.UsePath, version - 1),
            ("a version that is still to come", solution.UsePath, version + 1_000_000),
            ("a document that is not open", solution.PathOf("App/Missing.cs"), version),
        ];

        foreach ((string testCase, string path, ulong asked) in cases)
        {
            // Act
            ReferenceSearch search = await solution.FinishAsync(await solution.StartAsync(path, asked, 6));

            // Assert
            Assert.True(search.Outcome?.ToJsonString() == """{"kind":"cancelled"}""", $"{testCase}: {search.Outcome?.ToJsonString()}");
            Assert.Equal(0, search.BatchCount);
        }
    }

    // Returns a file whose class `Use` has `members`, the first of which is indented already.
    private static MarkedReferences InClass(string members) => MarkedReferences.Parse($"namespace App;\n\ninternal class Use\n{{\n    {members}\n}}\n");

    // Returns a comment of `length` characters.
    private static string Comment(int length) => $"/*{new string('x', length - 4)}*/";

    private static (string Code, string Icon, string? Path) Header(FoundDefinition definition) => (definition.Code, definition.Icon, definition.Path);

    // Returns the definition whose name is at `line` and `column` of the file that is searched from.
    private static FoundDefinition DeclaredAt(ReferenceSearch search, uint line, uint column) =>
        Assert.Single(search.Definitions, definition => definition.Line == line && definition.Column == column);

    // Checks that the search found the marked places and no others.
    private void AssertPlaces(string testCase, MarkedReferences marked, ReferenceSearch search)
    {
        string expected = ReferenceSearch.Describe(marked.Places);
        string actual = search.DescribePlacesIn(solution.UsePath);
        Assert.True(expected == actual, $"{testCase}: expected\n{expected}\nbut got\n{actual}");
        Assert.All(search.Places, place => Assert.Equal((solution.UsePath, "App"), (place.Path, place.Project)));
    }

    // Starts a search for a field that is used on many lines, and returns it with the text.
    private async Task<(ReferenceSearch Search, string Text)> StartManyAsync()
    {
        string text = $"class Use\n{{\nint total;\nvoid Go()\n{{\n{string.Concat(Enumerable.Repeat("total++;\n", ManyUses))}}}\n}}\n";
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        return (await solution.StartAsync(solution.UsePath, version, text.IndexOf("total", StringComparison.Ordinal)), text);
    }

    // Receives `count` batches of `search` without taking them.
    private async Task ReceiveBatchesAsync(ReferenceSearch search, int count)
    {
        for (int batch = 0; batch < count; batch++)
        {
            Assert.True(await solution.ReceiveAsync(search), $"the search ended with {search.Places.Count} places before the host held back");
        }
    }
}
