using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.FindSymbols;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Finds the source places that a symbol is declared at, stands on, or is implemented by (GODEF-002 to GODEF-004,
/// GODEF-011).
/// </summary>
internal static class SymbolLocations
{
    /// <summary>Finds the places for the symbol at <paramref name="position"/> that <paramref name="relation"/> asks about.</summary>
    /// <param name="document">The document.</param>
    /// <param name="position">The position, inside the document's text.</param>
    /// <param name="relation">Which places to find.</param>
    /// <param name="isLoose">Whether the document is a loose file, searched on its own.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>
    /// The short name of the symbol at the position and the places, in order and without repeats; an empty name and no places where there is no symbol or
    /// no such place in source.
    /// </returns>
    public static async Task<(string Symbol, IReadOnlyList<SymbolLocation> Locations)> FindAsync(
        Document document,
        int position,
        string relation,
        bool isLoose,
        CancellationToken cancellationToken)
    {
        if (await SymbolPlaces.SymbolAtAsync(document, position, cancellationToken).ConfigureAwait(false) is not { } symbol)
        {
            return ("", []);
        }
        IReadOnlyList<ISymbol> targets = relation switch
        {
            SymbolRelation.Definition => await DefinitionsAsync(symbol, document, cancellationToken).ConfigureAwait(false),
            SymbolRelation.Base => BaseSymbols(symbol),
            SymbolRelation.Implementation => await ImplementationsAsync(symbol, document, isLoose, cancellationToken).ConfigureAwait(false),
            _ => throw new ArgumentException($"unknown relation `{relation}`", nameof(relation)),
        };
        return (NameOf(symbol), PlacesOf(targets, relation == SymbolRelation.Base));
    }

    /// <summary>Returns the short name the results window shows for <paramref name="symbol"/>.</summary>
    private static string NameOf(ISymbol symbol) => symbol switch
    {
        IMethodSymbol { MethodKind: MethodKind.Constructor or MethodKind.StaticConstructor } => symbol.ContainingType?.Name ?? symbol.Name,
        IPropertySymbol { IsIndexer: true } => "this",
        _ => symbol.Name,
    };

    /// <summary>
    /// Returns the declaration label the results window shows for <paramref name="symbol"/>, in the parts it is colored by (GODEF-011, GODEF-015): Roslyn's
    /// display parts, behind the kind keyword for a type, with the classifications that completion descriptions give the same kinds.
    /// </summary>
    private static IReadOnlyList<DescriptionPart> CodeOf(ISymbol symbol)
    {
        IEnumerable<TaggedText> display =
            symbol.ToDisplayParts(SymbolDisplayFormat.MinimallyQualifiedFormat).Select(part => new TaggedText(TagOf(part.Kind), part.ToString()));
        if (symbol is not INamedTypeSymbol type)
        {
            return CompletionEntries.PartsOf(display);
        }
        string keyword = type.TypeKind switch
        {
            TypeKind.Class => type.IsRecord ? "record" : "class",
            TypeKind.Struct => type.IsRecord ? "record struct" : "struct",
            TypeKind.Interface => "interface",
            TypeKind.Enum => "enum",
            TypeKind.Delegate => "delegate",
            _ => "class",
        };
        IEnumerable<TaggedText> keywords = keyword.Split(' ').SelectMany(word => new[] { new TaggedText(TextTags.Keyword, word), new TaggedText(TextTags.Space, " ") });
        return CompletionEntries.PartsOf(keywords.Concat(display));
    }

    /// <summary>
    /// Returns the text tag of a display part of <paramref name="kind"/>, for the kinds that completion descriptions color; every other kind is plain text.
    /// </summary>
    private static string TagOf(SymbolDisplayPartKind kind) => kind switch
    {
        SymbolDisplayPartKind.Keyword => TextTags.Keyword,
        SymbolDisplayPartKind.ClassName => TextTags.Class,
        SymbolDisplayPartKind.RecordClassName => TextTags.Record,
        SymbolDisplayPartKind.StructName => TextTags.Struct,
        SymbolDisplayPartKind.RecordStructName => TextTags.RecordStruct,
        SymbolDisplayPartKind.InterfaceName => TextTags.Interface,
        SymbolDisplayPartKind.EnumName => TextTags.Enum,
        SymbolDisplayPartKind.DelegateName => TextTags.Delegate,
        SymbolDisplayPartKind.TypeParameterName => TextTags.TypeParameter,
        SymbolDisplayPartKind.ModuleName => TextTags.Module,
        SymbolDisplayPartKind.MethodName => TextTags.Method,
        SymbolDisplayPartKind.ExtensionMethodName => TextTags.ExtensionMethod,
        SymbolDisplayPartKind.PropertyName => TextTags.Property,
        SymbolDisplayPartKind.FieldName => TextTags.Field,
        SymbolDisplayPartKind.EventName => TextTags.Event,
        SymbolDisplayPartKind.LocalName => TextTags.Local,
        SymbolDisplayPartKind.ParameterName => TextTags.Parameter,
        SymbolDisplayPartKind.RangeVariableName => TextTags.RangeVariable,
        SymbolDisplayPartKind.EnumMemberName => TextTags.EnumMember,
        SymbolDisplayPartKind.ConstantName => TextTags.Constant,
        SymbolDisplayPartKind.NamespaceName => TextTags.Namespace,
        SymbolDisplayPartKind.LabelName => TextTags.Label,
        SymbolDisplayPartKind.Punctuation => TextTags.Punctuation,
        SymbolDisplayPartKind.Operator => TextTags.Operator,
        SymbolDisplayPartKind.NumericLiteral => TextTags.NumericLiteral,
        SymbolDisplayPartKind.StringLiteral => TextTags.StringLiteral,
        _ => TextTags.Text,
    };

    /// <summary>Returns the symbols that declare <paramref name="symbol"/> in source, or its source definition when it is from metadata.</summary>
    private static async Task<IReadOnlyList<ISymbol>> DefinitionsAsync(ISymbol symbol, Document document, CancellationToken cancellationToken)
    {
        if (symbol.Locations.Any(location => location.IsInSource))
        {
            return [symbol];
        }
        ISymbol? sourceDefinition = await SymbolFinder.FindSourceDefinitionAsync(symbol, document.Project.Solution, cancellationToken).ConfigureAwait(false);
        return sourceDefinition is null ? [] : [sourceDefinition];
    }

    /// <summary>
    /// Returns the base class or interfaces of a type, or the overridden or implemented member of a member, in the order
    /// they are preferred.
    /// </summary>
    private static IReadOnlyList<ISymbol> BaseSymbols(ISymbol symbol)
    {
        if (symbol is INamedTypeSymbol type)
        {
            if (type.TypeKind == TypeKind.Interface)
            {
                return [.. type.Interfaces];
            }
            List<ISymbol> bases = [];
            if (type.BaseType is { TypeKind: not TypeKind.Error, SpecialType: not SpecialType.System_Object } baseType)
            {
                bases.Add(baseType);
            }
            bases.AddRange(type.Interfaces);
            return bases;
        }
        ISymbol? overridden = symbol switch
        {
            IMethodSymbol method => method.OverriddenMethod,
            IPropertySymbol property => property.OverriddenProperty,
            IEventSymbol @event => @event.OverriddenEvent,
            _ => null,
        };
        if (overridden is not null)
        {
            return [overridden];
        }
        IReadOnlyList<ISymbol> explicitMembers = ExplicitInterfaceMembers(symbol);
        if (explicitMembers.Count > 0)
        {
            return explicitMembers;
        }
        return ImplicitInterfaceMembers(symbol);
    }

    /// <summary>Returns the interface members that <paramref name="symbol"/> names as explicit implementations.</summary>
    private static IReadOnlyList<ISymbol> ExplicitInterfaceMembers(ISymbol symbol)
    {
        IEnumerable<ISymbol> members = symbol switch
        {
            IMethodSymbol method => method.ExplicitInterfaceImplementations.Cast<ISymbol>(),
            IPropertySymbol property => property.ExplicitInterfaceImplementations.Cast<ISymbol>(),
            IEventSymbol @event => @event.ExplicitInterfaceImplementations.Cast<ISymbol>(),
            _ => [],
        };
        return [.. members];
    }

    /// <summary>Returns the interface members that <paramref name="symbol"/> implements implicitly.</summary>
    private static IReadOnlyList<ISymbol> ImplicitInterfaceMembers(ISymbol symbol)
    {
        if (symbol.ContainingType is not { } containing)
        {
            return [];
        }
        List<ISymbol> implemented = [];
        foreach (INamedTypeSymbol contract in containing.AllInterfaces)
        {
            foreach (ISymbol member in contract.GetMembers())
            {
                if (SymbolEqualityComparer.Default.Equals(containing.FindImplementationForInterfaceMember(member), symbol) && !implemented.Contains(member, SymbolEqualityComparer.Default))
                {
                    implemented.Add(member);
                }
            }
        }
        return implemented;
    }

    /// <summary>Returns the symbols that implement, override or derive from <paramref name="symbol"/>.</summary>
    private static async Task<IReadOnlyList<ISymbol>> ImplementationsAsync(
        ISymbol symbol,
        Document document,
        bool isLoose,
        CancellationToken cancellationToken)
    {
        Solution solution = document.Project.Solution;
        IImmutableSet<Project>? projects = isLoose ? ImmutableHashSet.Create(document.Project) : null;
        IEnumerable<ISymbol> found = symbol switch
        {
            INamedTypeSymbol { TypeKind: TypeKind.Interface } contract =>
                await SymbolFinder.FindImplementationsAsync(contract, solution, projects, cancellationToken).ConfigureAwait(false),
            INamedTypeSymbol type =>
                await SymbolFinder.FindDerivedClassesAsync(type, solution, true, projects, cancellationToken).ConfigureAwait(false),
            _ when symbol.ContainingType is { TypeKind: TypeKind.Interface } => await SymbolFinder
                .FindImplementationsAsync(symbol, solution, projects, cancellationToken)
                .ConfigureAwait(false),
            _ => await SymbolFinder.FindOverridesAsync(symbol, solution, projects, cancellationToken).ConfigureAwait(false),
        };
        return [.. found];
    }

    /// <summary>Returns the source places of <paramref name="targets"/>; the order of the symbols is kept when <paramref name="keepSymbolOrder"/>.</summary>
    private static IReadOnlyList<SymbolLocation> PlacesOf(IReadOnlyList<ISymbol> targets, bool keepSymbolOrder)
    {
        List<SymbolLocation> places = [];
        foreach (ISymbol target in targets)
        {
            IReadOnlyList<DescriptionPart> code = CodeOf(target);
            List<SymbolLocation> ofSymbol = [.. target.Locations.Where(location => location.IsInSource && !location.SourceSpan.IsEmpty).Select(location => LocationOf(location, code)).OfType<SymbolLocation>()];
            ofSymbol.Sort(Compare);
            places.AddRange(ofSymbol);
        }
        if (!keepSymbolOrder)
        {
            places.Sort(Compare);
        }
        List<SymbolLocation> distinct = [];
        foreach (SymbolLocation place in places)
        {
            if (distinct.Count == 0 || distinct[^1] != place)
            {
                distinct.Add(place);
            }
        }
        return distinct;
    }

    /// <summary>Returns where <paramref name="location"/> is, in lines and columns counted from 1, or <see langword="null"/> when it has no file.</summary>
    private static SymbolLocation? LocationOf(Location location, IReadOnlyList<DescriptionPart> code)
    {
        string? path = location.SourceTree?.FilePath;
        if (string.IsNullOrEmpty(path))
        {
            return null;
        }
        FileLinePositionSpan span = location.GetLineSpan();
        return new SymbolLocation(
            path,
            (uint)span.StartLinePosition.Line + 1,
            (uint)span.StartLinePosition.Character + 1,
            (uint)span.EndLinePosition.Line + 1,
            (uint)span.EndLinePosition.Character + 1,
            code);
    }

    private static int Compare(SymbolLocation first, SymbolLocation second)
    {
        int byPath = StringComparer.Ordinal.Compare(first.Path, second.Path);
        if (byPath != 0)
        {
            return byPath;
        }
        int byLine = first.StartLine.CompareTo(second.StartLine);
        if (byLine != 0)
        {
            return byLine;
        }
        int byColumn = first.StartColumn.CompareTo(second.StartColumn);
        if (byColumn != 0)
        {
            return byColumn;
        }
        int byEndLine = first.EndLine.CompareTo(second.EndLine);
        return byEndLine != 0 ? byEndLine : first.EndColumn.CompareTo(second.EndColumn);
    }
}
