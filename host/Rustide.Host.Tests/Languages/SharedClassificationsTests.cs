using Microsoft.CodeAnalysis.Classification;
using Rustide.Host.Languages;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="SharedClassifications.FromRoslyn"/>. The expected names come from the kinds of
/// specs/editor/syntax-coloring.md and the shared names of <c>rustide_syntax::Classification</c>.
/// </summary>
public sealed class SharedClassificationsTests
{
    [Theory]
    // SYNTAX-010, SYNTAX-011: keywords and control keywords.
    [InlineData(ClassificationTypeNames.Keyword, "keyword")]
    [InlineData(ClassificationTypeNames.ControlKeyword, "keyword.control")]
    // SYNTAX-015, SYNTAX-016, SYNTAX-017: operators, punctuation and user-defined operator uses.
    [InlineData(ClassificationTypeNames.Operator, "operator")]
    [InlineData(ClassificationTypeNames.OperatorOverloaded, "operator.overloaded")]
    [InlineData(ClassificationTypeNames.Punctuation, "punctuation")]
    // SYNTAX-020, SYNTAX-021, SYNTAX-022: numbers, strings and string escapes.
    [InlineData(ClassificationTypeNames.NumericLiteral, "number")]
    [InlineData(ClassificationTypeNames.StringLiteral, "string")]
    [InlineData(ClassificationTypeNames.VerbatimStringLiteral, "string.verbatim")]
    [InlineData(ClassificationTypeNames.StringEscapeCharacter, "string.escape")]
    // SYNTAX-030 to SYNTAX-034: comments and documentation comments.
    [InlineData(ClassificationTypeNames.Comment, "comment")]
    [InlineData(ClassificationTypeNames.XmlDocCommentDelimiter, "comment.documentation")]
    [InlineData(ClassificationTypeNames.XmlDocCommentName, "comment.documentation")]
    [InlineData(ClassificationTypeNames.XmlDocCommentText, "comment.documentation")]
    [InlineData(ClassificationTypeNames.XmlDocCommentEntityReference, "comment.documentation")]
    [InlineData(ClassificationTypeNames.XmlDocCommentComment, "comment.documentation")]
    [InlineData(ClassificationTypeNames.XmlDocCommentAttributeName, "comment.documentation.attribute")]
    [InlineData(ClassificationTypeNames.XmlDocCommentAttributeQuotes, "comment.documentation.attribute")]
    [InlineData(ClassificationTypeNames.XmlDocCommentAttributeValue, "comment.documentation.attribute")]
    [InlineData(ClassificationTypeNames.XmlDocCommentCDataSection, "comment.documentation.cdata")]
    // SYNTAX-040, SYNTAX-041: preprocessor directives and inactive code.
    [InlineData(ClassificationTypeNames.PreprocessorKeyword, "preprocessor.keyword")]
    [InlineData(ClassificationTypeNames.PreprocessorText, "preprocessor.text")]
    [InlineData(ClassificationTypeNames.ExcludedCode, "inactive")]
    // SYNTAX-050 to SYNTAX-058: names of types and namespaces.
    [InlineData(ClassificationTypeNames.ClassName, "type.class")]
    [InlineData(ClassificationTypeNames.RecordClassName, "type.record")]
    [InlineData(ClassificationTypeNames.DelegateName, "type.delegate")]
    [InlineData(ClassificationTypeNames.StructName, "type.struct")]
    [InlineData(ClassificationTypeNames.RecordStructName, "type.record-struct")]
    [InlineData(ClassificationTypeNames.InterfaceName, "type.interface")]
    [InlineData(ClassificationTypeNames.EnumName, "type.enum")]
    [InlineData(ClassificationTypeNames.TypeParameterName, "type.parameter")]
    [InlineData(ClassificationTypeNames.NamespaceName, "namespace")]
    // SYNTAX-060 to SYNTAX-063: names of members, locals and parameters.
    [InlineData(ClassificationTypeNames.MethodName, "method")]
    [InlineData(ClassificationTypeNames.ExtensionMethodName, "method.extension")]
    [InlineData(ClassificationTypeNames.ParameterName, "variable.parameter")]
    [InlineData(ClassificationTypeNames.LocalName, "variable.local")]
    [InlineData(ClassificationTypeNames.FieldName, "field")]
    [InlineData(ClassificationTypeNames.PropertyName, "property")]
    [InlineData(ClassificationTypeNames.EventName, "event")]
    [InlineData(ClassificationTypeNames.ConstantName, "constant")]
    [InlineData(ClassificationTypeNames.EnumMemberName, "enum-member")]
    [InlineData(ClassificationTypeNames.LabelName, "label")]
    // SYNTAX-070: regular expressions; anchors and quantifiers share a kind, as do character classes and their escapes.
    [InlineData(ClassificationTypeNames.RegexAnchor, "regex.anchor")]
    [InlineData(ClassificationTypeNames.RegexQuantifier, "regex.anchor")]
    [InlineData(ClassificationTypeNames.RegexCharacterClass, "regex.character-class")]
    [InlineData(ClassificationTypeNames.RegexGrouping, "regex.group")]
    // SYNTAX-071: JSON; brackets and braces are punctuation, true, false and null keywords. Roslyn's JSON names are not
    // public constants of ClassificationTypeNames, so they are written out.
    [InlineData("json - property name", "json.property-name")]
    [InlineData("json - keyword", "keyword")]
    [InlineData("json - number", "number")]
    [InlineData("json - punctuation", "punctuation")]
    [InlineData("json - array", "punctuation")]
    [InlineData("json - object", "punctuation")]
    public void FromRoslyn_WhenNameIsAKindOfTheSpec_ShouldReturnItsSharedName(string roslynName, string expected)
    {
        // Act
        string? sharedName = SharedClassifications.FromRoslyn(roslynName);

        // Assert
        Assert.Equal(expected, sharedName);
    }

    [Theory]
    // SYNTAX-006: a name that does not resolve stays plain code text.
    [InlineData(ClassificationTypeNames.Identifier)]
    // SYNTAX-064: static members have no color different from instance members.
    [InlineData(ClassificationTypeNames.StaticSymbol)]
    [InlineData(ClassificationTypeNames.Text)]
    [InlineData(ClassificationTypeNames.WhiteSpace)]
    public void FromRoslyn_WhenNameHasNoColorOfItsOwn_ShouldReturnNull(string roslynName)
    {
        // Act
        string? sharedName = SharedClassifications.FromRoslyn(roslynName);

        // Assert
        Assert.Null(sharedName);
    }

    [Fact]
    public void FromRoslyn_WhenGivenAnyRoslynName_ShouldReturnNullOrASharedNameNeverARoslynName()
    {
        foreach (string roslynName in ClassificationTypeNames.AllTypeNames)
        {
            // Act
            string? sharedName = SharedClassifications.FromRoslyn(roslynName);

            // Assert
            Assert.True(
                sharedName is null || SharedClassificationNames.All.Contains(sharedName),
                $"`{roslynName}` became `{sharedName}`, which is not a shared classification name");
        }
    }
}
