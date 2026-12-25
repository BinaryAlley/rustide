using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Decides which code of a document a request to format is about (FORMAT-004, FORMAT-010, FORMAT-011 and FORMAT-015).</summary>
internal static class FormattedPlaces
{
    /// <summary>Returns the place that <paramref name="scope"/> means, whose offsets are inside the text.</summary>
    /// <param name="root">The syntax of the document.</param>
    /// <param name="text">The text of the document.</param>
    /// <param name="scope">What the frontend asked for.</param>
    /// <returns>The place, or <see langword="null"/> when nothing is formatted.</returns>
    public static TextSpan? Find(SyntaxNode root, SourceText text, FormatScope scope) => scope switch
    {
        FormatScope.Document => new TextSpan(0, text.Length),
        FormatScope.Range range => TextSpan.FromBounds((int)range.Start, (int)range.End),
        FormatScope.Pasted pasted => TextSpan.FromBounds(WithIndentation(text, (int)pasted.Start), (int)pasted.End),
        FormatScope.Typed { Character: "\n" } typed => BetweenBraces(root, text, (int)typed.End),
        FormatScope.Typed typed => BehindCharacter(root, text, typed.Character, (int)typed.End),
        _ => null,
    };

    /// <summary>Returns what the <c>;</c>, <c>}</c> or <c>{</c> that ends at <paramref name="end"/> formats. In comments and strings it is no such token.</summary>
    private static TextSpan? BehindCharacter(SyntaxNode root, SourceText text, string character, int end)
    {
        if (end == 0 || text[end - 1] != character[0])
        {
            return null;
        }
        SyntaxToken token = root.FindToken(end - 1);
        if (token.Span.Length != 1 || token.Span.End != end || token.Parent is null or InterpolationSyntax)
        {
            return null;
        }
        return token.Kind() switch
        {
            // In the head of a `for` the statement does not end here: this formats what is before it.
            SyntaxKind.SemicolonToken when token.Parent is ForStatementSyntax => From(text, token.Parent, end),
            SyntaxKind.SemicolonToken or SyntaxKind.CloseBraceToken => From(text, WholeOf(token.Parent), end),
            SyntaxKind.OpenBraceToken => From(text, OwnerOf(token.Parent), EndOfPair(text, token)),
            _ => null,
        };
    }

    /// <summary>Returns the head and the braces around the caret at <paramref name="caret"/>, when only white space is between them after Enter.</summary>
    private static TextSpan? BetweenBraces(SyntaxNode root, SourceText text, int caret)
    {
        int lineStart = caret;
        while (lineStart > 0 && text[lineStart - 1] is ' ' or '\t')
        {
            lineStart--;
        }
        if (lineStart == 0 || text[lineStart - 1] is not ('\n' or '\r'))
        {
            return null;
        }
        int before = lineStart;
        while (before > 0 && WhiteSpaceEdits.IsWhiteSpace(text[before - 1]))
        {
            before--;
        }
        int after = caret;
        while (after < text.Length && WhiteSpaceEdits.IsWhiteSpace(text[after]))
        {
            after++;
        }
        if (before == 0 || after == text.Length)
        {
            return null;
        }
        SyntaxToken open = root.FindToken(before - 1);
        SyntaxToken close = root.FindToken(after);
        bool isPair = open.IsKind(SyntaxKind.OpenBraceToken) && close.IsKind(SyntaxKind.CloseBraceToken) && open.Span.End == before && close.SpanStart == after
            && open.Parent == close.Parent;
        return isPair && open.Parent is { } parent and not InterpolationSyntax ? From(text, OwnerOf(parent), close.Span.End) : null;
    }

    /// <summary>Returns the place from the beginning of <paramref name="node"/>, with the indentation before it, to <paramref name="end"/>.</summary>
    private static TextSpan From(SourceText text, SyntaxNode node, int end) => TextSpan.FromBounds(WithIndentation(text, node.SpanStart), end);

    /// <summary>Returns the beginning of the line of <paramref name="start"/> when only white space is before it there, else <paramref name="start"/>.</summary>
    private static int WithIndentation(SourceText text, int start)
    {
        int lineStart = text.Lines.GetLineFromPosition(start).Start;
        for (int index = lineStart; index < start; index++)
        {
            if (!WhiteSpaceEdits.IsWhiteSpace(text[index]))
            {
                return start;
            }
        }
        return lineStart;
    }

    /// <summary>
    /// Returns the largest statement or member that ends where <paramref name="node"/> does: the last statement of an `if` without braces ends the
    /// `if` as well. What is around a member or a block is not part of it.
    /// </summary>
    private static SyntaxNode WholeOf(SyntaxNode node)
    {
        SyntaxNode whole = node;
        while (whole.Parent is StatementSyntax or ElseClauseSyntax or CatchClauseSyntax or FinallyClauseSyntax or AccessorDeclarationSyntax
                or AnonymousFunctionExpressionSyntax or BaseMethodDeclarationSyntax or BasePropertyDeclarationSyntax or AccessorListSyntax
            && whole.Parent is not BlockSyntax
            && whole.Parent.Span.End == node.Span.End)
        {
            whole = whole.Parent;
        }
        return whole;
    }

    /// <summary>Returns what the braces of <paramref name="node"/> belong to: the statement or member with the head before them.</summary>
    private static SyntaxNode OwnerOf(SyntaxNode node) => node is BlockSyntax or AccessorListSyntax && node.Parent is { } owner and not (BlockSyntax or GlobalStatementSyntax or SwitchSectionSyntax)
        ? owner
        : node;

    /// <summary>Returns the end of the closing brace directly behind <paramref name="open"/>, which the editor adds, or else that of <paramref name="open"/>.</summary>
    private static int EndOfPair(SourceText text, SyntaxToken open)
    {
        SyntaxToken next = open.GetNextToken();
        bool isPair = next.IsKind(SyntaxKind.CloseBraceToken) && next.Parent == open.Parent
            && text.Lines.GetLineFromPosition(open.SpanStart).LineNumber == text.Lines.GetLineFromPosition(next.SpanStart).LineNumber;
        return isPair ? next.Span.End : open.Span.End;
    }
}
