using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="Rustide.Host.Languages.LanguageWorkspace.ClassifyAsync"/> on a document of a project, whose
/// library names resolve: what the semantic pass of specs/editor/syntax-coloring.md colors there.
/// </summary>
public sealed class LanguageWorkspaceProjectClassificationTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    /// <summary>Uses library names, regular expressions, JSON and formats, each on a line of its own.</summary>
    private const string LibraryUses = """
        using System;
        using System.Collections.Generic;
        using System.Diagnostics.CodeAnalysis;
        using System.Text.RegularExpressions;

        namespace App;

        internal sealed partial class Use
        {
            private event EventHandler? Changed;

            private Action? _action;

            private IEnumerable<int> Numbers(List<int> list, KeyValuePair<int, int> pair) => list;

            private static void Match(string name, [StringSyntax(StringSyntaxAttribute.Regex)] string expression) { }

            [GeneratedRegex("^generated")]
            private static partial Regex Generated();

            private void Run(DateTime time, Span<int> span, string text)
            {
                nint signed = 1;
                nuint unsigned = 2;
                ConsoleColor color = ConsoleColor.Red;
                Console.WriteLine(text.Length);
                bool isMatch = Regex.IsMatch(text, @"^(?<n>[a-z]\d+)|b$");
                string replaced = Regex.Replace(text, "(x)", "$1y^");
                Regex created = new Regex("created*");
                Regex targeted = new("targeted*");
                bool isNamed = Regex.IsMatch(pattern: "named*", input: "input*");
                Match("first*", "marked*");
                string assigned = "^assigned*$";
                string json = "{ \"a\": 1 }";
                string list = "[{ \"inner\": 2 }]";
                string time1 = time.ToString("yyyy-MM-dd HH:mm");
                string format = string.Format("{0:D3} {1}", 1, 2);
                string interpolated = $"{1:D3}";
            }
        }
        """;

    [Theory]
    // SYNTAX-050 to SYNTAX-063: a library's name has the color of its kind.
    [InlineData("SYNTAX-050 class", "Console.WriteLine", "Console", "type.class")]
    [InlineData("SYNTAX-050 generic class", "List<int> list", "List", "type.class")]
    [InlineData("SYNTAX-052 delegate of an event", "EventHandler?", "EventHandler", "type.delegate")]
    [InlineData("SYNTAX-052 delegate", "Action?", "Action", "type.delegate")]
    [InlineData("SYNTAX-053 struct", "DateTime time", "DateTime", "type.struct")]
    [InlineData("SYNTAX-053 ref struct", "Span<int>", "Span", "type.struct")]
    [InlineData("SYNTAX-053 generic struct", "KeyValuePair<int", "KeyValuePair", "type.struct")]
    [InlineData("SYNTAX-055 interface", "IEnumerable<int>", "IEnumerable", "type.interface")]
    [InlineData("SYNTAX-056 enum", "= ConsoleColor.Red", "ConsoleColor", "type.enum")]
    [InlineData("SYNTAX-058 namespace", "using System;", "System", "namespace")]
    [InlineData("SYNTAX-060 method", "Console.WriteLine", "WriteLine", "method")]
    [InlineData("SYNTAX-063 enum member", "ConsoleColor.Red", "Red", "enum-member")]
    [InlineData("SYNTAX-063 property", "text.Length", "Length", "property")]
    // SYNTAX-010: the native integers are keywords.
    [InlineData("SYNTAX-010 nint", "nint signed", "nint", "keyword")]
    [InlineData("SYNTAX-010 nuint", "nuint unsigned", "nuint", "keyword")]
    // SYNTAX-070: a pattern given to a regular expression API needs no comment.
    [InlineData("SYNTAX-070 anchor of IsMatch", "@\"^(?<n>", "^", "regex.anchor")]
    [InlineData("SYNTAX-070 group of IsMatch", "@\"^(?<n>", "(?<n>", "regex.group")]
    [InlineData("SYNTAX-070 class escape of IsMatch", "[a-z]\\d+", "\\d", "regex.character-class")]
    [InlineData("SYNTAX-070 alternation of IsMatch", ")|b$", "|", "regex.group")]
    [InlineData("SYNTAX-070 Replace", "\"(x)\"", "(", "regex.group")]
    [InlineData("SYNTAX-070 constructor", "\"created*\"", "*", "regex.anchor")]
    [InlineData("SYNTAX-070 constructor of the target's type", "\"targeted*\"", "*", "regex.anchor")]
    [InlineData("SYNTAX-070 named argument", "\"named*\"", "*", "regex.anchor")]
    [InlineData("SYNTAX-070 parameter marked as a regular expression", "\"marked*\"", "*", "regex.anchor")]
    [InlineData("SYNTAX-070 attribute", "\"^generated\"", "^", "regex.anchor")]
    // SYNTAX-071: a string that looks like JSON needs no comment, and its escaped quotes belong to the name.
    [InlineData("SYNTAX-071 property name", "{ \\\"a\\\"", "\\\"a\\\"", "json.property-name")]
    [InlineData("SYNTAX-071 number", ": 1 }", "1", "number")]
    [InlineData("SYNTAX-071 brace", "\"{ \\\"a", "{", "punctuation")]
    [InlineData("SYNTAX-071 colon", "a\\\": 1", ":", "punctuation")]
    [InlineData("SYNTAX-071 object in an array", "\\\"inner\\\": 2", "\\\"inner\\\"", "json.property-name")]
    // Everything else stays a string.
    [InlineData("SYNTAX-070 replacement text", "\"$1y^\"", "$1y^", "string")]
    [InlineData("SYNTAX-070 text to search", "\"input*\"", "input*", "string")]
    [InlineData("SYNTAX-070 parameter without a mark", "\"first*\"", "first*", "string")]
    [InlineData("SYNTAX-070 assigned pattern", "\"^assigned*$\"", "^assigned*$", "string")]
    [InlineData("SYNTAX-071 date format", "\"yyyy-MM-dd HH:mm\"", "yyyy-MM-dd HH:mm", "string")]
    [InlineData("SYNTAX-071 composite format", "\"{0:D3} {1}\"", "{0:D3} {1}", "string")]
    [InlineData("SYNTAX-023 format specifier of a hole", "{1:D3}", "D3", "string")]
    public async Task ClassifyAsync_WhenAProjectsDocumentUsesLibraries_ShouldGiveEachPieceItsKind(
        string requirement,
        string context,
        string piece,
        string expected)
    {
        // Arrange
        OpenedText opened = solution.Open(LibraryUses + CompletionCode.Caret);

        // Act
        ClassifyOutcome outcome = await solution.Workspace.ClassifyAsync(
            solution.DocumentPath,
            opened.Version,
            0,
            (uint)opened.Text.Length,
            true,
            true,
            TestContext.Current.CancellationToken);

        // Assert
        IReadOnlyList<ClassifiedRange> ranges = ClassifiedText.RangesOf(outcome);
        ClassifiedText.AssertWellFormed(ranges, 0, (uint)opened.Text.Length);
        string? classification = ClassifiedText.ClassificationOf(ranges, opened.Text, context, piece);
        Assert.True(expected == classification, $"{requirement}: `{piece}` in `{context}` should be {expected}, not {classification}");
    }
}
