using Microsoft.CodeAnalysis;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>What the frontend shows for a symbol: its name, its label in colored parts, and the kind that chooses its icon.</summary>
internal static class SymbolLabels
{
    /// <summary>Returns the short name the results window shows for <paramref name="symbol"/>.</summary>
    /// <param name="symbol">The symbol.</param>
    /// <returns>Its name without a namespace or parameters: for a constructor that of its type, for an indexer <c>this</c>.</returns>
    public static string NameOf(ISymbol symbol) => symbol switch
    {
        IMethodSymbol { MethodKind: MethodKind.Constructor or MethodKind.StaticConstructor } => symbol.ContainingType?.Name ?? symbol.Name,
        IPropertySymbol { IsIndexer: true } => "this",
        _ => symbol.Name,
    };

    /// <summary>
    /// Returns the declaration label the results window shows for <paramref name="symbol"/>, in the parts it is colored by (GODEF-011, GODEF-015): Roslyn's
    /// display parts, behind the kind keyword for a type, with the classifications that completion descriptions give the same kinds.
    /// </summary>
    /// <param name="symbol">The symbol.</param>
    /// <param name="format">How it is written, but for the keyword of a type.</param>
    /// <returns>The parts, in reading order.</returns>
    public static IReadOnlyList<DescriptionPart> CodeOf(ISymbol symbol, SymbolDisplayFormat format)
    {
        IEnumerable<TaggedText> display =
            symbol.ToDisplayParts(format).Select(part => new TaggedText(TagOf(part.Kind), part.ToString()));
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

    /// <summary>Returns the description parts of Roslyn's <paramref name="display"/>.</summary>
    /// <param name="display">The display parts of a symbol.</param>
    /// <returns>The parts, with shared classification names on the code.</returns>
    public static IReadOnlyList<DescriptionPart> PartsOf(IEnumerable<SymbolDisplayPart> display) =>
        CompletionEntries.PartsOf(display.Select(part => new TaggedText(TagOf(part.Kind), part.ToString())));

    /// <summary>Returns the completion entry kind of <paramref name="symbol"/>.</summary>
    /// <param name="symbol">The symbol.</param>
    /// <returns>One of <see cref="CompletionEntryKinds"/>.</returns>
    public static string KindOf(ISymbol symbol) => symbol switch
    {
        INamespaceSymbol => "namespace",
        INamedTypeSymbol type => type.TypeKind switch
        {
            TypeKind.Class => "class",
            TypeKind.Struct => "structure",
            TypeKind.Interface => "interface",
            TypeKind.Enum => "enum",
            TypeKind.Delegate => "delegate",
            _ => "other",
        },
        IMethodSymbol method => method.IsExtensionMethod ? "extensionMethod" : "method",
        IPropertySymbol => "property",
        IEventSymbol => "event",
        IFieldSymbol { ContainingType.TypeKind: TypeKind.Enum } => "enumMember",
        IFieldSymbol { IsConst: true } => "constant",
        IFieldSymbol => "field",
        ILocalSymbol or IParameterSymbol or IRangeVariableSymbol => "localOrParameter",
        _ => "other",
    };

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
}
