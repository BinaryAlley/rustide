using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// The definitions of one search for references, numbered in the order in which they are told (FINDREF-025). The same definition in
/// several projects, such as one in a file that two projects have or one of a library, is one.
/// </summary>
/// <param name="solution">The solution that is searched.</param>
internal sealed class ReferenceDefinitions(Solution solution)
{
    // The minimally qualified format, with the types of parameters alone and the accessors of a property.
    private static readonly SymbolDisplayFormat DisplayFormat = new(
        SymbolDisplayFormat.MinimallyQualifiedFormat.GlobalNamespaceStyle,
        SymbolDisplayFormat.MinimallyQualifiedFormat.TypeQualificationStyle,
        SymbolDisplayFormat.MinimallyQualifiedFormat.GenericsOptions,
        SymbolDisplayFormat.MinimallyQualifiedFormat.MemberOptions,
        SymbolDisplayFormat.MinimallyQualifiedFormat.DelegateStyle,
        SymbolDisplayFormat.MinimallyQualifiedFormat.ExtensionMethodStyle,
        SymbolDisplayParameterOptions.IncludeType | SymbolDisplayParameterOptions.IncludeParamsRefOut,
        SymbolDisplayPropertyStyle.ShowReadWriteDescriptor,
        SymbolDisplayFormat.MinimallyQualifiedFormat.LocalOptions,
        SymbolDisplayFormat.MinimallyQualifiedFormat.KindOptions,
        SymbolDisplayFormat.MinimallyQualifiedFormat.MiscellaneousOptions);

    private readonly Dictionary<ISymbol, uint> _numberBySymbol = new(SymbolEqualityComparer.Default);
    private readonly Dictionary<Identity, uint> _numberByIdentity = [];
    private List<ReferenceDefinition> _untold = [];

    /// <summary>Whether there are definitions that <see cref="TakeUntold"/> did not return yet.</summary>
    public bool HasUntold => _untold.Count > 0;

    /// <summary>Returns the number of <paramref name="symbol"/>, which gets the next one when it is new.</summary>
    /// <param name="symbol">The symbol, as it is declared.</param>
    /// <returns>The number.</returns>
    public uint NumberOf(ISymbol symbol)
    {
        if (_numberBySymbol.TryGetValue(symbol, out uint number))
        {
            return number;
        }
        IReadOnlyList<DescriptionPart> code = SymbolLabels.CodeOf(symbol, DisplayFormat);
        (string Path, LinePosition Position)? place = PlaceOf(symbol);
        // A namespace is declared in many places, of which each project knows its own.
        bool hasPlaceOfItsOwn = place is not null && symbol is not INamespaceSymbol;
        Identity identity = new(string.Concat(code.Select(part => part.Text)), hasPlaceOfItsOwn ? place : null, hasPlaceOfItsOwn ? null : symbol.GetDocumentationCommentId());
        if (!_numberByIdentity.TryGetValue(identity, out number))
        {
            number = (uint)_numberByIdentity.Count;
            _numberByIdentity.Add(identity, number);
            _untold.Add(new ReferenceDefinition(
                number,
                code,
                SymbolLabels.KindOf(symbol),
                place?.Path,
                (uint?)place?.Position.Line + 1,
                (uint?)place?.Position.Character + 1));
        }
        _numberBySymbol.Add(symbol, number);
        return number;
    }

    /// <summary>Returns the definitions that got a number since the last time.</summary>
    /// <returns>The definitions, in the order of their numbers.</returns>
    public IReadOnlyList<ReferenceDefinition> TakeUntold()
    {
        List<ReferenceDefinition> untold = _untold;
        _untold = [];
        return untold;
    }

    /// <summary>Returns the first declaration of <paramref name="symbol"/> by path and then by position, or <see langword="null"/> when no file of the solution has one.</summary>
    private (string Path, LinePosition Position)? PlaceOf(ISymbol symbol)
    {
        // A constructor that nobody declared has the place of its type.
        ISymbol declared = symbol is { IsImplicitlyDeclared: true, ContainingType: { } type } ? type : symbol;
        (string Path, int Start, Location Location)? first = null;
        foreach (Location location in declared.Locations)
        {
            if (location.SourceTree is not { FilePath: { Length: > 0 } path } tree || solution.GetDocument(tree) is null or SourceGeneratedDocument)
            {
                continue;
            }
            int compared = first is null ? -1 : StringComparer.Ordinal.Compare(path, first.Value.Path);
            if (compared < 0 || (compared == 0 && location.SourceSpan.Start < first!.Value.Start))
            {
                first = (path, location.SourceSpan.Start, location);
            }
        }
        return first is { } found ? (found.Path, found.Location.GetLineSpan().StartLinePosition) : null;
    }

    // What tells a definition from another: its label, and where it is declared or, without a place, its identifier in documentation.
    private readonly record struct Identity(string Code, (string Path, LinePosition Position)? Place, string? DocumentationId);
}
