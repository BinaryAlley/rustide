using Rustide.Host.Languages;

namespace Rustide.Host.Tests.Languages;

/// <summary>Tests for <see cref="ShortenedText"/>.</summary>
public sealed class ShortenedTextTests
{
    /// <summary>Covers QUICKACT-023: a text is cut only when it is too long, and never inside a character.</summary>
    [Theory]
    [InlineData("a shorter text", "abc", "abc")]
    [InlineData("a text of the largest length", "abcd", "abcd")]
    [InlineData("a longer text", "abcde", "abc\u2026")]
    [InlineData("a character of two units at the cut", "ab\ud83d\ude00e", "ab\u2026")]
    public void Of_WhenTheTextHasALength_ShouldKeepItWithinTheLimit(string testCase, string text, string expected)
    {
        // Act
        string shortened = ShortenedText.Of(text, 4);

        // Assert
        Assert.True(shortened == expected, $"{testCase}: {shortened}");
    }
}
