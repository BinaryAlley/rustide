using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Code in which the places that use a symbol are marked with how they use it: <c>«read|count»</c>, with the names of the
/// protocol (FINDREF-025). <c>¦</c> is the position that is asked about.
/// </summary>
/// <param name="Text">The code without the marks.</param>
/// <param name="Position">The position asked about, in UTF-16 code units.</param>
/// <param name="Places">The marked places, in the order of the text.</param>
internal sealed record MarkedReferences(string Text, int Position, IReadOnlyList<MarkedPlace> Places)
{
    /// <summary>Reads <paramref name="marked"/>, failing when its marks do not fit together.</summary>
    public static MarkedReferences Parse(string marked)
    {
        StringBuilder text = new();
        List<MarkedPlace> places = [];
        int position = -1;
        uint line = 1;
        uint column = 1;
        (string Kind, uint Column)? open = null;
        for (int index = 0; index < marked.Length; index++)
        {
            switch (marked[index])
            {
                case '¦':
                    position = text.Length;
                    break;
                case '«':
                    int bar = marked.IndexOf('|', index);
                    Assert.True(bar > index, "a mark has no `|`");
                    open = (marked[(index + 1)..bar], column);
                    index = bar;
                    break;
                case '»':
                    Assert.NotNull(open);
                    places.Add(new MarkedPlace(line, open.Value.Column, column, open.Value.Kind));
                    open = null;
                    break;
                case '\n':
                    text.Append('\n');
                    line++;
                    column = 1;
                    break;
                default:
                    text.Append(marked[index]);
                    column++;
                    break;
            }
        }
        Assert.True(open is null, "a mark is not closed");
        Assert.True(position >= 0, "no position is marked");
        return new MarkedReferences(text.ToString(), position, places);
    }
}

/// <summary>A place in one line that uses a symbol.</summary>
/// <param name="Line">Its line, counted from 1.</param>
/// <param name="StartColumn">Where the name begins, counted from 1 in UTF-16 code units.</param>
/// <param name="EndColumn">Where it ends, counted in the same way.</param>
/// <param name="Kind">How the place uses the symbol, as the protocol names it.</param>
internal sealed record MarkedPlace(uint Line, uint StartColumn, uint EndColumn, string Kind);
