using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests that what <see cref="HostSession"/> tells about a document depends on its text only, never on the edits that made it
/// (DIAG-001 and DIAG-004): after every edit the answer is that for a document that is opened with the same text.
/// </summary>
public sealed class HostSessionDiagnosticsAfterEditsTests(DiagnosticsSolution solution) : IClassFixture<DiagnosticsSolution>
{
    /// <summary>How many edits a sample gets, one after the other.</summary>
    private const int EditCount = 150;

    private const string Statements = """
        namespace App;

        internal sealed class Use
        {
            private static int Main()
            {
                int count = Shells.Count(3);
                System.Console.WriteLine(count);
            }

            private int Read(int value) => value;
        }

        internal static class Shells
        {
            public static int Count(int value)
            {
                if (value > 0)
                {
                    return value;
                }
                for (int index = 0; index < value; index++) { value += index; }
                return new int[] { 1, 2, value }[0];
            }
        }

        """;

    private const string Declarations = """
        using System;
        using System.Collections.Generic;

        namespace App
        {
            /// <summary>Holds <see cref="Use"/>.</summary>
            [Obsolete("old")]
            internal class Use<T> : List<T>, IDisposable where T : class, new()
            {
                private readonly Dictionary<string, int[]> _known = new() { ["a"] = [1, 2], ["b"] = [] };

                public event Action? Changed;

                public (int First, string Second) Pair { get; set; } = (1, "é𝄞");

                public string this[int index] => index switch { 0 => "none", > 5 and < 9 => $"{index:N0} of {Pair.First}", _ => string.Empty };

                public void Dispose() => Changed?.Invoke();
            }

            internal enum Shade { Light, Dark = 4 }

            internal record struct Mark(int Value, string Name = "m");
        }

        """;

    private const string TextsAndDirectives = """"
        #nullable enable
        using System.Linq;

        int count = 3; // the end of a line
        /* a comment
           of two lines */
        string raw = """
            some "raw" text
            """;
        string verbatim = @"C:\folder
        and a line";
        char letter = 'a';
        #if DEBUG
        count++;
        #else
        count--;
        #endif
        #region Queries
        var found = from each in new[] { 1, 2 } where each > count orderby each select each * 2;
        #endregion
        try { Print(raw + verbatim + letter); } catch (System.Exception problem) when (count > 1) { throw; } finally { count = 0; }

        void Print(string text)
        {
            System.Console.WriteLine($"{text} {found.Count()}");
        }

        """";

    // What is typed or pasted: what opens, closes or ends something, and words that begin something.
    private static readonly string[] Pieces =
    [
        "{", "}", "(", ")", "[", "]", "<", ">", ";", ",", ".", ":", "=", "=>", "?", "\"", "\"\"\"", "$\"{", "'", "@\"", "//", "/*", "*/", "\n", "\r\n", "\n\n", " ", "x", "1", "#",
        "\n#if A\n", "\n#endif\n", "\n#region a\n", " if ", " class ", " return ", " new ", " int late = 1", " async ", " await ", " yield ", " from a in b ", "é", "𝄞", "{ }", "\n}\n", "Missing();",
    ];

    /// <summary>
    /// Covers DIAG-004: a missing <c>;</c> is missing behind the text that needs it, also when the answer comes after an edit elsewhere.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenTheTextIsEditedFarFromAMissingEnd_ShouldLeaveTheDiagnosticAtItsPlace()
    {
        // Arrange
        string text = Statements.ReplaceLineEndings("\n");
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        await solution.AskAsync(solution.UsePath, version);
        int end = text.IndexOf("WriteLine(count);", StringComparison.Ordinal) + "WriteLine(count)".Length;
        (text, IReadOnlyList<FoundDiagnostic> before) = await ChangeAsync(solution.UsePath, text, new Edit(end, 1, ""));

        // Act
        (_, IReadOnlyList<FoundDiagnostic> after) = await ChangeAsync(solution.UsePath, text, new Edit(text.IndexOf("Shells.", StringComparison.Ordinal) + 6, 0, "y"));

        // Assert
        Assert.Equal((uint)end, Assert.Single(before, each => each.Id == "CS1002").Start);
        Assert.Equal((uint)end + 1, Assert.Single(after, each => each.Id == "CS1002").Start);
    }

    /// <summary>Covers DIAG-001, DIAG-004, DIAG-007 and DIAG-009: random edits, in a file of a project, in one without a project and in a script.</summary>
    [Theory]
    [InlineData("statements", "App/Use.cs", Statements, 1)]
    [InlineData("statements", "App/Use.cs", Statements, 2)]
    [InlineData("declarations", "App/Use.cs", Declarations, 3)]
    [InlineData("declarations", "App/Use.cs", Declarations, 4)]
    [InlineData("texts and directives", "App/Use.cs", TextsAndDirectives, 5)]
    [InlineData("texts and directives", "App/Use.cs", TextsAndDirectives, 6)]
    [InlineData("a loose file", null, Statements, 7)]
    [InlineData("a loose file", null, Declarations, 8)]
    [InlineData("a script", ".csx", TextsAndDirectives, 9)]
    [InlineData("a sample with every kind of type", null, SampleCode.Orchard, 10)]
    public async Task RunAsync_WhenADocumentWasEdited_ShouldTellTheSameAsForANewOne(string testCase, string? place, string sample, int seed)
    {
        // Arrange
        string path = place switch
        {
            null => SampleCode.LoosePath,
            ".csx" => Path.ChangeExtension(SampleCode.LoosePath, place),
            _ => solution.PathOf(place),
        };
        Random random = new(seed);
        string text = sample.ReplaceLineEndings("\n");
        List<(string Text, Edit Edit, IReadOnlyList<FoundDiagnostic> Found)> answers = [];
        ulong version = await solution.OpenAsync(path, text);
        await solution.AskAsync(path, version);

        // Act: the document is opened only once, so that whatever the edits leave behind adds up.
        Edit? undo = null;
        for (int index = 0; index < EditCount; index++)
        {
            // Half of the edits are taken back, so that the text stays code.
            Edit edit = undo ?? NextEdit(random, text);
            undo = undo is null && random.Next(2) == 0 ? new Edit(edit.Start, edit.Text.Length, text.Substring(edit.Start, edit.Length)) : null;
            (text, IReadOnlyList<FoundDiagnostic> found) = await ChangeAsync(path, text, edit);
            answers.Add((text, edit, found));
        }

        // Assert
        List<string> different = [];
        foreach ((string edited, Edit edit, IReadOnlyList<FoundDiagnostic> found) in answers)
        {
            IReadOnlyList<FoundDiagnostic> expected = DiagnosticsSolution.DiagnosticsOf(await solution.FindInAsync(path, edited));
            if (!expected.SequenceEqual(found))
            {
                different.Add($"{edit}\n  only for a new one: {Described(expected.Except(found))}\n  only after edits: {Described(found.Except(expected))}\n{edited}");
            }
        }
        Assert.True(different.Count == 0, $"{testCase}, seed {seed}: {different.Count} of {EditCount} answers differ, the first after {different.FirstOrDefault()}");
    }

    private static string Described(IEnumerable<FoundDiagnostic> diagnostics) =>
        string.Join(", ", diagnostics.Select(each => $"{each.Id} at {each.Start} of {each.Length}"));

    // Returns an edit that deletes, inserts or replaces something short at a random place, but no half of a character.
    private static Edit NextEdit(Random random, string text)
    {
        int start = WholeCharacterAt(text, random.Next(text.Length + 1));
        int kind = random.Next(3);
        int longest = random.Next(4) == 0 ? 40 : 3;
        int end = kind == 0 ? start : WholeCharacterAt(text, Math.Min(start + random.Next(1, longest + 1), text.Length));
        return new Edit(start, Math.Max(end - start, 0), kind == 1 ? "" : Pieces[random.Next(Pieces.Length)]);
    }

    private static int WholeCharacterAt(string text, int place) => place > 0 && place < text.Length && char.IsLowSurrogate(text[place]) ? place - 1 : place;

    // Sends `edit` of `text`, the text of the document at `path`, and returns the new text and what is told about it.
    private async Task<(string Text, IReadOnlyList<FoundDiagnostic> Found)> ChangeAsync(string path, string text, Edit edit)
    {
        ulong version = solution.NextNumber();
        await solution.Host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "documentChangedNotification",
            body = new { path, version, changes = new[] { new { start = edit.Start, end = edit.Start + edit.Length, text = edit.Text } } },
        }));
        JsonNode outcome = await solution.AskAsync(path, version);
        return (string.Concat(text.AsSpan(0, edit.Start), edit.Text, text.AsSpan(edit.Start + edit.Length)), DiagnosticsSolution.DiagnosticsOf(outcome));
    }

    /// <summary>An edit of a text.</summary>
    /// <param name="Start">Where it begins, in UTF-16 code units.</param>
    /// <param name="Length">How much it takes away, in UTF-16 code units.</param>
    /// <param name="Text">What it puts there.</param>
    private sealed record Edit(int Start, int Length, string Text);
}
