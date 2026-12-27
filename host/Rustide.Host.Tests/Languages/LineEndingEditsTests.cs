using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="LineEndingEdits"/>.</summary>
public sealed class LineEndingEditsTests
{
    /// <summary>Covers QUICKACT-012, QUICKACT-025 and FORMAT-009: line ends of the document, whole characters, and no edit that changes nothing.</summary>
    [Theory]
    [InlineData("a new line in a file with line feeds", "a\nb", 1, 1, "\r\nx", "a\nx\nb", 1)]
    [InlineData("a new line in a file with both characters", "a\r\nb", 1, 1, "\nx", "a\r\nx\r\nb", 1)]
    [InlineData("a file of one line keeps what comes", "ab", 1, 1, "\r\n", "a\r\nb", 1)]
    [InlineData("the second half of a line end is replaced", "a\r\nb", 2, 3, "\nx", "a\r\nxb", 1)]
    [InlineData("an insertion between both halves of a line end", "a\r\nb", 2, 2, "\nx\r", "a\r\nx\r\nb", 1)]
    [InlineData("only the line end would change", "a\nb", 1, 2, "\r\n", "a\nb", 0)]
    [InlineData("a replacement by the same", "abc", 1, 2, "b", "abc", 0)]
    public void Of_WhenAChangeIsMade_ShouldKeepLineEndsAndCharactersWhole(string testCase, string before, int start, int end, string replacement, string expected, int count)
    {
        // Act
        IReadOnlyList<DocumentChange> edits = LineEndingEdits.Of(SourceText.From(before), [new TextChange(TextSpan.FromBounds(start, end), replacement)]);

        // Assert
        SourceText after = SourceText.From(before).WithChanges(edits.Select(edit => new TextChange(TextSpan.FromBounds((int)edit.Start, (int)edit.End), edit.Text)));
        Assert.True(after.ToString() == expected, $"{testCase}: {after}");
        Assert.True(edits.Count == count, $"{testCase}: {edits.Count} edits");
    }

    /// <summary>Covers QUICKACT-025: an edit has whole characters, also when only the second half of one changes.</summary>
    [Fact]
    public void Of_WhenHalfOfACharacterChanges_ShouldReplaceTheWholeCharacter()
    {
        // Act
        IReadOnlyList<DocumentChange> edits = LineEndingEdits.Of(SourceText.From("a\ud83d\ude00"), [new TextChange(new TextSpan(2, 1), "\ude01")]);

        // Assert
        Assert.Equal([new DocumentChange(1, 3, "\ud83d\ude01")], edits);
    }

    /// <summary>Covers QUICKACT-025: the edits are in order, and changes that touch each other are one edit.</summary>
    [Fact]
    public void Of_WhenThereAreSeveralChanges_ShouldTellThemInOrder()
    {
        // Act
        IReadOnlyList<DocumentChange> edits = LineEndingEdits.Of(SourceText.From("abcdef"), [new TextChange(new TextSpan(4, 1), "X"), new TextChange(new TextSpan(0, 1), "Y"), new TextChange(new TextSpan(1, 1), "Z")]);

        // Assert
        Assert.Equal([new DocumentChange(0, 2, "YZ"), new DocumentChange(4, 5, "X")], edits);
    }
}
