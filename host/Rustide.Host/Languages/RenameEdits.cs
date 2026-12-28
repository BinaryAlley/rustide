using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>
/// Splits what Roslyn changes in a text for a rename into one edit for each name, and others for what it writes in full (RENAME-029). The changes that Roslyn tells span several
/// names or half a declaration, and may even take away one line and put another one behind it, so both texts are compared word by word.
/// </summary>
internal static class RenameEdits
{
    /// <summary>The number of words that must be the same for the two texts to go on together after a difference.</summary>
    private const int SameWordCount = 3;

    /// <summary>The largest number of words that a difference is looked for in. What is longer becomes one edit.</summary>
    private const int MaximumDifference = 256;

    /// <summary>Returns the edits that make <paramref name="after"/> of <paramref name="before"/>.</summary>
    /// <param name="before">The text before the rename.</param>
    /// <param name="after">The text after it.</param>
    /// <param name="oldName">The name before the rename.</param>
    /// <param name="newName">The name after it.</param>
    /// <param name="kindAt">Returns what a position of the text before is part of, one of <see cref="Protocol.RenamePlaceKind"/>.</param>
    /// <returns>The edits, in order and not overlapping. An edit of a name replaces the whole name, with what is written directly before and behind it.</returns>
    public static IReadOnlyList<RenameEdit> Of(string before, string after, RenamedName oldName, RenamedName newName, Func<int, string> kindAt) =>
        [.. new Comparison(before, after, oldName, newName).Run().Select(edit => edit with { Kind = kindAt(edit.Span.Start) })];

    /// <summary>Cuts <paramref name="text"/> into words, with the <c>@</c> before them, and single characters.</summary>
    private static List<TextSpan> WordsOf(string text)
    {
        List<TextSpan> words = [];
        int end = text.Length;
        int position = 0;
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

    /// <summary>Compares a text with what takes its place.</summary>
    private sealed class Comparison(string text, string replacement, RenamedName oldName, RenamedName newName)
    {
        private readonly List<TextSpan> _before = WordsOf(text);
        private readonly List<TextSpan> _after = WordsOf(replacement);
        private readonly List<RenameEdit> _edits = [];

        public List<RenameEdit> Run()
        {
            (int before, int after) = (0, 0);
            while (before < _before.Count || after < _after.Count)
            {
                (int skippedBefore, int skippedAfter) = DifferenceAt(before, after);
                if (skippedBefore > 0 || skippedAfter > 0)
                {
                    TextSpan old = Joined(_before, before, skippedBefore, text.Length);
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
            return _edits;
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
            if (_edits.Count > 0 && _edits[^1] is var last && last.Span.End == edit.Span.Start)
            {
                if (last.Span.IsEmpty && last.NameOffset is null && edit.NameOffset is { } offset)
                {
                    _edits[^1] = edit with { Text = last.Text + edit.Text, NameOffset = last.Text.Length + offset };
                    return;
                }
                if (last.NameOffset is not null && edit.Span.IsEmpty)
                {
                    _edits[^1] = last with { Text = last.Text + edit.Text };
                    return;
                }
            }
            _edits.Add(edit);
        }

        /// <summary>Returns how many words of each text to leave out so that both go on in the same way, none when they already do.</summary>
        private (int Before, int After) DifferenceAt(int before, int after)
        {
            for (int count = 0; count <= MaximumDifference; count++)
            {
                // Words that are only new come first, because a name that is written in full is the usual difference.
                for (int skippedBefore = 0; skippedBefore <= count; skippedBefore++)
                {
                    if (GoOnTogether(before + skippedBefore, after + count - skippedBefore, count == 0 ? 1 : SameWordCount))
                    {
                        return (skippedBefore, count - skippedBefore);
                    }
                }
            }
            return (_before.Count - before, _after.Count - after);
        }

        // One word is enough where nothing is left out, and so is an old name that has become the new one.
        private bool GoOnTogether(int before, int after, int wordCount)
        {
            for (int index = 0; index < wordCount; index++)
            {
                (int nextBefore, int nextAfter) = (before + index, after + index);
                if (nextBefore >= _before.Count || nextAfter >= _after.Count)
                {
                    return nextBefore == _before.Count && nextAfter == _after.Count;
                }
                ReadOnlySpan<char> written = WordAt(text, _before[nextBefore]);
                ReadOnlySpan<char> renamed = WordAt(replacement, _after[nextAfter]);
                if (written.SequenceEqual(renamed))
                {
                    continue;
                }
                bool isRenamed = oldName.IsWrittenAs(written) && newName.IsWrittenAs(renamed);
                if (!isRenamed || index == 0)
                {
                    return isRenamed;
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
