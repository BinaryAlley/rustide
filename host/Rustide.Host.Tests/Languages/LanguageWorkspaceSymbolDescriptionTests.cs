using System.Text.RegularExpressions;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.DescribeSymbolAsync"/> (specs/editor/symbol-information.md).
/// <see cref="CompletionCode.Caret"/> marks the position asked about. Roslyn's own wording is compared only in part.
/// </summary>
public sealed class LanguageWorkspaceSymbolDescriptionTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    /// <summary>Stands for documentation that depends on the installed reference files, so it is not compared.</summary>
    private const string AnyDocumentation = "*";

    private const string DocumentedMethod = """
        class Shelf;
        class Use
        {
            /// <summary>Takes a <see cref="Shelf"/> or <see langword="null"/>.</summary>
            void A$$dd(Shelf shelf) { }
        }
        """;

    private static uint ShelfPosition => (uint)ClassifiedText.OffsetOf(SampleCode.ShelfAndUse, "class Shelf", "Shelf");

    [Theory]
    [InlineData("field", "interface IShelf;\nclass Bin\n{\n    /// <summary>Where it is.</summary>\n    readonly IShelf _sh$$elf;\n}", "field", "private", "(field)", "IShelf Bin._shelf", "Where it is.")]
    [InlineData("property", "class Shelf { public int Co$$unt { get; set; } }", "property", "public", "int Shelf.Count", "get;", null)]
    [InlineData("method with overloads, at a use", "class Shelf\n{\n    /// <summary>Adds by size.</summary>\n    protected void Add(int size) { }\n    void Add(string name) { }\n    void Fill() { A$$dd(1); }\n}", "method", "protected", "void Shelf.Add(int size)", "+ 1 overload", "Adds by size.")]
    [InlineData("async method", "using System.Threading.Tasks;\nclass Shelf\n{\n    /// <summary>Adds one.</summary>\n    public async Task<bool> Add$$Async(string name) { await Task.Yield(); return true; }\n}", "method", "public", "(awaitable)", "Task<bool> Shelf.AddAsync(string name)", "Adds one.")]
    [InlineData("constructor", "class Shelf\n{\n    /// <summary>Makes one.</summary>\n    public Sh$$elf(int size) { }\n}", "method", "public", "Shelf.Shelf(int size)", "Shelf", "Makes one.")]
    [InlineData("class", "namespace Tools\n{\n    /// <summary>Holds things.</summary>\n    class Sh$$elf { }\n}", "class", "internal", "class", "Tools.Shelf", "Holds things.")]
    [InlineData("interface", "namespace Tools { public interface ISh$$elf { } }", "interface", "public", "interface", "Tools.IShelf", null)]
    [InlineData("parameter", "class Shelf\n{\n    /// <summary>Adds one.</summary>\n    /// <param name=\"name\">What it is called.</param>\n    void Add(string na$$me) { }\n}", "localOrParameter", null, "(parameter)", "string name", "What it is called.")]
    [InlineData("local", "class Shelf { void Add() { int co$$unt = 1; count++; } }", "localOrParameter", null, "(local variable)", "int count", null)]
    [InlineData("type parameter", "/// <summary>Holds things.</summary>\n/// <typeparam name=\"T\">What is in it.</typeparam>\nclass Bin<$$T> { }", "other", null, "T", "in Bin<T>", "What is in it.")]
    [InlineData("symbol of .NET", "using System;\nclass Use { void Say() { Console.Wr$$ite(1); } }", "method", "public", "void Console.Write(int value)", "overloads", AnyDocumentation)]
    [InlineData("name in a documentation comment", "/// <summary>Holds things.</summary>\nclass Shelf;\n/// <summary>See <see cref=\"Sh$$elf\"/>.</summary>\nclass Use;", "class", "internal", "class", "Shelf", "Holds things.")]
    [InlineData("name after a character outside the basic plane", "/* é𝄞 */ class Sh$$elf;", "class", "internal", "class", "Shelf", null)]
    public async Task DescribeSymbolAsync_WhenANameIsAtThePosition_ShouldDescribeItsSymbol(
        string symbol,
        string marked,
        string entryKind,
        string? accessibility,
        string signatureStart,
        string signaturePiece,
        string? documentation)
    {
        // Act
        SymbolDescription description = await DescribeAsync(marked);

        // Assert
        string testCase = $"SYMINFO-010, SYMINFO-011, SYMINFO-041 {symbol}";
        Assert.True(
            (description.EntryKind, description.Accessibility) == (entryKind, accessibility),
            $"{testCase}: got kind {description.EntryKind ?? "null"}, accessibility {description.Accessibility ?? "null"}");
        string signature = TextOf(description.Sections[0]);
        Assert.True(signature.StartsWith(signatureStart, StringComparison.Ordinal), $"{testCase}: `{signature}` should start with `{signatureStart}`");
        Assert.True(signature.Contains(signaturePiece, StringComparison.Ordinal), $"{testCase}: `{signature}` should contain `{signaturePiece}`");
        if (documentation != AnyDocumentation)
        {
            string? found = description.Sections.Where(section => section.Kind == DescriptionSectionKind.Documentation).Select(TextOf).SingleOrDefault();
            Assert.True(found == documentation, $"{testCase}: documentation `{found}` should be `{documentation}`");
        }
    }

    [Theory]
    [InlineData("SYMINFO-012 returned value", "class Use\n{\n    /// <summary>Tries it.</summary>\n    /// <returns>Whether it fits.</returns>\n    bool T$$ry() => true;\n}", "more", @"^Returns:\n Whether it fits\.$")]
    [InlineData("SYMINFO-012 exception", "class Use\n{\n    /// <summary>Tries it.</summary>\n    /// <exception cref=\"System.InvalidOperationException\">Never.</exception>\n    bool T$$ry() => true;\n}", "more", "InvalidOperationException")]
    [InlineData("SYMINFO-012 name that may be null", "#nullable enable\nclass Use { int Measure(string? name) { return na$$me.Length; } }", "more", "name.*may be null")]
    [InlineData("SYMINFO-012 name that is not null", "#nullable enable\nclass Use { int Measure(string name) { return na$$me.Length; } }", "more", "name.*not null")]
    [InlineData("SYMINFO-012 captured variable", "class Use { void Run() { int count = 0; void A$$dd() { count++; } Add(); } }", "more", @"captured[\s\S]*count")]
    [InlineData("SYMINFO-012 type parameter", "class Bin<T> { }\nclass Use { B$$in<int> _bin; }", "more", @"T\s+is\s+int")]
    [InlineData("SYMINFO-013 remarks", "/// <summary>Holds things.</summary>\n/// <remarks>Kept cool.</remarks>\nclass Sh$$elf;", "remarks", @"^Kept cool\.$")]
    public async Task DescribeSymbolAsync_WhenMoreIsKnown_ShouldTellItInOneSectionOfItsOwn(string part, string marked, string sectionKind, string pattern)
    {
        // Act
        SymbolDescription description = await DescribeAsync(marked);

        // Assert
        string[] kinds = [.. description.Sections.Where(section => Regex.IsMatch(TextOf(section), pattern)).Select(section => section.Kind)];
        string sections = string.Join("; ", description.Sections.Select(section => $"{section.Kind} `{TextOf(section)}`"));
        Assert.True(kinds is [string kind] && kind == sectionKind, $"{part}: `{pattern}` should match one section, of kind {sectionKind}, in {sections}");
    }

    [Theory]
    [InlineData("keyword of the signature", "signature", "void", "keyword")]
    [InlineData("type of the signature", "signature", "Shelf", "type.class")]
    [InlineData("parameter of the signature", "signature", "shelf", "variable.parameter")]
    [InlineData("type the comment refers to", "documentation", "Shelf", "type.class")]
    [InlineData("keyword the comment refers to", "documentation", "null", "keyword")]
    [InlineData("words of the comment", "documentation", "Takes a", null)]
    public async Task DescribeSymbolAsync_WhenAPieceIsCode_ShouldClassifyItAsCode(string piece, string sectionKind, string text, string? classification)
    {
        // Act
        SymbolDescription description = await DescribeAsync(DocumentedMethod);

        // Assert
        DescriptionSection section = Assert.Single(description.Sections, candidate => candidate.Kind == sectionKind);
        DescriptionPart[] parts = [.. section.Parts.Where(part => part.Text.Trim() == text)];
        Assert.True(
            parts.Length > 0 && parts.All(part => part.Classification == classification),
            $"SYMINFO-010, SYMINFO-011 {piece}: `{text}` should be {classification ?? "plain"} in {string.Join(", ", section.Parts)}");
    }

    [Theory]
    [InlineData("a comment", "// the She$$lf\nclass Shelf;")]
    [InlineData("white space", "class  $$  Shelf;")]
    [InlineData("the end of the file", "class Shelf;\n\n$$")]
    [InlineData("an empty text", "$$")]
    public async Task DescribeSymbolAsync_WhenNothingIsAtThePosition_ShouldReturnNoDescription(string place, string marked)
    {
        // Arrange
        OpenedText opened = solution.Open(marked);

        // Act
        DescribeSymbolOutcome outcome =
            await solution.Workspace.DescribeSymbolAsync(solution.DocumentPath, opened.Version, opened.Position, TestContext.Current.CancellationToken);

        // Assert
        Assert.True(outcome is DescribeSymbolOutcome.Described { Description: null }, $"SYMINFO-040 {place}: got {outcome}");
    }

    /// <summary>Covers SYMINFO-004 and SYMINFO-040: in a loose file, and in its text as it is now, which no file has.</summary>
    [Fact]
    public async Task DescribeSymbolAsync_WhenALooseDocumentChanged_ShouldDescribeTheSymbolInTheNewText()
    {
        // Arrange
        const string added = "/// <summary>New words.</summary>\n";
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        Assert.True(workspace.ChangeDocument(SampleCode.LoosePath, 2, [new DocumentChange(0, 0, added)]));
        uint start = (uint)added.Length + ShelfPosition;

        // Act
        DescribeSymbolOutcome outcome = await DescribeLooseAsync(workspace, 2, start);

        // Assert
        SymbolDescription description = DescriptionOf(outcome);
        Assert.Equal((start, start + (uint)"Shelf".Length), (description.Start, description.End));
        Assert.Equal("New words.", TextOf(Assert.Single(description.Sections, section => section.Kind == DescriptionSectionKind.Documentation)));
    }

    [Theory]
    [InlineData("older than the document's", 1UL, true)]
    [InlineData("newer than the document's", 3UL, true)]
    [InlineData("of a path that is not open", 2UL, false)]
    public async Task DescribeSymbolAsync_WhenTheHostDoesNotHaveTheVersion_ShouldReturnCancelled(string versionKind, ulong version, bool isOpen)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        if (isOpen)
        {
            workspace.OpenDocument(SampleCode.LoosePath, 2, SampleCode.ShelfAndUse);
        }

        // Act
        DescribeSymbolOutcome outcome = await DescribeLooseAsync(workspace, version, ShelfPosition);

        // Assert
        Assert.True(outcome is DescribeSymbolOutcome.Cancelled, $"SYMINFO-004 version {versionKind}: got {outcome}");
    }

    /// <summary>Covers SYMINFO-040.</summary>
    [Theory]
    [InlineData(1U)]
    [InlineData(uint.MaxValue)]
    public async Task DescribeSymbolAsync_WhenThePositionIsBehindTheEnd_ShouldReturnFailed(uint distance)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        uint position = (uint)Math.Min(uint.MaxValue, (ulong)SampleCode.ShelfAndUse.Length + distance);

        // Act
        DescribeSymbolOutcome outcome = await DescribeLooseAsync(workspace, 1, position);

        // Assert
        Assert.NotEmpty(Assert.IsType<DescribeSymbolOutcome.Failed>(outcome).Message);
    }

    /// <summary>Covers SYMINFO-004 and SYMINFO-040.</summary>
    [Fact]
    public async Task DescribeSymbolAsync_WhenTheRequestIsAlreadyCancelled_ShouldReturnCancelled()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse);
        using CancellationTokenSource cancellation = new();
        await cancellation.CancelAsync();

        // Act
        DescribeSymbolOutcome outcome = await workspace.DescribeSymbolAsync(SampleCode.LoosePath, 1, ShelfPosition, cancellation.Token);

        // Assert
        Assert.IsType<DescribeSymbolOutcome.Cancelled>(outcome);
    }

    private static Task<DescribeSymbolOutcome> DescribeLooseAsync(LanguageWorkspace workspace, ulong version, uint position) =>
        workspace.DescribeSymbolAsync(SampleCode.LoosePath, version, position, TestContext.Current.CancellationToken);

    /// <summary>Returns the text of a section with every run of spaces as one, since Roslyn also uses spaces that do not break.</summary>
    private static string TextOf(DescriptionSection section) =>
        Regex.Replace(string.Concat(section.Parts.Select(part => part.Text)).ReplaceLineEndings("\n"), @"[^\S\n]+", " ");

    private static SymbolDescription DescriptionOf(DescribeSymbolOutcome outcome)
    {
        SymbolDescription? description = Assert.IsType<DescribeSymbolOutcome.Described>(outcome).Description;
        Assert.NotNull(description);
        return description;
    }

    private static bool IsInName(char character) => char.IsLetterOrDigit(character) || character == '_';

    /// <summary>
    /// Describes the name around the caret mark, and asserts what SYMINFO-041 says of every description: the range is that of the
    /// name, the signature is the first section, and no section is empty or begins or ends with a line break.
    /// </summary>
    private async Task<SymbolDescription> DescribeAsync(string marked)
    {
        OpenedText opened = solution.Open(marked);
        DescribeSymbolOutcome outcome =
            await solution.Workspace.DescribeSymbolAsync(solution.DocumentPath, opened.Version, opened.Position, TestContext.Current.CancellationToken);

        SymbolDescription description = DescriptionOf(outcome);
        int start = (int)opened.Position;
        while (start > 0 && IsInName(opened.Text[start - 1]))
        {
            start--;
        }

        int end = (int)opened.Position;
        while (end < opened.Text.Length && IsInName(opened.Text[end]))
        {
            end++;
        }

        Assert.Equal(((uint)start, (uint)end), (description.Start, description.End));
        Assert.Equal(DescriptionSectionKind.Signature, description.Sections[0].Kind);
        Assert.Single(description.Sections, section => section.Kind == DescriptionSectionKind.Signature);
        Assert.All(description.Sections, section =>
        {
            string text = string.Concat(section.Parts.Select(part => part.Text));
            Assert.False(string.IsNullOrWhiteSpace(text), $"SYMINFO-041: the section {section.Kind} is empty");
            Assert.Equal(text.Trim('\r', '\n'), text);
            Assert.All(section.Parts.Select(part => part.Classification).OfType<string>(), name => Assert.Contains(name, SharedClassificationNames.All));
        });
        return description;
    }
}
