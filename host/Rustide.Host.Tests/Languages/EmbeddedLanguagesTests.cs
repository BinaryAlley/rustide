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
