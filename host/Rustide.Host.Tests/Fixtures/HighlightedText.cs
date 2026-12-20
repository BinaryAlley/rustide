using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Source text in which the places a test expects to be highlighted are marked: <c>«name»</c> is a definition and
/// <c>‹name›</c> a reference. It may contain <see cref="CompletionCode.Caret"/>, which stays in the text.
/// </summary>
internal static class HighlightedText
{
    /// <summary>Takes the marks of the places out of <paramref name="text"/>.</summary>
    /// <param name="text">The text with its marks.</param>
    /// <returns>The text without them, and the marked places in order, in UTF-16 code units of the text without the caret mark.</returns>
    public static (string Text, IReadOnlyList<HighlightedRange> Expected) Parse(string text)
    {
        StringBuilder withoutMarks = new();
        List<HighlightedRange> expected = [];
        uint position = 0;
        uint start = 0;
        foreach (char character in text.Replace(CompletionCode.Caret, "\0", StringComparison.Ordinal))
        {
            switch (character)
            {
                case '«' or '‹':
                    start = position;
                    break;
                case '»' or '›':
                    expected.Add(new HighlightedRange(start, position, character == '»' ? HighlightKind.Definition : HighlightKind.Reference));
                    break;
                case '\0':
                    withoutMarks.Append(CompletionCode.Caret);
                    break;
                default:
                    withoutMarks.Append(character);
                    position++;
                    break;
            }
        }

        return (withoutMarks.ToString(), expected);
    }

    /// <summary>Asserts that <paramref name="outcome"/> has exactly the <paramref name="expected"/> places, in their order.</summary>
    /// <param name="expected">The places.</param>
    /// <param name="outcome">The outcome of the request.</param>
    /// <param name="testCase">What the failure message calls the case.</param>
    public static void AssertHighlights(IReadOnlyList<HighlightedRange> expected, HighlightSymbolOutcome outcome, string testCase)
    {
        Assert.True(outcome is HighlightSymbolOutcome.Completed, $"{testCase}: got {outcome}");
        string actual = string.Join(", ", ((HighlightSymbolOutcome.Completed)outcome).Highlights);
        Assert.True(string.Join(", ", expected) == actual, $"{testCase}: expected [{string.Join(", ", expected)}], got [{actual}]");
    }
}
