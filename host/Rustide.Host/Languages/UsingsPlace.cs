using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>A place of a file that has using directives of its own: the top of the file, or that of a namespace (USINGS-023).</summary>
/// <param name="Span">From where directives can begin to the first code behind them.</param>
/// <param name="Directives">Its <c>using</c> and <c>extern alias</c> directives in the order of the text.</param>
/// <param name="IsBroken">Whether one of them has an error of syntax or stands behind other code (USINGS-029).</param>
internal sealed record UsingsPlace(TextSpan Span, IReadOnlyList<SyntaxNode> Directives, bool IsBroken)
{
    /// <summary>Whether preprocessor directives stand between the directives, so that they cannot be sorted (USINGS-024).</summary>
    public bool IsInterrupted => Directives.Skip(1).Any(directive => directive.ContainsDirectives);

    /// <summary>Finds the places of a file.</summary>
    /// <param name="root">The file.</param>
    /// <returns>The places in the order of the text, also those without directives.</returns>
    public static IReadOnlyList<UsingsPlace> In(SyntaxNode root) =>
    [
        .. root.DescendantNodesAndSelf(node => node is CompilationUnitSyntax or BaseNamespaceDeclarationSyntax).Select(node => node switch
        {
            CompilationUnitSyntax unit => Of(unit.Externs, unit.Usings, 0, unit.GetFirstToken(includeZeroWidth: true), [.. unit.AttributeLists, .. unit.Members]),
            NamespaceDeclarationSyntax block => Behind(block, block.OpenBraceToken),
            FileScopedNamespaceDeclarationSyntax scoped => Behind(scoped, scoped.SemicolonToken),
            _ => null,
        }).OfType<UsingsPlace>(),
    ];

    private static UsingsPlace Behind(BaseNamespaceDeclarationSyntax space, SyntaxToken opening) =>
        Of(space.Externs, space.Usings, opening.Span.End, opening.GetNextToken(includeZeroWidth: true), [.. space.Members]);

    private static UsingsPlace Of(IEnumerable<SyntaxNode> externs, IEnumerable<SyntaxNode> usings, int start, SyntaxToken first, IReadOnlyList<SyntaxNode> others)
    {
        IReadOnlyList<SyntaxNode> directives = [.. externs.Concat(usings).OrderBy(directive => directive.SpanStart)];
        SyntaxToken next = directives.Count == 0 ? first : directives[^1].GetLastToken(includeZeroWidth: true).GetNextToken(includeZeroWidth: true);
        bool isBroken = directives.Any(IsWrong) || (directives.Count > 0 && others.Any(other => other.SpanStart < directives[^1].SpanStart));
        return new UsingsPlace(TextSpan.FromBounds(start, Math.Max(start, next.SpanStart)), directives, isBroken);
    }

    /// <summary>Returns whether <paramref name="directive"/> itself has an error, not only a comment or a preprocessor directive above it.</summary>
    private static bool IsWrong(SyntaxNode directive) => directive.ContainsDiagnostics
        && (directive.DescendantTokens().Any(token => token.IsMissing)
            || directive.DescendantTrivia().Any(trivia => trivia.IsKind(SyntaxKind.SkippedTokensTrivia))
            || directive.GetDiagnostics().Any(diagnostic => diagnostic.Severity == DiagnosticSeverity.Error && directive.Span.Contains(diagnostic.Location.SourceSpan)));
}
