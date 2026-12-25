using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="WhiteSpaceEdits"/>.</summary>
public sealed class WhiteSpaceEditsTests
{
    // Where the replaced text starts in its document.
    private const int Start = 10;

    [Theory]
    [InlineData("nothing", "", "")]
    [InlineData("the same text", " a \n b ", " a \n b ")]
    [InlineData("other code", "  a", " b")]
    [InlineData("code that is lost", "  a ", " ")]
    [InlineData("code that is added", " ", "  a")]
    [InlineData("a space that does not break a line", "  a\u00a0b", " a b")]
    [InlineData("a character without a width", "  a\u200bb", " ab")]
    public void Between_WhenNothingMayChange_ShouldReturnNoEdits(string testCase, string before, string after)
    {
        // Act
        IReadOnlyList<TextChange> edits = WhiteSpaceEdits.Between(before, Start, after);

        // Assert
        Assert.True(edits.Count == 0, $"{testCase}: {string.Join(", ", edits)}");
    }

    [Theory]
    [InlineData("spaces that are too many", "a   b", "a b", 2, 4, "")]
    [InlineData("a space that is missing", "ab", "a b", 1, 1, " ")]
    [InlineData("a tab for spaces", "a    b", "a\tb", 1, 5, "\t")]
    [InlineData("a new line", "a {", "a\n{", 1, 2, "\n")]
    [InlineData("the indentation of the second of three lines", "a\n  b\n    c", "a\n    b\n    c", 4, 4, "  ")]
    [InlineData("a line whose ending stays", "a\r\n  b", "a\n b", 4, 5, "")]
    [InlineData("spaces at the end of a line that carriage returns end", "a  \r\r  b", "a\r\r  b", 1, 3, "")]
    public void Between_WhenOnePlaceDiffers_ShouldReturnTheSmallestEdit(string testCase, string before, string after, int start, int end, string text)
    {
        // Act
        IReadOnlyList<TextChange> edits = WhiteSpaceEdits.Between(before, Start, after);

        // Assert
        TextChange expected = new(TextSpan.FromBounds(Start + start, Start + end), text);
        Assert.True(edits.Count == 1 && edits[0].Equals(expected), $"{testCase}: {string.Join(", ", edits)}");
    }

    [Fact]
    public void Between_WhenSeveralPlacesDiffer_ShouldReturnAnEditForEachInOrder()
    {
        // Arrange
        const string Before = "int  a=1 ;\n\n  // b\n";
        const string After = "int a = 1;\n\n    // b\n";

        // Act
        IReadOnlyList<TextChange> edits = WhiteSpaceEdits.Between(Before, 0, After);

        // Assert
        Assert.Equal(After, SourceText.From(Before).WithChanges(edits).ToString());
        Assert.Equal(5, edits.Count);
    }
}
