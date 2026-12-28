using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>
/// Splits what Roslyn changes in a text for a rename into one edit for each name, and others for what it writes in full (RENAME-029). Roslyn tells changes that span
/// several names or half a declaration, so both texts are compared word by word.
/// </summary>
internal static class RenameEdits
{
    /// <summary>The number of words that must be the same for the two texts to go on together after a difference.</summary>
    private const int SameWordCount = 3;

    /// <summary>The largest number of words that a difference is looked for in. What is longer becomes one edit.</summary>
    private const int MaximumDifference = 256;

    /// <summary>Returns the edits that make <paramref name="changes"/> in <paramref name="text"/>.</summary>
    /// <param name="text">The text before the rename.</param>
    /// <param name="changes">The changes, not overlapping.</param>
    /// <param name="oldName">The name before the rename.</param>
    /// <param name="newName">The name after it.</param>
    /// <param name="kindAt">Returns what a position of the text is part of, one of <see cref="Protocol.RenamePlaceKind"/>.</param>
    /// <returns>The edits, in order and not overlapping. An edit of a name replaces the whole name, with what is written directly before and behind it.</returns>
    public static IReadOnlyList<RenameEdit> Of(string text, IEnumerable<TextChange> changes, RenamedName oldName, RenamedName newName, Func<int, string> kindAt)
    {
        List<RenameEdit> edits = [];
        foreach ((TextSpan span, string replacement) in OfWholeWords(text, changes))
        {
            new Comparison(text, span, replacement, oldName, newName, edits).Run();
        }
        return [.. edits.Select(edit => edit with { Kind = kindAt(edit.Span.Start) })];
    }

    /// <summary>Returns <paramref name="changes"/> in order, each widened to whole words, with those that then touch each other made one.</summary>
    private static List<(TextSpan Span, string Replacement)> OfWholeWords(string text, IEnumerable<TextChange> changes)
    {
        List<(TextSpan Span, string Replacement)> whole = [];
        foreach (TextChange change in changes.OrderBy(change => change.Span.Start).ThenBy(change => change.Span.End))
        {
            string replacement = change.NewText ?? "";
            int start = change.Span.Start;
            while (start > 0 && (SyntaxFacts.IsIdentifierPartCharacter(text[start - 1]) || text[start - 1] == '@'))
            {
                start--;
            }
            if (whole.Count > 0 && start <= whole[^1].Span.End)
            {
                // The change before reaches to the end of its word, which may be behind the start of this change.
                (TextSpan before, string replaced) = whole[^1];
                int shared = before.End - change.Span.Start;
                string joined = shared >= 0 ? replaced[..^shared] : replaced + text[before.End..change.Span.Start];
                whole[^1] = WithWordEnd(text, before.Start, change.Span.End, joined + replacement);
            }
            else
            {
                whole.Add(WithWordEnd(text, start, change.Span.End, text[start..change.Span.Start] + replacement));
            }
        }
        return whole;
    }

    private static (TextSpan Span, string Replacement) WithWordEnd(string text, int start, int changeEnd, string replacement)
    {
        int end = changeEnd;
        while (end < text.Length && SyntaxFacts.IsIdentifierPartCharacter(text[end]))
        {
            end++;
        }
        return (TextSpan.FromBounds(start, end), replacement + text[changeEnd..end]);
    }

    /// <summary>Cuts <paramref name="text"/> into words, with the <c>@</c> before them, and single characters.</summary>
    private static List<TextSpan> WordsOf(string text, int start, int end)
    {
        List<TextSpan> words = [];
        int position = start;
        while (position < end)
        {
            int next = position + 1;
            if (SyntaxFacts.IsIdentifierPartCharacter(text[position]) || (text[position] == '@' && next < end && SyntaxFacts.IsIdentifierStartCharacter(text[next])))
            {
                while (next < end && SyntaxFacts.IsIdentifierPartCharacter(text[next]))
                {
                    next++;
                }
            }
            else if (next < end && ((text[position] == '\r' && text[next] == '\n') || char.IsSurrogatePair(text[position], text[next])))
            {
                next++;
            }
            words.Add(TextSpan.FromBounds(position, next));
            position = next;
        }
        return words;
    }

    /// <summary>Compares one changed part of a text with what takes its place.</summary>
    private sealed class Comparison(string text, TextSpan span, string replacement, RenamedName oldName, RenamedName newName, List<RenameEdit> edits)
    {
        private readonly List<TextSpan> _before = WordsOf(text, span.Start, span.End);
        private readonly List<TextSpan> _after = WordsOf(replacement, 0, replacement.Length);

        public void Run()
        {
            (int before, int after) = (0, 0);
            while (before < _before.Count || after < _after.Count)
            {
                (int skippedBefore, int skippedAfter) = DifferenceAt(before, after);
                if (skippedBefore > 0 || skippedAfter > 0)
                {
                    TextSpan old = Joined(_before, before, skippedBefore, span.End);
                    TextSpan renewed = Joined(_after, after, skippedAfter, replacement.Length);
                    Add(new RenameEdit(old, replacement[renewed.Start..renewed.End], NameOffset: null, Kind: ""));
                    before += skippedBefore;
                    after += skippedAfter;
                    continue;
                }
                ReadOnlySpan<char> written = WordAt(text, _before[before]);
                ReadOnlySpan<char> renamed = WordAt(replacement, _after[after]);
                if (!written.SequenceEqual(renamed))
                {
                    Add(new RenameEdit(_before[before], renamed.ToString(), NameOffset: 0, Kind: ""));
                }
                before++;
                after++;
            }
        }

        private static ReadOnlySpan<char> WordAt(string text, TextSpan word) => text.AsSpan(word.Start, word.Length);

        // The part that `count` words from `first` on take, or an empty one before the word that comes next.
        private static TextSpan Joined(List<TextSpan> words, int first, int count, int end)
        {
            int start = first < words.Count ? words[first].Start : end;
            return TextSpan.FromBounds(start, count == 0 ? start : words[first + count - 1].End);
        }

        /// <summary>Adds an edit. What is written directly before or behind a name is part of the edit of the name.</summary>
        private void Add(RenameEdit edit)
        {
            if (edits.Count > 0 && edits[^1] is var last && last.Span.End == edit.Span.Start)
            {
                if (last.Span.IsEmpty && last.NameOffset is null && edit.NameOffset is { } offset)
                {
                    edits[^1] = edit with { Text = last.Text + edit.Text, NameOffset = last.Text.Length + offset };
                    return;
                }
                if (last.NameOffset is not null && edit.Span.IsEmpty)
                {
                    edits[^1] = last with { Text = last.Text + edit.Text };
                    return;
                }
            }
            edits.Add(edit);
        }

        /// <summary>Returns how many words of each text to leave out so that both go on in the same way, none when they already do.</summary>
        private (int Before, int After) DifferenceAt(int before, int after)
        {
            for (int count = 0; count <= MaximumDifference; count++)
            {
                // Words that are only new come first, because a name that is written in full is the usual difference.
                for (int skippedBefore = 0; skippedBefore <= count; skippedBefore++)
                {
                    if (GoOnTogether(before + skippedBefore, after + count - skippedBefore))
                    {
                        return (skippedBefore, count - skippedBefore);
                    }
                }
            }
            return (_before.Count - before, _after.Count - after);
        }

        private bool GoOnTogether(int before, int after)
        {
            for (int index = 0; index < SameWordCount; index++)
            {
                (int nextBefore, int nextAfter) = (before + index, after + index);
                if (nextBefore >= _before.Count || nextAfter >= _after.Count)
                {
                    return nextBefore == _before.Count && nextAfter == _after.Count;
                }
                ReadOnlySpan<char> written = WordAt(text, _before[nextBefore]);
                ReadOnlySpan<char> renamed = WordAt(replacement, _after[nextAfter]);
                if (!written.SequenceEqual(renamed) && !(oldName.IsWrittenAs(written) && newName.IsWrittenAs(renamed)))
                {
                    return false;
                }
            }
            return true;
        }
    }
}

/// <summary>An edit of a rename.</summary>
/// <param name="Span">What is replaced. For the edit of a name it is that name, with its <c>@</c>.</param>
/// <param name="Text">What takes its place.</param>
/// <param name="NameOffset">Where the new name begins in <paramref name="Text"/>, or <see langword="null"/> when this is not the edit of a name.</param>
/// <param name="Kind">What <paramref name="Span"/> is part of, one of <see cref="Protocol.RenamePlaceKind"/>.</param>
internal sealed record RenameEdit(TextSpan Span, string Text, int? NameOffset, string Kind);

/// <summary>A name and the ways to write it: with <c>@</c>, and that of an attribute without its ending.</summary>
/// <param name="Name">The name, without <c>@</c>.</param>
internal readonly record struct RenamedName(string Name)
{
    /// <summary>The ending that the name of an attribute may be written without.</summary>
    public const string AttributeEnding = "Attribute";

    /// <summary>Returns whether <paramref name="word"/> is a way to write the name.</summary>
    /// <param name="word">The word.</param>
    /// <returns>Whether it is.</returns>
    public bool IsWrittenAs(ReadOnlySpan<char> word)
    {
        ReadOnlySpan<char> written = word is ['@', .. var rest] ? rest : word;
        return written.SequenceEqual(Name)
            || (Name.Length > AttributeEnding.Length && Name.EndsWith(AttributeEnding, StringComparison.Ordinal) && written.SequenceEqual(Name.AsSpan(..^AttributeEnding.Length)));
    }
}
