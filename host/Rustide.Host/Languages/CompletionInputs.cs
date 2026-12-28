using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Completion;
using Microsoft.CodeAnalysis.CSharp;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>What is different for the completion list of an input, a text that is in no document (IMMEDIATE-031, IMMEDIATE-033).</summary>
internal static class CompletionInputs
{
    /// <summary>The most characters that an input can have.</summary>
    private const int MaximumCharacters = 65_536;

    /// <summary>The most syntax nodes inside each other that an input can have: far more than anyone writes, and few enough for every part of Roslyn.</summary>
    public const int MaximumDepth = 500;

    /// <summary>The bytes of stack that the longest input can need, however it is nested. Only what is used takes memory.</summary>
    private const int LargeStack = 256 * 1024 * 1024;

    /// <summary>Returns why <paramref name="input"/> cannot be completed at any place, without a word of it, or <see langword="null"/> when it can.</summary>
    /// <param name="input">The input.</param>
    /// <returns>The reason, or <see langword="null"/>.</returns>
    public static string? ReasonAgainst(CompletionInput input)
    {
        string text = input.Text;
        if (input.Caret > text.Length)
        {
            return $"the caret {input.Caret} is outside the input, which is {text.Length} code units long";
        }
        int caret = (int)input.Caret;
        if (caret > 0 && caret < text.Length && char.IsSurrogatePair(text[caret - 1], text[caret]))
        {
            return $"the caret {caret} is between the two halves of a character";
        }
        // No text has more characters than code units, so most need no counting.
        if (text.Length > MaximumCharacters && text.EnumerateRunes().Count() > MaximumCharacters)
        {
            return $"the input has more than {MaximumCharacters} characters";
        }
        return IsNestedTooDeeply(text) ? $"the input is nested more than {MaximumDepth} levels deep" : null;
    }

    /// <summary>Returns whether <paramref name="text"/>, which someone has typed, is nested more than <see cref="MaximumDepth"/> levels deep, which Roslyn might not survive.</summary>
    /// <param name="text">The text.</param>
    /// <returns>Whether it is.</returns>
    public static bool IsNestedTooDeeply(string text) => text.Length > MaximumDepth && IsTooDeep(text);

    /// <summary>
    /// Returns the protocol entry for <paramref name="item"/>, identified as <paramref name="id"/>, or <see langword="null"/> for
    /// what cannot be put into an input: snippets, and what needs edits elsewhere. A type that is not imported gets its namespace.
    /// </summary>
    /// <param name="item">Roslyn's item.</param>
    /// <param name="id">The entry's identifier.</param>
    /// <returns>The entry, which always has a text to insert, or <see langword="null"/>.</returns>
    public static CompletionEntry? EntryOf(CompletionItem item, uint id)
    {
        CompletionEntry entry = CompletionEntries.EntryOf(item, id);
        if (entry.Kind == "snippet")
        {
            return null;
        }
        if (entry.IsFromUnimportedNamespace && entry.Kind != "extensionMethod")
        {
            return entry with { InsertionText = $"{entry.SecondaryText}.{entry.DisplayText}" };
        }
        return string.IsNullOrEmpty(entry.InsertionText) ? null : entry;
    }

    /// <summary>
    /// Returns whether <paramref name="text"/> is nested deeper than the limit. Roslyn's parser calls itself for each level, in some
    /// places without looking at how much of the stack is left, which would end the host. So it gets a large stack here, and only a
    /// text that is not nested deeply is parsed again as a part of the document.
    /// </summary>
    private static bool IsTooDeep(string text)
    {
        if (HasTooManyOpenBrackets(text))
        {
            return true;
        }
        bool isTooDeep = true;
        Thread thread = new(() => isTooDeep = IsTreeTooDeep(text), LargeStack) { IsBackground = true };
        thread.Start();
        thread.Join();
        return isTooDeep;
    }

    /// <summary>
    /// Returns whether more brackets are open at one place than the limit allows. It goes by the characters alone, also those of
    /// strings: with texts inside texts already the reading of the words takes Roslyn time and memory without end.
    /// </summary>
    private static bool HasTooManyOpenBrackets(string text)
    {
        int brackets = 0;
        int angleBrackets = 0;
        foreach (char character in text)
        {
            switch (character)
            {
                case '(' or '[' or '{':
                    brackets++;
                    break;
                case ')' or ']' or '}':
                    brackets = Math.Max(brackets - 1, 0);
                    break;
                case '<':
                    angleBrackets++;
                    break;
                case '>':
                    angleBrackets = Math.Max(angleBrackets - 1, 0);
                    break;
            }
            if (brackets > MaximumDepth || angleBrackets > MaximumDepth)
            {
                return true;
            }
        }
        return false;
    }

    private static bool IsTreeTooDeep(string text)
    {
        SyntaxNode root = CSharpSyntaxTree.ParseText(text, new CSharpParseOptions(kind: SourceCodeKind.Script)).GetRoot();
        Stack<(SyntaxNode Node, int Depth)> remaining = new([(root, 1)]);
        while (remaining.TryPop(out (SyntaxNode Node, int Depth) current))
        {
            if (current.Depth > MaximumDepth)
            {
                return true;
            }
            foreach (SyntaxNode child in current.Node.ChildNodes())
            {
                remaining.Push((child, current.Depth + 1));
            }
        }
        return false;
    }
}
