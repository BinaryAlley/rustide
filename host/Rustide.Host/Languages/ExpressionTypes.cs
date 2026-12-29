using System.Globalization;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

namespace Rustide.Host.Languages;

/// <summary>What the types of an expression mean for the debugger, and how their names and values are written for it (EXPREAD-012, EXPREAD-020).</summary>
internal static class ExpressionTypes
{
    private static readonly SymbolDisplayFormat ShortFormat =
        SymbolDisplayFormat.MinimallyQualifiedFormat.RemoveMiscellaneousOptions(SymbolDisplayMiscellaneousOptions.IncludeNullableReferenceTypeModifier);

    // The debugger knows a word of C# such as `int` as an argument of a type, but not in front of a member.
    private static readonly SymbolDisplayFormat ArgumentFormat = new(
        SymbolDisplayGlobalNamespaceStyle.Omitted,
        SymbolDisplayTypeQualificationStyle.NameAndContainingTypesAndNamespaces,
        SymbolDisplayGenericsOptions.IncludeTypeParameters,
        miscellaneousOptions: SymbolDisplayMiscellaneousOptions.EscapeKeywordIdentifiers | SymbolDisplayMiscellaneousOptions.UseSpecialTypes);

    private static readonly SymbolDisplayFormat OwnerFormat = ArgumentFormat.RemoveMiscellaneousOptions(SymbolDisplayMiscellaneousOptions.UseSpecialTypes);

    /// <summary>Returns the name of <paramref name="type"/> as C# writes it in short, or <see langword="null"/> for no type.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The name.</returns>
    public static string? ShortNameOf(ITypeSymbol? type) => type?.ToDisplayString(ShortFormat);

    /// <summary>Returns the full name of <paramref name="type"/> for in front of a member, or <see langword="null"/> when it has none that the debugger knows.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The name.</returns>
    public static string? OwnerNameOf(INamedTypeSymbol type) =>
        HasName(type) ? type.ToDisplayString(type.SpecialType == SpecialType.None ? ArgumentFormat : OwnerFormat) : null;

    /// <summary>Returns the full name of <paramref name="type"/> as an argument of a method, or <see langword="null"/> when it has none that the debugger knows.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The name.</returns>
    public static string? ArgumentNameOf(ITypeSymbol type) => HasName(type) ? type.ToDisplayString(ArgumentFormat) : null;

    /// <summary>Returns whether <paramref name="type"/> is a number that the debugger calculates with as C# does, or a character, which counts as one.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Whether it is.</returns>
    public static bool IsNumber(ITypeSymbol? type) => type?.SpecialType is SpecialType.System_SByte or SpecialType.System_Byte or SpecialType.System_Int16
        or SpecialType.System_UInt16 or SpecialType.System_Int32 or SpecialType.System_UInt32 or SpecialType.System_Int64 or SpecialType.System_UInt64
        or SpecialType.System_Single or SpecialType.System_Double or SpecialType.System_Decimal or SpecialType.System_Char;

    /// <summary>Returns the type of the numbers of an enum, or <see langword="null"/> when <paramref name="type"/> is none.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The type of its numbers.</returns>
    public static INamedTypeSymbol? NumberOfEnum(ITypeSymbol? type) => (type as INamedTypeSymbol)?.EnumUnderlyingType;

    /// <summary>Returns the type of the value of a nullable value, or <see langword="null"/> when <paramref name="type"/> is none.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The type of its value.</returns>
    public static ITypeSymbol? ValueOfNullable(ITypeSymbol? type) =>
        type is INamedTypeSymbol { OriginalDefinition.SpecialType: SpecialType.System_Nullable_T } nullable ? nullable.TypeArguments[0] : null;

    /// <summary>Returns whether C# has literals that are of exactly <paramref name="type"/>.</summary>
    /// <param name="type">The type.</param>
    /// <returns>Whether it has.</returns>
    public static bool HasLiterals(ITypeSymbol? type) => type?.SpecialType is SpecialType.System_Boolean or SpecialType.System_Char or SpecialType.System_String
        or SpecialType.System_Int32 or SpecialType.System_UInt32 or SpecialType.System_Int64 or SpecialType.System_UInt64 or SpecialType.System_Single
        or SpecialType.System_Double or SpecialType.System_Decimal;

    /// <summary>
    /// Returns whether a value of <paramref name="type"/> can rightly be an exception: the type is one, or one that an exception converts to (EXPREAD-013).
    /// </summary>
    /// <param name="type">The type.</param>
    /// <returns>Whether it can.</returns>
    public static bool CanHoldException(ITypeSymbol? type) => type switch
    {
        null => false,
        { SpecialType: SpecialType.System_Object } or { TypeKind: TypeKind.Dynamic or TypeKind.TypeParameter } => true,
        { TypeKind: TypeKind.Interface } => IsNamed(type, "System.Runtime.Serialization", "ISerializable"),
        _ => BaseTypesOf(type).Any(baseType => IsNamed(baseType, "System", "Exception")),
    };

    /// <summary>Returns <paramref name="type"/> and the types that it derives from.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The types, the nearest first.</returns>
    public static IEnumerable<ITypeSymbol> BaseTypesOf(ITypeSymbol type)
    {
        for (ITypeSymbol? current = type; current is not null; current = current.BaseType)
        {
            yield return current;
        }
    }

    /// <summary>
    /// Returns <paramref name="value"/> as a literal of <paramref name="type"/>, with the suffix that gives it exactly that type where C# has one; or
    /// <see langword="null"/> when there is no such literal, as for a constant of an enum or an infinite number.
    /// </summary>
    /// <param name="value">The value.</param>
    /// <param name="type">The type.</param>
    /// <returns>The literal.</returns>
    public static string? LiteralOf(object? value, ITypeSymbol? type) => value switch
    {
        null => "null",
        _ when type?.TypeKind == TypeKind.Enum => null,
        string or char or bool => SymbolDisplay.FormatPrimitive(value, quoteStrings: true, useHexadecimalNumbers: false),
        int or short or ushort or byte or sbyte => string.Create(CultureInfo.InvariantCulture, $"{value}"),
        uint number => string.Create(CultureInfo.InvariantCulture, $"{number}U"),
        long number => string.Create(CultureInfo.InvariantCulture, $"{number}L"),
        ulong number => string.Create(CultureInfo.InvariantCulture, $"{number}UL"),
        decimal number => string.Create(CultureInfo.InvariantCulture, $"{number}M"),
        float number when float.IsFinite(number) => string.Create(CultureInfo.InvariantCulture, $"{number:R}F"),
        double number when double.IsFinite(number) => WithFraction(number.ToString("R", CultureInfo.InvariantCulture)),
        _ => null,
    };

    /// <summary>Returns <paramref name="digits"/> with a fraction, without which it would be a whole number.</summary>
    private static string WithFraction(string digits) => digits.AsSpan().ContainsAny('.', 'E') ? digits : digits + ".0";

    private static bool IsNamed(ITypeSymbol type, string space, string name) => type.Name == name && type.ContainingNamespace?.ToDisplayString() == space;

    /// <summary>Returns whether <paramref name="type"/> and everything in it has a name that means the same in every place.</summary>
    private static bool HasName(ITypeSymbol type) => type switch
    {
        IArrayTypeSymbol array => HasName(array.ElementType),
        INamedTypeSymbol { IsTupleType: true } or INamedTypeSymbol { IsAnonymousType: true } or INamedTypeSymbol { IsFileLocal: true } => false,
        INamedTypeSymbol { TypeKind: not TypeKind.Error } named => named.TypeArguments.All(HasName) && (named.ContainingType is null || HasName(named.ContainingType)),
        _ => false,
    };
}
