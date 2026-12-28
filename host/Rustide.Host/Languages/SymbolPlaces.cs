using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Finds the places in one document that mean the same as the name at a position (SYMHIGH-001, SYMHIGH-031).</summary>
internal static class SymbolPlaces
{
    /// <summary>Returns the places that mean the same as the name that <paramref name="position"/> is in or directly behind.</summary>
    /// <param name="document">The document, the only one that is searched.</param>
    /// <param name="position">The position, inside the document's text.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The places, in order and without overlaps; none where there is no name of a symbol.</returns>
    public static async Task<IReadOnlyList<HighlightedRange>> FindAsync(Document document, int position, CancellationToken cancellationToken)
    {
        if (await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not { } root)
        {
            return [];
        }
        ISymbol? symbol = await SymbolAtAsync(document, position, cancellationToken).ConfigureAwait(false);
        if (symbol is null)
        {
            return [];
        }
        ImmutableHashSet<Document> searched = [document];
        IEnumerable<ReferencedSymbol> found =
            await SymbolFinder.FindReferencesAsync(symbol, document.Project.Solution, searched, cancellationToken).ConfigureAwait(false);
        SortedDictionary<TextSpan, string> places = [];
        foreach (ReferencedSymbol referenced in found)
        {
            AddDeclarations(places, referenced.Definition, root.SyntaxTree);
            foreach (ReferenceLocation reference in referenced.Locations)
            {
                if (!reference.IsImplicit && reference.Document.Id == document.Id)
                {
                    places.TryAdd(reference.Location.SourceSpan, HighlightKind.Reference);
                }
            }
        }
        return WithoutOverlaps(places);
    }

    /// <summary>Returns the symbol at <paramref name="position"/>, a place in a name or directly behind it, or <see langword="null"/>.</summary>
    /// <param name="document">The document.</param>
    /// <param name="position">The position, inside the document's text.</param>
    /// <param name="cancellationToken">Cancels the lookup.</param>
    /// <returns>The symbol; for a constructor, its type.</returns>
    public static async Task<ISymbol?> SymbolAtAsync(Document document, int position, CancellationToken cancellationToken)
    {
        ISymbol? symbol = await NamedSymbolAtAsync(document, position, cancellationToken).ConfigureAwait(false);
        // A constructor has the name of its type, and what is of interest is the type.
        return symbol is IMethodSymbol { MethodKind: MethodKind.Constructor or MethodKind.StaticConstructor } ? symbol.ContainingType : symbol;
    }

    /// <summary>Returns the symbol that is named at <paramref name="position"/>, a place in a name or directly behind it, or <see langword="null"/>.</summary>
    /// <param name="document">The document.</param>
    /// <param name="position">The position, inside the document's text.</param>
    /// <param name="cancellationToken">Cancels the lookup.</param>
    /// <returns>The symbol; where the name stands for a constructor, that constructor.</returns>
    public static async Task<ISymbol?> NamedSymbolAtAsync(Document document, int position, CancellationToken cancellationToken)
    {
        if (await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not { } root || NameAt(root, position) is not { } name)
        {
            return null;
        }
        return await SymbolFinder.FindSymbolAtPositionAsync(document, name.SpanStart, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// Returns the name that <paramref name="position"/> is in, at its beginning or directly behind it, also in a
    /// documentation comment. Where one name ends and another begins, it is the one that begins.
    /// </summary>
    internal static SyntaxToken? NameAt(SyntaxNode root, int position)
    {
        SyntaxToken token = root.FindToken(position, findInsideTrivia: true);
        if (token.IsKind(SyntaxKind.IdentifierToken) && token.Span.Contains(position))
        {
            return token;
        }
        if (position == 0)
        {
            return null;
        }
        token = root.FindToken(position - 1, findInsideTrivia: true);
        return token.IsKind(SyntaxKind.IdentifierToken) && token.Span.End == position ? token : null;
    }

    /// <summary>Adds the places in <paramref name="tree"/> where <paramref name="symbol"/> is declared with its name.</summary>
    private static void AddDeclarations(SortedDictionary<TextSpan, string> places, ISymbol symbol, SyntaxTree tree)
    {
        // The accessors of a property are declared by "get" and "set", which are not its name.
        if (symbol.IsImplicitlyDeclared || symbol is IMethodSymbol { AssociatedSymbol: not null })
        {
            return;
        }
        bool isConstructor = symbol is IMethodSymbol { MethodKind: MethodKind.Constructor or MethodKind.StaticConstructor };
        foreach (Location location in symbol.Locations.Where(location => location.SourceTree == tree))
        {
            if (isConstructor)
            {
                places.TryAdd(location.SourceSpan, HighlightKind.Reference);
            }
            else
            {
                places[location.SourceSpan] = HighlightKind.Definition;
            }
        }
    }

    /// <summary>Returns <paramref name="places"/> without those that are empty or begin inside the one before.</summary>
    private static List<HighlightedRange> WithoutOverlaps(SortedDictionary<TextSpan, string> places)
    {
        List<HighlightedRange> highlights = new(places.Count);
        int end = 0;
        foreach ((TextSpan span, string kind) in places)
        {
            if (!span.IsEmpty && span.Start >= end)
            {
                highlights.Add(new HighlightedRange((uint)span.Start, (uint)span.End, kind));
                end = span.End;
            }
        }
        return highlights;
    }
}
