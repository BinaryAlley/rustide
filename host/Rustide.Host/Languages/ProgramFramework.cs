using System.Globalization;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

namespace Rustide.Host.Languages;

/// <summary>
/// The methods of the framework that forms for the debugger need. Each is offered only when the framework that the project refers to has it (EXPREAD-023).
/// </summary>
/// <param name="compilation">What the expression was read in.</param>
internal sealed class ProgramFramework(Compilation compilation)
{
    private const string Unsafe = "System.Runtime.CompilerServices.Unsafe";
    private const string Decimal = "System.Decimal";
    private const string BitConverter = "System.BitConverter";

    /// <summary>The type of truth values.</summary>
    public ITypeSymbol Boolean { get; } = compilation.GetSpecialType(SpecialType.System_Boolean);

    /// <summary>The type of texts.</summary>
    public ITypeSymbol String { get; } = compilation.GetSpecialType(SpecialType.System_String);

    /// <summary>The type of whole numbers that smaller ones are calculated as.</summary>
    public ITypeSymbol Int32 { get; } = compilation.GetSpecialType(SpecialType.System_Int32);

    /// <summary>Whether two texts can be compared, with <c>null</c> among them.</summary>
    public bool CanCompareTexts => Has("System.String", "Equals", method => method is { IsStatic: true, Parameters: [{ Type.SpecialType: SpecialType.System_String }, { Type.SpecialType: SpecialType.System_String }] });

    /// <summary>Returns how the compiler converts a value of <paramref name="from"/> to <paramref name="to"/>.</summary>
    /// <param name="from">The type of the value.</param>
    /// <param name="to">The type that is wanted.</param>
    /// <returns>The conversion.</returns>
    public Conversion ConversionBetween(ITypeSymbol from, ITypeSymbol to) => compilation.ClassifyConversion(from, to);

    /// <summary>Returns a text for <c>null</c> that the debugger takes as an object of <paramref name="type"/>, or <see langword="null"/> when there is none.</summary>
    /// <param name="type">The type.</param>
    /// <returns>The text.</returns>
    public string? NullOf(ITypeSymbol type) =>
        type is INamedTypeSymbol { IsReferenceType: true, SpecialType: not SpecialType.System_Object }
            && ExpressionTypes.ArgumentNameOf(type) is { } name
            && Has(Unsafe, "As", method => method is { TypeParameters.Length: 1, Parameters.Length: 1 })
            ? $"{Unsafe}.As<{name}>(null)"
            : null;

    /// <summary>Returns the beginning of a call that makes a value of the enum <paramref name="type"/> of its number, or <see langword="null"/> when there is none.</summary>
    /// <param name="type">The enum. The debugger does this only for one that is built on <c>int</c>.</param>
    /// <returns>The text up to the argument.</returns>
    public string? EnumFromNumberOf(ITypeSymbol type) =>
        ExpressionTypes.NumberOfEnum(type)?.SpecialType == SpecialType.System_Int32
            && ExpressionTypes.ArgumentNameOf(type) is { } name
            && Has(Unsafe, "BitCast", method => method is { TypeParameters.Length: 2, Parameters.Length: 1 })
            ? $"{Unsafe}.BitCast<int, {name}>("
            : null;

    /// <summary>
    /// Returns a text for a constant of an enum that arrives rightly as an argument: its place among the values, which .NET sorts as numbers without a sign.
    /// </summary>
    /// <param name="value">The number of the constant.</param>
    /// <param name="type">The enum.</param>
    /// <returns>The text, or <see langword="null"/> when the enum has no such value or the framework no such method.</returns>
    public string? EnumArgumentOf(object value, ITypeSymbol type)
    {
        ulong wanted = BitsOf(value);
        ulong[] values = [.. type.GetMembers().OfType<IFieldSymbol>().Where(field => field.HasConstantValue).Select(field => BitsOf(field.ConstantValue!))];
        return values.Contains(wanted)
            && ExpressionTypes.ArgumentNameOf(type) is { } name
            && Has("System.Enum", "GetValues", method => method is { TypeParameters.Length: 1, Parameters.IsEmpty: true })
            ? string.Create(CultureInfo.InvariantCulture, $"System.Enum.GetValues<{name}>()[{values.Count(other => other < wanted)}]")
            : null;
    }

    /// <summary>Returns the text for an array without elements, or <see langword="null"/> when there is none.</summary>
    /// <param name="elementType">The type of its elements.</param>
    /// <returns>The text.</returns>
    public string? EmptyArrayOf(ITypeSymbol elementType) =>
        ExpressionTypes.ArgumentNameOf(elementType) is { } name && Has("System.Array", "Empty", method => method is { TypeParameters.Length: 1, Parameters.IsEmpty: true })
            ? $"System.Array.Empty<{name}>()"
            : null;

    /// <summary>
    /// Returns the beginning of a call that converts a number as a cast does which can lose something, or <see langword="null"/> when there is none.
    /// </summary>
    /// <param name="from">The type of the number, which the debugger hands over: none that is smaller than <c>int</c>.</param>
    /// <param name="to">The type that is wanted.</param>
    /// <param name="isChecked">Whether a number that does not fit throws.</param>
    /// <returns>The text up to the argument.</returns>
    public string? CastOf(ITypeSymbol from, ITypeSymbol to, bool isChecked)
    {
        // C# calls these methods of `decimal` itself, which throw in either case, where the general ones would take the nearest number that fits.
        if (to.SpecialType == SpecialType.System_Decimal)
        {
            return Has(Decimal, "op_Explicit", method => method.Parameters is [{ Type: var type }] && type.SpecialType == from.SpecialType) ? $"{Decimal}.op_Explicit(" : null;
        }
        if (from.SpecialType == SpecialType.System_Decimal)
        {
            string method = "To" + to.Name;
            return Has(Decimal, method, candidate => candidate is { IsStatic: true, Parameters.Length: 1 }) ? $"{Decimal}.{method}(" : null;
        }
        string name = isChecked ? "CreateChecked" : "CreateTruncating";
        return to is INamedTypeSymbol owner
            && owner.GetMembers(name).OfType<IMethodSymbol>().Any(method => method is { IsStatic: true, TypeParameters.Length: 1, Parameters.Length: 1, DeclaredAccessibility: Accessibility.Public })
            && ExpressionTypes.OwnerNameOf(owner) is { } ownerName
            && ExpressionTypes.ArgumentNameOf(from) is { } argument
            ? $"{ownerName}.{name}<{argument}>("
            : null;
    }

    /// <summary>
    /// Returns how a number of <paramref name="type"/> that a step has told gets into a text exactly, or <see langword="null"/> for a type whose literals do that
    /// and for one that nothing carries.
    /// </summary>
    /// <param name="type">The type.</param>
    /// <returns>What carries it.</returns>
    public NumberCarrier? CarrierOf(ITypeSymbol? type) => type switch
    {
        { SpecialType: SpecialType.System_Double } => CarrierByBits("DoubleToInt64Bits", "Int64BitsToDouble"),
        { SpecialType: SpecialType.System_Single } => CarrierByBits("SingleToUInt32Bits", "UInt32BitsToSingle"),
        { SpecialType: SpecialType.System_SByte or SpecialType.System_Byte or SpecialType.System_Int16 or SpecialType.System_UInt16 } =>
            CastOf(Int32, type, false) is { } cast ? new NumberCarrier("(", ") + 0", cast, false, true) : null,
        { TypeKind: TypeKind.Enum } => EnumFromNumberOf(type) is { } made ? new NumberCarrier("(", ").value__", made, false, false) : null,
        _ => null,
    };

    private NumberCarrier? CarrierByBits(string toBits, string fromBits) =>
        Has(BitConverter, toBits, method => method.Parameters.Length == 1) && Has(BitConverter, fromBits, method => method.Parameters.Length == 1)
            ? new NumberCarrier($"{BitConverter}.{toBits}(", ")", $"{BitConverter}.{fromBits}(", true, true)
            : null;

    private bool Has(string type, string name, Func<IMethodSymbol, bool> isWanted) =>
        compilation.GetTypesByMetadataName(type).Any(found => found.GetMembers(name).OfType<IMethodSymbol>().Any(method => method.DeclaredAccessibility == Accessibility.Public && isWanted(method)));

    private static ulong BitsOf(object value) => value switch
    {
        ulong number => number,
        _ => unchecked((ulong)Convert.ToInt64(value, CultureInfo.InvariantCulture)),
    };
}
