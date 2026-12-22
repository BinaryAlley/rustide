using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Source text in which the places a test expects to be found are marked: <c>$$</c> is the position asked about and
/// <c>«name»</c> is a destination. Markers are removed from the text the host reads.
/// </summary>
internal static class LocatedText
{
    /// <summary>Takes the markers out of <paramref name="text"/>.</summary>
    /// <param name="path">The absolute path the expected destinations are in.</param>
    /// <param name="text">The text with its markers.</param>
    /// <returns>The text without the markers, the position asked about, and the expected destinations in order.</returns>
    public static (string Text, uint Position, IReadOnlyList<SymbolLocation> Expected) Parse(string path, string marked)
    {
        StringBuilder withoutMarks = new();
        List<SymbolLocation> expected = [];
        uint position = 0;
        uint caret = 0;
        uint line = 1;
        uint column = 1;
        (uint Line, uint Column)? start = null;
        foreach (char character in marked)
        {
            switch (character)
            {
                case '$':
                    caret = position;
                    break;
                case '«':
                    start = (line, column);
                    break;
                case '»':
                    Assert.NotNull(start);
                    expected.Add(new SymbolLocation(path, start!.Value.Line, start.Value.Column, line, column, []));
                    start = null;
                    break;
                default:
                    withoutMarks.Append(character);
                    position++;
                    if (character == '\n')
                    {
                        line++;
                        column = 1;
                    }
                    else
                    {
                        column++;
                    }

                    break;
            }
        }

        Assert.Null(start);
        return (withoutMarks.ToString(), caret, expected);
    }

    /// <summary>Asserts that <paramref name="outcome"/> has exactly the <paramref name="expected"/> places, in their order.</summary>
    /// <param name="expected">The places, whose code labels are not compared here.</param>
    /// <param name="outcome">The outcome of the request.</param>
    /// <param name="testCase">What the failure message calls the case.</param>
    public static void AssertLocations(IReadOnlyList<SymbolLocation> expected, SymbolLocationOutcome outcome, string testCase)
    {
        Assert.True(outcome is SymbolLocationOutcome.Completed, $"{testCase}: got {outcome}");
        IReadOnlyList<SymbolLocation> actual = ((SymbolLocationOutcome.Completed)outcome).Locations;
        bool samePlaces = expected.Count == actual.Count
            && expected.Zip(actual).All(pair => pair.First.Path == pair.Second.Path
                && pair.First.StartLine == pair.Second.StartLine
                && pair.First.StartColumn == pair.Second.StartColumn
                && pair.First.EndLine == pair.Second.EndLine
                && pair.First.EndColumn == pair.Second.EndColumn);
        Assert.True(samePlaces, $"{testCase}: expected [{string.Join(", ", expected)}], got [{string.Join(", ", actual)}]");
    }
}
