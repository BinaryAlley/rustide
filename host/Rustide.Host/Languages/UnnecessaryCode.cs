using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Finds the code of a document that does nothing: unused <c>using</c> directives, redundant casts, unneeded <c>this</c> and
/// statements that can never run (specs/editor/syntax-coloring.md, SYNTAX-085 and SYNTAX-086). Where it is not sure, it finds
/// nothing. Uses Roslyn's public APIs only.
/// </summary>
internal static class UnnecessaryCode
{
    /// <summary>The compiler's hidden message about a <c>using</c> directive that nothing in the file needs.</summary>
    private const string UnusedUsingDiagnostic = "CS8019";

    /// <summary>Finds the unnecessary pieces of <paramref name="document"/>.</summary>
    /// <param name="document">A document of a project.</param>
    /// <param name="cancellationToken">Cancels the analysis.</param>
    /// <returns>The pieces as SYNTAX-092 orders them. A file of several projects or target frameworks has those that are unnecessary in all of them.</returns>
    public static async Task<IReadOnlyList<UnnecessaryRange>> FindAsync(Document document, CancellationToken cancellationToken)
    {
        IReadOnlyList<UnnecessaryRange> found = await FindInAsync(document, cancellationToken).ConfigureAwait(false);
        foreach (DocumentId linkedId in document.GetLinkedDocumentIds())
        {
            if (found.Count == 0)
            {
                break;
            }
            if (document.Project.Solution.GetDocument(linkedId) is { } linked)
            {
                HashSet<UnnecessaryRange> alsoThere = [.. await FindInAsync(linked, cancellationToken).ConfigureAwait(false)];
                found = [.. found.Where(alsoThere.Contains)];
            }
        }
        return found;
    }

    private static async Task<IReadOnlyList<UnnecessaryRange>> FindInAsync(Document document, CancellationToken cancellationToken)
    {
        SyntaxNode? root = await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false);
        SemanticModel? model = await document.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false);
        if (root is null || model is null)
        {
            return [];
        }
        List<(TextSpan Span, string Kind)> found = [];
        bool hasUsing = false;
        foreach (SyntaxNode node in root.DescendantNodesAndSelf())
        {
            cancellationToken.ThrowIfCancellationRequested();
            switch (node)
            {
                case UsingDirectiveSyntax directive:
                    hasUsing |= !IsGlobal(directive);
                    break;
                case CastExpressionSyntax cast when RedundantCasts.IsRedundant(cast, model, cancellationToken):
                    found.Add((TextSpan.FromBounds(cast.OpenParenToken.SpanStart, cast.CloseParenToken.Span.End), UnnecessaryCodeKind.RedundantCast));
                    break;
                case ThisExpressionSyntax self when IsUnneeded(self, model, cancellationToken):
                    found.Add((self.Span, UnnecessaryCodeKind.UnneededThis));
                    break;
            }
        }
        found.AddRange(UnreachableStatements.Find(root, model, cancellationToken).Select(statement => (statement.Span, UnnecessaryCodeKind.UnreachableStatement)));
        if (hasUsing)
        {
            found.AddRange(UnusedUsings(root, model, cancellationToken).Select(directive => (directive.Span, UnnecessaryCodeKind.UnusedUsing)));
        }
        return
        [
            .. found
                .Where(piece => piece.Span.Length > 0)
                .OrderBy(piece => piece.Span.Start)
                .ThenByDescending(piece => piece.Span.Length)
                .Select(piece => new UnnecessaryRange((uint)piece.Span.Start, (uint)piece.Span.Length, piece.Kind)),
        ];
    }

    /// <summary>
    /// Returns the <c>using</c> directives that nothing in the file needs. One that names nothing known is left out: what it
    /// would bring in, such as a package that is not there yet, may be needed.
    /// </summary>
    private static IEnumerable<UsingDirectiveSyntax> UnusedUsings(SyntaxNode root, SemanticModel model, CancellationToken cancellationToken)
    {
        foreach (Diagnostic diagnostic in model.GetDiagnostics(cancellationToken: cancellationToken))
        {
            if (diagnostic.Id == UnusedUsingDiagnostic
                && root.FindNode(diagnostic.Location.SourceSpan).FirstAncestorOrSelf<UsingDirectiveSyntax>() is { } directive
                && !IsGlobal(directive)
                && model.GetSymbolInfo(directive.NamespaceOrType, cancellationToken).Symbol is not null)
            {
                yield return directive;
            }
        }
    }

    private static bool IsGlobal(UsingDirectiveSyntax directive) => directive.GlobalKeyword.IsKind(SyntaxKind.GlobalKeyword);

    /// <summary>Returns whether the name behind <paramref name="self"/> means the same member without it.</summary>
    private static bool IsUnneeded(ThisExpressionSyntax self, SemanticModel model, CancellationToken cancellationToken)
    {
        if (self.Parent is not MemberAccessExpressionSyntax { RawKind: (int)SyntaxKind.SimpleMemberAccessExpression } access || access.Expression != self)
        {
            return false;
        }
        string name = access.Name.Identifier.ValueText;
        // Alone, these words can be read as something else than a name.
        if (name is "field" or "await" or "nameof" or "from" or "yield" or "var" or "_")
        {
            return false;
        }
        if (model.GetSymbolInfo(access, cancellationToken).Symbol is not { ContainingSymbol: INamedTypeSymbol } member || member is IMethodSymbol { ReducedFrom: not null })
        {
            return false;
        }
        IReadOnlyList<ISymbol> meant = model.LookupSymbols(self.SpanStart, name: name);
        return meant.All(symbol => symbol.ContainingSymbol is INamedTypeSymbol && symbol is not ITypeSymbol)
            && meant.Any(symbol => SymbolEqualityComparer.Default.Equals(symbol.OriginalDefinition, member.OriginalDefinition));
    }
}
