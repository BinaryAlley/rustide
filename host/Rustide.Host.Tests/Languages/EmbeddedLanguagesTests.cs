using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="EmbeddedLanguages.Classify"/>: regular expressions and JSON in string literals (SYNTAX-070, SYNTAX-071).</summary>
public sealed class EmbeddedLanguagesTests
{
    [Theory]
    [InlineData("""@"a{2,3}b" """, "{2,3}", "regex.anchor")]
    [InlineData("""@"a*?b" """, "*?", "regex.anchor")]
    [InlineData("""@"\bword\b" """, @"\b", "regex.anchor")]
    [InlineData("""@"[^abc]" """, "[^", "regex.character-class")]
    [InlineData("""@"[a\]]" """, @"\]", "regex.character-class")]
    [InlineData("""@"\p{Lu}" """, @"\p{Lu}", "regex.character-class")]
    [InlineData("""@"\." """, @"\.", "regex.character-class")]
    [InlineData("""@"(?:a)" """, "(?:", "regex.group")]
    [InlineData("""@"(?<=a)b" """, "(?<=", "regex.group")]
    [InlineData("""@"(?'name'a)" """, "(?'name'", "regex.group")]
    [InlineData("""@"(?<n>a)\k<n>" """, @"\k<n>", "regex.group")]
    [InlineData("""@"a|b" """, "|", "regex.group")]
    [InlineData("""
                "\\d+"
                """, @"\\d", "regex.character-class")]
    public void Classify_WhenARegexStringFollowsTheComment_ShouldColorThePart(string literal, string piece, string expected)
    {
        // Arrange
        string code = $"class C {{ void M() {{\n// lang=regex\nstring pattern = {literal.Trim()};\n}} }}\n";

        // Act
        IReadOnlyList<(string Text, string Classification)> parts = PartsOf(code);

        // Assert
        Assert.Contains((piece, expected), parts);
    }

    [Theory]
    [InlineData("a{x}", "{")]
    [InlineData("[a-]", "-")]
    public void Classify_WhenARegexCharacterIsLiteral_ShouldLeaveItTheStringColor(string pattern, string piece)
    {
        // Arrange
        string code = $"class C {{ void M() {{\n// lang=regex\nstring pattern = @\"{pattern}\";\n}} }}\n";

        // Act
        IReadOnlyList<(string Text, string Classification)> parts = PartsOf(code);

        // Assert
        Assert.DoesNotContain(parts, part => part.Text == piece);
    }

    [Theory]
    [InlineData("\"\"tags\"\"", "json.property-name")]
    [InlineData("\"\"red\"\"", "string")]
    [InlineData("-1.5e3", "number")]
    [InlineData("null", "keyword")]
    [InlineData("[", "punctuation")]
    public void Classify_WhenAJsonStringFollowsTheComment_ShouldColorThePart(string piece, string expected)
    {
        // Arrange
        string code = "class C { void M() {\n// LANGUAGE=json\nstring json = @\"{\"\"tags\"\": [\"\"red\"\", -1.5e3, null, \"\"open]}\";\n} }\n";

        // Act
        IReadOnlyList<(string Text, string Classification)> parts = PartsOf(code);

        // Assert
        Assert.Contains((piece, expected), parts);
    }

    [Theory]
    [InlineData("// a comment\nstring pattern = @\"^a$\";")]
    [InlineData("string pattern = @\"^a$\";")]
    [InlineData("// lang=regex\nint count = 1;\nstring pattern = @\"^a$\";")]
    [InlineData("// lang=regex\nchar letter = '^';")]
    public void Classify_WhenNoMarkerIsOnTheLineBeforeAString_ShouldColorNothing(string statements)
    {
        // Arrange
        string code = "class C { void M() {\n" + statements + "\n} }\n";

        // Act
        IReadOnlyList<(string Text, string Classification)> parts = PartsOf(code);

        // Assert
        Assert.Empty(parts);
    }

    [Theory]
    // SYNTAX-071: the whole text is valid JSON with a property in it.
    [InlineData("""{ \"a\": 1 }""")]
    [InlineData("""  {\"a\":{\"b\":[]}}  """)]
    [InlineData("""[1, {\"a\": null}]""")]
    [InlineData("""[[{\"a\": true}]]""")]
    public void Classify_WhenAStringLooksLikeJson_ShouldColorItsPropertyNames(string content)
    {
        // Arrange
        string code = $"class C {{ string s = \"{content}\"; }}";

        // Act
        IReadOnlyList<(string Text, string Classification)> parts = PartsOf(code);

        // Assert
        Assert.Contains(("\\\"a\\\"", "json.property-name"), parts);
    }

    [Theory]
    [InlineData("an empty string", "")]
    [InlineData("an empty object", "{}")]
    [InlineData("an empty array", "[]")]
    [InlineData("an array without an object", "[1, 2]")]
    [InlineData("a range of a regular expression", "[a-z]:")]
    [InlineData("a composite format", "{0:D3} {1}")]
    [InlineData("a composite format of one hole", "{0:D3}")]
    [InlineData("a name without quotes", "{a: 1}")]
    [InlineData("an object that is not finished", """{ \"a\": 1""")]
    [InlineData("an object with text after it", """{ \"a\": 1 } and more""")]
    public void Classify_WhenAStringDoesNotLookLikeJson_ShouldColorNothing(string testCase, string content)
    {
        // Arrange
        string code = $"class C {{ string s = \"{content}\"; }}";

        // Act
        IReadOnlyList<(string Text, string Classification)> parts = PartsOf(code);

        // Assert
        Assert.True(parts.Count == 0, $"{testCase}: {string.Join(", ", parts)}");
    }

    [Fact]
    public void Classify_WhenJsonIsNestedVeryDeeply_ShouldColorNothing()
    {
        // Arrange
        string content = string.Concat(Enumerable.Repeat("""{\"a\":""", 1000)) + "1" + new string('}', 1000);
        string code = $"class C {{ string s = \"{content}\"; }}";

        // Act
        IReadOnlyList<(string Text, string Classification)> parts = PartsOf(code);

        // Assert
        Assert.Empty(parts);
    }

    [Theory]
    // SYNTAX-070: the `pattern` of the `Regex` class is a regular expression also where the library does not mark it.
    [InlineData("new System.Text.RegularExpressions.Regex(\"a*\")", true)]
    [InlineData("System.Text.RegularExpressions.Regex.IsMatch(\"a*\", \"text\")", false)]
    [InlineData("System.Text.RegularExpressions.Regex.IsMatch(\"text\", \"a*\")", true)]
    [InlineData("Other.IsMatch(\"text\", \"a*\")", false)]
    [InlineData("Missing.IsMatch(\"text\", \"a*\")", false)]
    [InlineData("System.Text.RegularExpressions.Regex.IsMatch(\"text\", \"a*\", \"b\")", false)]
    public void Classify_WhenAnOldLibraryHasNoMarks_ShouldColorThePatternsOfTheRegexClass(string expression, bool isColored)
    {
        // Arrange
        string code = $$"""
            namespace System.Text.RegularExpressions { class Regex { public Regex(string pattern) { } public static bool IsMatch(string input, string pattern) => true; } }
            class Other { public static bool IsMatch(string input, string pattern) => true; }
            class C { object o = {{expression}}; }
            """;
        SyntaxTree tree = CSharpSyntaxTree.ParseText(code, cancellationToken: TestContext.Current.CancellationToken);
        SemanticModel model = CSharpCompilation.Create("Old", [tree], [MetadataReference.CreateFromFile(typeof(object).Assembly.Location)]).GetSemanticModel(tree);

        // Act
        IEnumerable<(TextSpan Span, string Classification)> parts = EmbeddedLanguages.Classify(
            tree.GetRoot(TestContext.Current.CancellationToken),
            tree.GetText(TestContext.Current.CancellationToken),
            new TextSpan(0, code.Length),
            model,
            true,
            true,
            TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(isColored, parts.Any(part => part.Classification == "regex.anchor"));
    }

    [Fact]
    public void Classify_WhenTheRangeMissesTheString_ShouldColorNothing()
    {
        // Arrange
        const string Code = "class C { void M() {\n// lang=regex\nstring pattern = @\"^a$\";\n} }\n";
        SyntaxTree tree = CSharpSyntaxTree.ParseText(Code, cancellationToken: TestContext.Current.CancellationToken);

        // Act
        IEnumerable<(TextSpan Span, string Classification)> parts = EmbeddedLanguages.Classify(tree.GetRoot(TestContext.Current.CancellationToken), tree.GetText(TestContext.Current.CancellationToken), new TextSpan(0, 5));

        // Assert
        Assert.Empty(parts);
    }

    private static List<(string Text, string Classification)> PartsOf(string code)
    {
        SyntaxTree tree = CSharpSyntaxTree.ParseText(code, cancellationToken: TestContext.Current.CancellationToken);
        return EmbeddedLanguages.Classify(tree.GetRoot(TestContext.Current.CancellationToken), tree.GetText(TestContext.Current.CancellationToken), new TextSpan(0, code.Length))
            .Select(part => (code.Substring(part.Span.Start, part.Span.Length), part.Classification))
            .ToList();
    }
}
