using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Reads what the host answered to completion, description and commit requests.</summary>
internal static class CompletionResults
{
    /// <summary>The accessibility names the protocol writes.</summary>
    public static readonly IReadOnlySet<string> AccessibilityNames = new HashSet<string>(StringComparer.Ordinal) { "public", "protected", "internal", "private" };

    /// <summary>Returns the completed list, failing when the outcome is not completed.</summary>
    public static CompletionOutcome.Completed Completed(CompletionOutcome outcome) => Assert.IsType<CompletionOutcome.Completed>(outcome);

    /// <summary>Returns the entries whose display text is <paramref name="displayText"/>.</summary>
    public static IReadOnlyList<CompletionEntry> EntriesNamed(CompletionOutcome outcome, string displayText) =>
        [.. Completed(outcome).Entries.Where(entry => entry.DisplayText == displayText)];

    /// <summary>Returns the one entry whose display text is <paramref name="displayText"/> and whose kind is <paramref name="kind"/>.</summary>
    public static CompletionEntry EntryOf(CompletionOutcome outcome, string displayText, string kind)
    {
        CompletionEntry[] matches = [.. EntriesNamed(outcome, displayText).Where(entry => entry.Kind == kind)];
        Assert.True(matches.Length == 1, $"expected one {kind} entry `{displayText}`, found {matches.Length}; entries with that name: {Describe(EntriesNamed(outcome, displayText))}");
        return matches[0];
    }

    /// <summary>Returns the parts of a description, failing when the outcome is not described.</summary>
    public static IReadOnlyList<DescriptionPart> PartsOf(CompletionDescriptionOutcome outcome) => Assert.IsType<CompletionDescriptionOutcome.Described>(outcome).Parts;

    /// <summary>Returns a description's text, its parts joined, with line feeds for line breaks.</summary>
    public static string TextOf(CompletionDescriptionOutcome outcome) => string.Concat(PartsOf(outcome).Select(part => part.Text)).ReplaceLineEndings("\n");

    /// <summary>Returns the lines of a description's text.</summary>
    public static string[] LinesOf(CompletionDescriptionOutcome outcome) => TextOf(outcome).Split('\n');

    /// <summary>
    /// Returns the classification of each part, in the first line of the description, whose text without surrounding
    /// white space is <paramref name="text"/>. Fails when there is no such part.
    /// </summary>
    public static IReadOnlyList<string?> ClassificationsInFirstLine(CompletionDescriptionOutcome outcome, string text)
    {
        DescriptionPart[] firstLine = [.. PartsOf(outcome).TakeWhile(part => !part.Text.Contains('\n', StringComparison.Ordinal) && !part.Text.Contains('\r', StringComparison.Ordinal))];
        string?[] classifications = [.. firstLine.Where(part => part.Text.Trim() == text).Select(part => part.Classification)];
        Assert.True(
            classifications.Length > 0,
            $"no part `{text}` in the first line: {string.Join("", firstLine.Select(part => $"[{part.Classification}:{part.Text}]"))}");
        return classifications;
    }

    /// <summary>
    /// Returns <paramref name="text"/> with <paramref name="edits"/> made, after checking that they are in order, do not
    /// overlap and fit the text, as the protocol promises.
    /// </summary>
    public static string Apply(string text, IReadOnlyList<DocumentChange> edits)
    {
        StringBuilder edited = new();
        int position = 0;
        foreach (DocumentChange edit in edits)
        {
            Assert.True(edit.Start >= position, $"the edit at {edit.Start} starts before {position}, the end of the edit before it");
            Assert.True(edit.End >= edit.Start, $"the edit at {edit.Start} ends before it starts, at {edit.End}");
            Assert.True(edit.End <= text.Length, $"the edit at {edit.Start} ends at {edit.End}, after the text, which is {text.Length} code units long");
            edited.Append(text, position, (int)edit.Start - position).Append(edit.Text);
            position = (int)edit.End;
        }
        return edited.Append(text, position, text.Length - position).ToString();
    }

    /// <summary>
    /// Returns where the caret goes in the edited text: <paramref name="caret"/>, or, when it is <see langword="null"/>,
    /// right after the last edit's text.
    /// </summary>
    public static int CaretAfter(IReadOnlyList<DocumentChange> edits, uint? caret)
    {
        if (caret is { } given)
        {
            return (int)given;
        }
        Assert.NotEmpty(edits);
        long shift = edits.Take(edits.Count - 1).Sum(edit => edit.Text.Length - (long)(edit.End - edit.Start));
        DocumentChange last = edits[^1];
        return (int)(last.Start + shift + last.Text.Length);
    }

    private static string Describe(IEnumerable<CompletionEntry> entries) => string.Join("; ", entries.Select(entry => entry.ToString()));
}
