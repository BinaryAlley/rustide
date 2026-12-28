using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Code in which the places of a rename are marked, so that a test shows what it expects in place: <c>«Basket»</c> marks a name in code,
/// <c>«c|Basket»</c> a word in a comment and <c>«s|Basket»</c> one in a string. <c>$</c> is the position asked about, and may stand in a mark.
/// </summary>
/// <param name="Text">The code without the marks.</param>
/// <param name="Position">The position asked about, or 0 when there is none.</param>
/// <param name="Places">The marked places, in order.</param>
internal sealed record MarkedRename(string Text, uint Position, IReadOnlyList<RenamedPlace> Places)
{
    /// <summary>The place that the position asked about is in, or that it touches.</summary>
    public RenamedPlace Asked => Places.First(place => place.Start <= Position && Position <= place.End);

    /// <summary>Reads <paramref name="marked"/>, failing when its marks do not fit together.</summary>
    public static MarkedRename Parse(string marked)
    {
        StringBuilder text = new();
        List<RenamedPlace> places = [];
        uint position = 0;
        (uint Start, string Kind)? open = null;
        for (int index = 0; index < marked.Length; index++)
        {
            switch (marked[index])
            {
                case '$':
                    position = (uint)text.Length;
                    break;
                case '«':
                    Assert.True(open is null, "a mark is opened inside another");
                    bool hasKind = index + 2 < marked.Length && marked[index + 2] == '|';
                    open = ((uint)text.Length, hasKind ? WireKindOf(marked[index + 1]) : "code");
                    index += hasKind ? 2 : 0;
                    break;
                case '»':
                    Assert.True(open is not null, "a mark is closed that was not opened");
                    places.Add(new RenamedPlace(open.Value.Start, (uint)text.Length, open.Value.Kind));
                    open = null;
                    break;
                default:
                    text.Append(marked[index]);
                    break;
            }
        }
        Assert.True(open is null, "a mark is not closed");
        return new MarkedRename(text.ToString(), position, places);
    }

    /// <summary>Returns this code without the places of the kinds that are not in <paramref name="kinds"/>.</summary>
    public MarkedRename Only(params string[] kinds) => this with { Places = [.. Places.Where(place => kinds.Contains(place.Kind))] };

    /// <summary>Returns the text with <paramref name="name"/> at each marked place.</summary>
    public string WithName(string name)
    {
        StringBuilder made = new();
        int position = 0;
        foreach (RenamedPlace place in Places)
        {
            made.Append(Text, position, (int)place.Start - position).Append(name);
            position = (int)place.End;
        }
        return made.Append(Text, position, Text.Length - position).ToString();
    }

    /// <summary>Returns <paramref name="places"/> of this code, one on each line with its text, for comparing and for reading a failure.</summary>
    public string Describe(IEnumerable<RenamedPlace> places) =>
        string.Join("\n", places.Select(place => $"{place.Start}-{place.End} {place.Kind}: {TextOf(place)}"));

    /// <summary>Returns the text at <paramref name="place"/>.</summary>
    public string TextOf(RenamedPlace place) =>
        place.Start <= place.End && place.End <= Text.Length ? Text[(int)place.Start..(int)place.End] : "outside the text";

    private static string WireKindOf(char mark) => mark switch
    {
        'c' => "comment",
        's' => "string",
        _ => throw new ArgumentException($"`{mark}` is not a kind of mark", nameof(mark)),
    };
}

/// <summary>A place of a rename, as it is on the wire.</summary>
/// <param name="Start">Where it starts, in UTF-16 code units.</param>
/// <param name="End">Where it ends, in UTF-16 code units.</param>
/// <param name="Kind">The name of its kind in the protocol.</param>
internal sealed record RenamedPlace(uint Start, uint End, string Kind);
