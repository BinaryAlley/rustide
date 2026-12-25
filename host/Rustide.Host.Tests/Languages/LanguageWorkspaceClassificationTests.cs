using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.ClassifyAsync"/> on a loose file: which kind each piece of C# gets from the
/// semantic pass of specs/editor/syntax-coloring.md. The sample declares every name it uses, as the spec's samples did.
/// </summary>
public sealed class LanguageWorkspaceClassificationTests
{
    [Theory]
    // SYNTAX-050 to SYNTAX-057: a type used anywhere but in its own declaration gets its kind.
    [InlineData("SYNTAX-050 class", "Shelf sum", "Shelf", "type.class")]
    [InlineData("SYNTAX-050 class after new", "var shelf = new Shelf()", "Shelf", "type.class")]
    [InlineData("SYNTAX-050 class as a parameter type", "operator +(Shelf left", "Shelf", "type.class")]
    [InlineData("SYNTAX-051 record class", "Apple apple", "Apple", "type.record")]
    [InlineData("SYNTAX-052 delegate", "Notify notify", "Notify", "type.delegate")]
    [InlineData("SYNTAX-053 struct", "Spot spot", "Spot", "type.struct")]
    [InlineData("SYNTAX-054 record struct", "Mark mark", "Mark", "type.record-struct")]
    [InlineData("SYNTAX-055 interface", "IBin bin", "IBin", "type.interface")]
    [InlineData("SYNTAX-056 enum", "Shade shade", "Shade", "type.enum")]
    [InlineData("SYNTAX-057 type parameter", "Pick(TFruit fruit", "TFruit", "type.parameter")]
    [InlineData("SYNTAX-058 namespace in a qualified name", "Orchard.Shelf qualified", "Orchard", "namespace")]
    [InlineData("SYNTAX-058 type after a namespace", "Orchard.Shelf qualified", "Shelf", "type.class")]
    // SYNTAX-064 and the edge case of a type name used as an expression: a static class is a class.
    [InlineData("SYNTAX-064 static class", "limit = Tools.Limit", "Tools", "type.class")]
    // SYNTAX-060 to SYNTAX-063: uses of members, locals and parameters.
    [InlineData("SYNTAX-060 static generic method call", "Tools.Max<int>", "Max", "method")]
    [InlineData("SYNTAX-061 parameter", "return fruit", "fruit", "variable.parameter")]
    [InlineData("SYNTAX-061 named argument", "second: Few", "second", "variable.parameter")]
    [InlineData("SYNTAX-062 local", "= shelf + _shelf", "shelf", "variable.local")]
    [InlineData("SYNTAX-063 field", "+ _shelf;", "_shelf", "field")]
    [InlineData("SYNTAX-063 property", "(Count, second", "Count", "property")]
    [InlineData("SYNTAX-063 event", "notify = Changed", "Changed", "event")]
    [InlineData("SYNTAX-063 constant field", "limit = Tools.Limit", "Limit", "constant")]
    [InlineData("SYNTAX-063 local constant", "second: Few", "Few", "constant")]
    [InlineData("SYNTAX-063 enum member", "Shade.Light;", "Light", "enum-member")]
    // SYNTAX-017: a use of a user-defined operator is its own kind; the operator in the declaration stays an operator.
    [InlineData("SYNTAX-017 use", "shelf + _shelf", "+", "operator.overloaded")]
    [InlineData("SYNTAX-017 declaration", "operator +(", "+", "operator")]
    // SYNTAX-012: var, dynamic and nameof are keywords.
    [InlineData("SYNTAX-012 var", "var shelf", "var", "keyword")]
    [InlineData("SYNTAX-012 dynamic", "dynamic loose", "dynamic", "keyword")]
    [InlineData("SYNTAX-012 nameof", "nameof(fruit)", "nameof", "keyword")]
    // SYNTAX-022: escapes in strings and characters.
    [InlineData("SYNTAX-022 string", "\"tab\\there\"", "\\t", "string.escape")]
    [InlineData("SYNTAX-022 character", "'\\n'", "\\n", "string.escape")]
    // SYNTAX-033: names in documentation comments are the symbols they name.
    [InlineData("SYNTAX-033 cref", "cref=\"Apple\"", "Apple", "type.record")]
    [InlineData("SYNTAX-033 param name", "name=\"left\"", "left", "variable.parameter")]
    // SYNTAX-070: a string after a `// lang=regex` comment is a regular expression.
    [InlineData("SYNTAX-070 anchor", "@\"^(?<word>", "^", "regex.anchor")]
    [InlineData("SYNTAX-070 quantifier", "[a-z]+)", "+", "regex.anchor")]
    [InlineData("SYNTAX-070 end anchor", "\\d$\"", "$", "regex.anchor")]
    [InlineData("SYNTAX-070 character class bracket", "[a-z]+)", "[", "regex.character-class")]
    [InlineData("SYNTAX-070 range dash", "[a-z]+)", "-", "regex.character-class")]
    [InlineData("SYNTAX-070 class escape", "\\d$\"", "\\d", "regex.character-class")]
    [InlineData("SYNTAX-070 group parenthesis", "^(?<word>", "(", "regex.group")]
    [InlineData("SYNTAX-070 group name", "^(?<word>", "word", "regex.group")]
    // SYNTAX-071: a string after a `// lang=json` comment is JSON.
    [InlineData("SYNTAX-071 property name", "{\"\"name\"\":", "name", "json.property-name")]
    [InlineData("SYNTAX-071 keyword", ": true}", "true", "keyword")]
    [InlineData("SYNTAX-071 brace", "@\"{\"\"name", "{", "punctuation")]
    // SYNTAX-041: lines conditional compilation leaves out.
    [InlineData("SYNTAX-041 inactive", "class Hidden;", "class Hidden;", "inactive")]
    public async Task ClassifyAsync_WhenALooseFileDeclaresTheNamesItUses_ShouldGiveEachPieceItsKind(
        string requirement,
        string context,
        string piece,
        string expected)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.Orchard);

        // Act
        ClassifyOutcome outcome = await ClassifyWholeAsync(workspace);

        // Assert
        IReadOnlyList<ClassifiedRange> ranges = ClassifiedText.RangesOf(outcome);
        Assert.True(
            expected == ClassifiedText.ClassificationOf(ranges, SampleCode.Orchard, context, piece),
            $"{requirement}: `{piece}` in `{context}` should be {expected}");
    }

    [Theory]
    // SYNTAX-006 and the spec's edge case for loose files: library names do not resolve without references.
    [InlineData("SYNTAX-006 library type", "System.Console.WriteLine", "Console")]
    [InlineData("SYNTAX-006 library method", "System.Console.WriteLine", "WriteLine")]
    [InlineData("SYNTAX-006 library namespace", "System.Console.WriteLine", "System")]
    public async Task ClassifyAsync_WhenALooseFileUsesALibraryName_ShouldLeaveTheNameUnclassified(string requirement, string context, string piece)
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.Orchard);

        // Act
        ClassifyOutcome outcome = await ClassifyWholeAsync(workspace);

        // Assert
        string? classification = ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(outcome), SampleCode.Orchard, context, piece);
        Assert.True(classification is null, $"{requirement}: `{piece}` should be unclassified, not {classification}");
    }

    [Fact]
    public async Task ClassifyAsync_WhenAStringIsARegularExpression_ShouldLeaveItsLiteralCharactersAsString()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.Orchard);
        int letter = ClassifiedText.OffsetOf(SampleCode.Orchard, "[a-z]+)", "a");

        // Act
        ClassifyOutcome outcome = await ClassifyWholeAsync(workspace);

        // Assert (SYNTAX-070): literal characters keep string color, which no regex kind would give them.
        string? classification = ClassifiedText.ClassificationAt(ClassifiedText.RangesOf(outcome), letter, 1);
        Assert.Contains(classification, new string?[] { null, "string", "string.verbatim" });
    }

    [Fact]
    public async Task ClassifyAsync_WhenTheWholeSampleIsClassified_ShouldGiveWellFormedRangesWithSharedNames()
    {
        // Arrange
        using LanguageWorkspace workspace = new();
        workspace.OpenDocument(SampleCode.LoosePath, 1, SampleCode.Orchard);

        // Act
        ClassifyOutcome outcome = await ClassifyWholeAsync(workspace);

        // Assert
        IReadOnlyList<ClassifiedRange> ranges = ClassifiedText.RangesOf(outcome);
        Assert.NotEmpty(ranges);
        ClassifiedText.AssertWellFormed(ranges, 0, (uint)SampleCode.Orchard.Length);
    }

    private static Task<ClassifyOutcome> ClassifyWholeAsync(LanguageWorkspace workspace) =>
        workspace.ClassifyAsync(SampleCode.LoosePath, 1, 0, (uint)SampleCode.Orchard.Length, true, true, TestContext.Current.CancellationToken);
}
