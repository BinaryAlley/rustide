using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Code in which the expected diagnostics are marked, so that a test shows them in place: <c>«error CS0103|Missing»</c> marks
/// an error with its id, <c>«warning CS0168|late»</c> a warning, and <c>«error CS1002|»</c> one at an empty place.
/// </summary>
/// <param name="Text">The code without the marks.</param>
/// <param name="Expected">The marked diagnostics, one on each line as <see cref="Describe"/> writes them.</param>
internal sealed record MarkedDiagnostics(string Text, string Expected)
{
    /// <summary>Reads <paramref name="marked"/>, failing when its marks do not fit together. No mark is inside another.</summary>
    public static MarkedDiagnostics Parse(string marked)
    {
        StringBuilder text = new();
        List<string> expected = [];
        int index = 0;
        while (index < marked.Length)
        {
            int open = marked.IndexOf('«', index);
            if (open < 0)
            {
                break;
            }
            int bar = marked.IndexOf('|', open);
            int close = marked.IndexOf('»', open);
            Assert.True(bar > open && close > bar, "a mark has no `|` or is not closed");
            text.Append(marked, index, open - index);
            string piece = marked[(bar + 1)..close];
            expected.Add(Line(text.Length, piece.Length, marked[(open + 1)..bar], piece));
            text.Append(piece);
            index = close + 1;
        }
        text.Append(marked, index, marked.Length - index);
        return new MarkedDiagnostics(text.ToString(), string.Join("\n", expected));
    }

    /// <summary>Returns <paramref name="diagnostics"/> of this code, one on each line with its text, for comparing and for reading a failure.</summary>
    public string Describe(IEnumerable<FoundDiagnostic> diagnostics) =>
        string.Join("\n", diagnostics.Select(each => Line(each.Start, each.Length, $"{each.Severity} {each.Id}", TextOf(each))));

    private static string Line(long start, long length, string kind, string piece) => $"{start}+{length} {kind}: {piece}";

    private string TextOf(FoundDiagnostic diagnostic) => diagnostic.Start + (long)diagnostic.Length <= Text.Length
        ? Text.Substring((int)diagnostic.Start, (int)diagnostic.Length)
        : "past the end of the text";
}
