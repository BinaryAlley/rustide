using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Code in which the unnecessary pieces are marked, so that a test shows what it expects in place: <c>«using|using System.IO;»</c>
/// marks an unused <c>using</c>, <c>«cast|(int)»</c> a redundant cast, <c>«this|this»</c> an unneeded <c>this</c>, and
/// <c>«dead|Read();»</c> a statement that can never run. A piece may be marked inside another.
/// </summary>
/// <param name="Text">The code without the marks.</param>
/// <param name="Pieces">The marked pieces, in the order in which their marks open.</param>
internal sealed record MarkedCode(string Text, IReadOnlyList<UnnecessaryPiece> Pieces)
{
    /// <summary>Reads <paramref name="marked"/>, failing when its marks do not fit together.</summary>
    public static MarkedCode Parse(string marked)
    {
        StringBuilder text = new();
        List<UnnecessaryPiece> pieces = [];
        Stack<int> open = new();
        int index = 0;
        while (index < marked.Length)
        {
            if (marked[index] == '«')
            {
                int bar = marked.IndexOf('|', index);
                Assert.True(bar > index, "a mark has no `|`");
                open.Push(pieces.Count);
                pieces.Add(new UnnecessaryPiece((uint)text.Length, 0, WireKindOf(marked[(index + 1)..bar])));
                index = bar + 1;
                continue;
            }
            if (marked[index] == '»')
            {
                Assert.True(open.TryPop(out int closed), "a mark is closed that was not opened");
                pieces[closed] = pieces[closed] with { Length = (uint)text.Length - pieces[closed].Start };
                index++;
                continue;
            }
            text.Append(marked[index]);
            index++;
        }
        Assert.True(open.Count == 0, "a mark is not closed");
        return new MarkedCode(text.ToString(), pieces);
    }

    /// <summary>Returns <paramref name="pieces"/> of this code, one on each line with its text, for comparing and for reading a failure.</summary>
    public string Describe(IEnumerable<UnnecessaryPiece> pieces) =>
        string.Join("\n", pieces.Select(piece => $"{piece.Start}+{piece.Length} {piece.Kind}: {TextOf(piece)}"));

    private string TextOf(UnnecessaryPiece piece) =>
        piece.Start + (long)piece.Length <= Text.Length ? Text.Substring((int)piece.Start, (int)piece.Length) : "past the end of the text";

    private static string WireKindOf(string mark) => mark switch
    {
        "using" => "unusedUsing",
        "cast" => "redundantCast",
        "this" => "unneededThis",
        "dead" => "unreachableStatement",
        _ => throw new ArgumentException($"`{mark}` is not a kind of mark", nameof(mark)),
    };
}

/// <summary>A piece of unnecessary code, as it is on the wire.</summary>
/// <param name="Start">Where it starts, in UTF-16 code units.</param>
/// <param name="Length">Its length, in UTF-16 code units.</param>
/// <param name="Kind">The name of its kind in the protocol.</param>
internal sealed record UnnecessaryPiece(uint Start, uint Length, string Kind);
