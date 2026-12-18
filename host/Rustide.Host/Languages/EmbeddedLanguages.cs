using System.Text.RegularExpressions;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>
/// Colors the regular expressions and JSON written in string literals (specs/editor/syntax-coloring.md, SYNTAX-070 and
/// SYNTAX-071): a string literal on the line after a <c>// lang=regex</c> or <c>// lang=json</c> comment. Roslyn's
/// public classifier does not color them, so this reads the string's value and gives the parts their shared names.
/// </summary>
internal static partial class EmbeddedLanguages
{
    /// <summary>Returns the colored parts of the regular expressions and JSON in the string literals of <paramref name="root"/> that touch <paramref name="span"/>.</summary>
    /// <param name="root">The document's syntax tree's root.</param>
    /// <param name="text">The document's text.</param>
    /// <param name="span">The range asked about.</param>
    /// <returns>Each part's range in the document and its shared classification name.</returns>
    public static IEnumerable<(TextSpan Span, string Classification)> Classify(SyntaxNode root, SourceText text, TextSpan span)
    {
        foreach (SyntaxToken token in root.DescendantTokens(span))
        {
            if (!token.IsKind(SyntaxKind.StringLiteralToken) || !token.Span.IntersectsWith(span))
            {
                continue;
            }
            int line = text.Lines.GetLineFromPosition(token.SpanStart).LineNumber;
            if (line == 0)
            {
                continue;
            }
            Match marker = LanguageComment().Match(text.Lines[line - 1].ToString());
            if (!marker.Success || StringValue.Read(token.Text, token.SpanStart) is not { } value)
            {
                continue;
            }
            IEnumerable<(int Start, int End, string Classification)> parts = marker.Groups[1].Value.Equals("regex", StringComparison.OrdinalIgnoreCase)
                ? RegexParts(value.Characters)
                : JsonParts(value.Characters);
            foreach ((int start, int end, string classification) in parts)
            {
                yield return (value.SourceSpan(start, end), classification);
            }
        }
    }

    [GeneratedRegex(@"^\s*//\s*lang(?:uage)?\s*=\s*(regex|json)\b", RegexOptions.IgnoreCase)]
    private static partial Regex LanguageComment();

    /// <summary>Returns the parts of the regular expression <paramref name="pattern"/> that have a color of their own; the rest keeps the string's color.</summary>
    private static IEnumerable<(int Start, int End, string Classification)> RegexParts(string pattern)
    {
        const string Anchor = "regex.anchor";
        const string CharacterClass = "regex.character-class";
        const string Group = "regex.group";
        bool isInClass = false;
        int index = 0;
        while (index < pattern.Length)
        {
            char character = pattern[index];
            int start = index;
            if (character == '\\' && index + 1 < pattern.Length)
            {
                char escaped = pattern[index + 1];
                index += 2;
                if (!isInClass && escaped == 'k' && index < pattern.Length && pattern[index] == '<')
                {
                    index = Math.Max(index, pattern.IndexOf('>', index) + 1);
                    yield return (start, index, Group);
                    continue;
                }
                if ((escaped is 'p' or 'P') && index < pattern.Length && pattern[index] == '{')
                {
                    index = Math.Max(index, pattern.IndexOf('}', index) + 1);
                }
                yield return (start, index, !isInClass && escaped is 'b' or 'B' or 'A' or 'z' or 'Z' or 'G' ? Anchor : CharacterClass);
                continue;
            }
            index++;
            if (isInClass)
            {
                if (character == ']')
                {
                    isInClass = false;
                    yield return (start, index, CharacterClass);
                }
                else if (character == '-' && start > 0 && pattern[start - 1] != '[' && index < pattern.Length && pattern[index] != ']')
                {
                    yield return (start, index, CharacterClass);
                }
                continue;
            }
            switch (character)
            {
                case '[':
                    isInClass = true;
                    if (index < pattern.Length && pattern[index] == '^')
                    {
                        index++;
                    }
                    yield return (start, index, CharacterClass);
                    break;
                case '^' or '$':
                    yield return (start, index, Anchor);
                    break;
                case '*' or '+' or '?':
                    if (index < pattern.Length && pattern[index] is '?' or '+')
                    {
                        index++;
                    }
                    yield return (start, index, Anchor);
                    break;
                case '{' when QuantifierEnd(pattern, index) is { } end:
                    index = end;
                    yield return (start, index, Anchor);
                    break;
                case '(':
                    if (index < pattern.Length && pattern[index] == '?')
                    {
                        index = GroupPrefixEnd(pattern, index + 1);
                    }
                    yield return (start, index, Group);
                    break;
                case ')' or '|':
                    yield return (start, index, Group);
                    break;
            }
        }
    }

    /// <summary>Returns where a <c>{n}</c>, <c>{n,}</c> or <c>{n,m}</c> quantifier whose brace is before <paramref name="index"/> ends, or <see langword="null"/> when the brace starts none.</summary>
    private static int? QuantifierEnd(string pattern, int index)
    {
        Match quantifier = Quantifier().Match(pattern, index);
        return quantifier.Success && quantifier.Index == index ? index + quantifier.Length : null;
    }

    [GeneratedRegex(@"\d+(,\d*)?\}\??")]
    private static partial Regex Quantifier();

    /// <summary>Returns where the prefix of a group that starts with <c>(?</c> ends, <paramref name="index"/> being just after the <c>?</c>: past a name in angle brackets or quotes, or past the construct's sign.</summary>
    private static int GroupPrefixEnd(string pattern, int index)
    {
        if (index >= pattern.Length)
        {
            return index;
        }
        char kind = pattern[index];
        if (kind == '<' && index + 1 < pattern.Length && pattern[index + 1] is '=' or '!')
        {
            return index + 2;
        }
        if (kind is '<' or '\'')
        {
            char closing = kind == '<' ? '>' : '\'';
            int end = pattern.IndexOf(closing, index + 1);
            return end < 0 ? index + 1 : end + 1;
        }
        return kind is ':' or '=' or '!' or '>' ? index + 1 : index;
    }

    /// <summary>Returns the parts of the JSON <paramref name="json"/> that have a color of their own: property names with their quotes, keywords, numbers and punctuation.</summary>
    private static IEnumerable<(int Start, int End, string Classification)> JsonParts(string json)
    {
        int index = 0;
        while (index < json.Length)
        {
            char character = json[index];
            int start = index;
            if (char.IsWhiteSpace(character))
            {
                index++;
            }
            else if (character is '{' or '}' or '[' or ']' or ':' or ',')
            {
                index++;
                yield return (start, index, "punctuation");
            }
            else if (character == '"')
            {
                index++;
                while (index < json.Length && json[index] != '"')
                {
                    index += json[index] == '\\' ? 2 : 1;
                }
                index = Math.Min(index + 1, json.Length);
                int next = index;
                while (next < json.Length && char.IsWhiteSpace(json[next]))
                {
                    next++;
                }
                yield return (start, index, next < json.Length && json[next] == ':' ? "json.property-name" : "string");
            }
            else if (char.IsDigit(character) || character == '-')
            {
                while (index < json.Length && (char.IsDigit(json[index]) || json[index] is '-' or '+' or '.' or 'e' or 'E'))
                {
                    index++;
                }
                yield return (start, index, "number");
            }
            else if (char.IsLetter(character))
            {
                while (index < json.Length && char.IsLetter(json[index]))
                {
                    index++;
                }
                string word = json[start..index];
                if (word is "true" or "false" or "null")
                {
                    yield return (start, index, "keyword");
                }
            }
            else
            {
                index++;
            }
        }
    }

    /// <summary>A string literal's value, with where each of its characters is written in the document.</summary>
    /// <param name="Characters">The value.</param>
    /// <param name="Positions">For each character of the value, where it starts in the document and how long it is written.</param>
    private sealed record StringValue(string Characters, IReadOnlyList<(int Start, int Length)> Positions)
    {
        /// <summary>Reads the value of the regular or verbatim string literal written as <paramref name="literal"/> at <paramref name="literalStart"/>.</summary>
        /// <returns>The value, or <see langword="null"/> for another kind of literal.</returns>
        public static StringValue? Read(string literal, int literalStart)
        {
            bool isVerbatim = literal.StartsWith("@\"", StringComparison.Ordinal);
            int index = isVerbatim ? 2 : literal.StartsWith('"') ? 1 : -1;
            if (index < 0)
            {
                return null;
            }
            int end = literal.Length > index && literal.EndsWith('"') ? literal.Length - 1 : literal.Length;
            System.Text.StringBuilder characters = new();
            List<(int Start, int Length)> positions = [];
            while (index < end)
            {
                int length = isVerbatim
                    ? literal[index] == '"' && index + 1 < end && literal[index + 1] == '"' ? 2 : 1
                    : literal[index] == '\\' && index + 1 < end ? 2 : 1;
                characters.Append(length == 2 && !isVerbatim ? Unescape(literal[index + 1]) : literal[index]);
                positions.Add((literalStart + index, length));
                index += length;
            }
            return new StringValue(characters.ToString(), positions);
        }

        /// <summary>Returns the document range of the value's characters from <paramref name="start"/> to <paramref name="end"/>.</summary>
        public TextSpan SourceSpan(int start, int end)
        {
            (int first, _) = Positions[start];
            (int lastStart, int lastLength) = Positions[Math.Max(start, end - 1)];
            return TextSpan.FromBounds(first, lastStart + lastLength);
        }

        private static char Unescape(char escaped) => escaped switch
        {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            _ => escaped,
        };
    }
}
