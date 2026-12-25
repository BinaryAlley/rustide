using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Formatting;
using Microsoft.CodeAnalysis.Options;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Formats code of a document (specs/editor/formatting.md, FORMAT-004 to FORMAT-011). Uses Roslyn's public APIs only.</summary>
internal static class CodeFormatting
{
    private const uint LargestSize = 64;

    /// <summary>Returns what makes no sense in a request for a document with <paramref name="text"/> (FORMAT-021).</summary>
    /// <param name="text">The text of the document.</param>
    /// <param name="scope">Which code is to be formatted.</param>
    /// <param name="style">What the editor uses for the document.</param>
    /// <returns>What is wrong, or <see langword="null"/> when the request can be answered.</returns>
    public static string? WhatIsWrong(SourceText text, FormatScope scope, FormatStyle style)
    {
        if (style.IndentSize is 0 or > LargestSize || style.TabSize is 0 or > LargestSize)
        {
            return $"an indentation of {style.IndentSize} columns with tabs of {style.TabSize} is not from 1 to {LargestSize}";
        }
        if (style.LineEnding is not ("\n" or "\r\n" or "\r"))
        {
            return "the line ending is none of the three that text can have";
        }
        if (scope is FormatScope.Typed { Character: not (";" or "}" or "{" or "\n") })
        {
            return "the typed character is none that formats code";
        }
        (uint start, uint end) = scope switch
        {
            FormatScope.Range range => (range.Start, range.End),
            FormatScope.Pasted pasted => (pasted.Start, pasted.End),
            FormatScope.Typed typed => (typed.End, typed.End),
            _ => (0U, 0U),
        };
        if (start > end || end > text.Length)
        {
            return $"the range {start}..{end} does not fit the text, which is {text.Length} code units long";
        }
        return IsInsideCharacter(text, (int)start) || IsInsideCharacter(text, (int)end) ? $"the range {start}..{end} begins or ends inside a character" : null;
    }

    /// <summary>Finds the edits that format the code of <paramref name="document"/> that <paramref name="scope"/> means.</summary>
    /// <param name="document">The document.</param>
    /// <param name="scope">Which code is formatted, checked by <see cref="WhatIsWrong"/>.</param>
    /// <param name="style">What the editor uses for the document, checked as well.</param>
    /// <param name="cancellationToken">Cancels the formatting.</param>
    /// <returns>The edits, in order and not overlapping, which change only white space of code inside that place.</returns>
    public static async Task<IReadOnlyList<DocumentChange>> FormatAsync(Document document, FormatScope scope, FormatStyle style, CancellationToken cancellationToken)
    {
        SourceText text = await document.GetTextAsync(cancellationToken).ConfigureAwait(false);
        if (await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not { } root || FormattedPlaces.Find(root, text, scope) is not { } place)
        {
            return [];
        }
        OptionSet options = await FormattingStyle.OptionsAsync(document, style, cancellationToken).ConfigureAwait(false);
        IList<TextChange> changes = Formatter.GetFormattedTextChanges(root, [place], document.Project.Solution.Workspace, options, cancellationToken);
        // The line of the caret has nothing but the indentation that the editor gave it.
        TextSpan? caretLine = scope is FormatScope.Typed { Character: "\n" } enter ? text.Lines.GetLineFromPosition((int)enter.End).Span : null;
        return
        [
            .. changes
                .OrderBy(change => change.Span.Start)
                .SelectMany(change => WhiteSpaceEdits.Between(text.ToString(change.Span), change.Span.Start, change.NewText ?? string.Empty))
                .Where(edit => place.Contains(edit.Span) && caretLine?.Contains(edit.Span) != true && !IsInText(root, edit.Span))
                .Select(edit => new DocumentChange((uint)edit.Span.Start, (uint)edit.Span.End, edit.NewText ?? string.Empty)),
        ];
    }

    /// <summary>
    /// Returns whether <paramref name="place"/>, which has only white space, is inside a string, a comment or code that is switched off, where it
    /// stays as it is (FORMAT-007). Each line of a documentation comment with slashes is indented on its own, so it does not count.
    /// </summary>
    private static bool IsInText(SyntaxNode root, TextSpan place)
    {
        SyntaxToken token = root.FindToken(place.Start);
        if (token.Parent is InterpolatedStringTextSyntax && token.Span.IntersectsWith(place))
        {
            return true;
        }
        if (token.SpanStart < place.Start && place.Start < token.Span.End)
        {
            return true;
        }
        SyntaxTrivia trivia = root.FindTrivia(place.Start);
        return trivia.SpanStart < place.Start
            && trivia.Kind() is SyntaxKind.SingleLineCommentTrivia or SyntaxKind.MultiLineCommentTrivia or SyntaxKind.MultiLineDocumentationCommentTrivia
                or SyntaxKind.DisabledTextTrivia;
    }

    private static bool IsInsideCharacter(SourceText text, int offset) =>
        offset > 0 && offset < text.Length && char.IsSurrogatePair(text[offset - 1], text[offset]);
}
