using System.Collections.Concurrent;
using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>What a rename at a position is about: a symbol that can be renamed (RENAME-002).</summary>
/// <param name="Symbol">The symbol; for a constructor or finalizer its type, and for an explicit implementation the member of the interface.</param>
/// <param name="Name">Where its name stands at the position, with its <c>@</c>.</param>
/// <param name="Overloads">What is known about the other methods of the name, one of <see cref="RenameOverloads"/>.</param>
internal sealed record RenameTarget(ISymbol Symbol, TextSpan Name, string Overloads)
{
    /// <summary>Looks up what the name at <paramref name="position"/> stands for, and decides whether it can be renamed, because Roslyn's public call does not tell (RENAME-031).</summary>
    /// <param name="document">The document.</param>
    /// <param name="position">A place in the name or directly behind it.</param>
    /// <param name="cancellationToken">Cancels the lookup.</param>
    /// <returns>
    /// The target, or the reason why there is none, one of <see cref="RenameObstacle"/>, with the name of the symbol where it comes from a library. Members that belong
    /// together with one of a library are not looked at here (<see cref="RenameUses"/>).
    /// </returns>
    public static async Task<(RenameTarget? Target, string Reason, string? LibraryName)> FindAsync(Document document, int position, CancellationToken cancellationToken)
    {
        (RenameTarget?, string, string?) noName = (null, RenameObstacle.NoName, null);
        if (await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not { } root
            || SymbolPlaces.NameAt(root, position) is not { } name
            || await SymbolFinder.FindSymbolAtPositionAsync(document, name.SpanStart, cancellationToken).ConfigureAwait(false) is not { } found)
        {
            return noName;
        }
        ISymbol symbol = Renamed(found);
        // A word such as `var` stands for a symbol of another name.
        if (!new RenamedName(symbol.Name).IsWrittenAs(name.ValueText) || !IsNamedByPeople(symbol))
        {
            return noName;
        }
        if (symbol.Locations.Any(location => location.IsInMetadata))
        {
            return (null, RenameObstacle.Library, symbol.Name);
        }
        // What only a source generator writes is made anew from the code of people, and nobody could change it there.
        if (!symbol.Locations.Any(location => location.IsInSource && document.Project.Solution.GetDocument(location.SourceTree) is not (null or SourceGeneratedDocument)))
        {
            return noName;
        }
        return (new RenameTarget(symbol, name.Span, await OverloadsAsync(document, name, symbol, cancellationToken).ConfigureAwait(false)), "", null);
    }

    /// <summary>Returns the other methods of the same name in the type of <paramref name="symbol"/>.</summary>
    /// <param name="symbol">The symbol.</param>
    /// <returns>The methods, none for anything but a method.</returns>
    public static IEnumerable<IMethodSymbol> OverloadsOf(ISymbol symbol) =>
        symbol is IMethodSymbol { MethodKind: MethodKind.Ordinary, ContainingType: { } type } method
            ? type.GetMembers(method.Name)
                .OfType<IMethodSymbol>()
                .Where(other => !other.IsImplicitlyDeclared && !SymbolEqualityComparer.Default.Equals(other, method.PartialDefinitionPart ?? method))
            : [];

    /// <summary>Returns the symbol whose name changes when <paramref name="symbol"/> is renamed.</summary>
    /// <param name="symbol">A symbol that a name stands for.</param>
    /// <returns>The symbol as it is declared.</returns>
    public static ISymbol Renamed(ISymbol symbol) => symbol switch
    {
        IMethodSymbol { MethodKind: MethodKind.Constructor or MethodKind.StaticConstructor or MethodKind.Destructor } => symbol.ContainingType.OriginalDefinition,
        IMethodSymbol { ReducedFrom: { } extension } => extension.OriginalDefinition,
        IMethodSymbol { ExplicitInterfaceImplementations: [{ } member, ..] } => member.OriginalDefinition,
        IPropertySymbol { ExplicitInterfaceImplementations: [{ } member, ..] } => member.OriginalDefinition,
        IEventSymbol { ExplicitInterfaceImplementations: [{ } member, ..] } => member.OriginalDefinition,
        _ => symbol.OriginalDefinition,
    };

    /// <summary>Returns whether somebody has given <paramref name="symbol"/> a name that a rename can change, be it in a library or in the solution.</summary>
    private static bool IsNamedByPeople(ISymbol symbol) => symbol switch
    {
        IErrorTypeSymbol or IDiscardSymbol or IDynamicTypeSymbol or IPreprocessingSymbol => false,
        IParameterSymbol { IsDiscard: true } => false,
        IPropertySymbol { IsIndexer: true } => false,
        IAliasSymbol alias => !alias.DeclaringSyntaxReferences.Any(reference => reference.GetSyntax() is ExternAliasDirectiveSyntax),
        { ContainingType: { IsTupleType: true } or { IsAnonymousType: true } } => false,
        _ => !symbol.IsImplicitlyDeclared,
    };

    private static async Task<string> OverloadsAsync(Document document, SyntaxToken name, ISymbol symbol, CancellationToken cancellationToken)
    {
        if (!OverloadsOf(symbol).Any())
        {
            return RenameOverloads.None;
        }
        SemanticModel? model = await document.GetSemanticModelAsync(cancellationToken).ConfigureAwait(false);
        bool standsForAll = name.Parent is { } node && model?.GetSymbolInfo(node, cancellationToken) is { CandidateReason: CandidateReason.MemberGroup, CandidateSymbols.Length: > 1 };
        return standsForAll ? RenameOverloads.Always : RenameOverloads.Optional;
    }
}

/// <summary>
/// The uses of what is renamed, counted while Roslyn finds them, so that too many are known before it works out a change, which would take many minutes (RENAME-027).
/// </summary>
/// <param name="limit">The largest number of uses.</param>
/// <param name="enough">Cancelled as soon as there are more uses than <paramref name="limit"/>.</param>
internal sealed class RenameUses(uint limit, CancellationTokenSource enough) : LimitedReferences<(DocumentId Document, int Start)>(limit, EqualityComparer<(DocumentId, int)>.Default, enough)
{
    private readonly ConcurrentDictionary<Location, byte> _declarations = [];

    /// <summary>Whether there are more places, declarations counted, than a rename may have.</summary>
    public bool AreTooMany => HasMore || Count + _declarations.Count > ChangedFile.MaximumEditCount;

    /// <summary>Whether a member of a library belongs together with what is renamed, such as one that it overrides (RENAME-002).</summary>
    public bool BelongToLibrary { get; private set; }

    /// <summary>Finds the uses of <paramref name="symbols"/>.</summary>
    /// <param name="symbols">What is renamed.</param>
    /// <param name="document">The document that the rename starts in.</param>
    /// <param name="isLoose">Whether it is in no project, so that it is searched on its own.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>The uses, or the first of them when there are more than a rename may have.</returns>
    public static async Task<RenameUses> FindAsync(IEnumerable<ISymbol> symbols, Document document, bool isLoose, CancellationToken cancellationToken)
    {
        using CancellationTokenSource enough = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        RenameUses uses = new(ChangedFile.MaximumEditCount, enough);
        ImmutableHashSet<Document>? searched = isLoose ? [document] : null;
        try
        {
            foreach (ISymbol symbol in symbols)
            {
                await SymbolFinder.FindReferencesAsync(symbol, document.Project.Solution, uses, searched, enough.Token).ConfigureAwait(false);
            }
        }
        catch (OperationCanceledException) when (uses.HasMore)
        {
            // Enough uses are known, so the search was stopped.
        }
        return uses;
    }

    /// <inheritdoc/>
    public override void OnDefinitionFound(ISymbol symbol)
    {
        if (symbol is IMethodSymbol or IPropertySymbol or IEventSymbol && symbol.Locations.Any(location => location.IsInMetadata))
        {
            BelongToLibrary = true;
        }
        if (!symbol.IsImplicitlyDeclared && symbol is not IMethodSymbol { AssociatedSymbol: not null })
        {
            foreach (Location location in symbol.Locations.Where(location => location.IsInSource))
            {
                _declarations.TryAdd(location, 0);
            }
        }
    }

    /// <inheritdoc/>
    protected override (DocumentId Document, int Start)? PlaceOf(string path, ReferenceLocation location)
    {
        // A file in several projects counts once, as it is told once.
        DocumentId first = location.Document.Project.Solution.GetDocumentIdsWithFilePath(path) is [{ } holder, ..] ? holder : location.Document.Id;
        return location.IsImplicit ? null : (first, location.Location.SourceSpan.Start);
    }
}
