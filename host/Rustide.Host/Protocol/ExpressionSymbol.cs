namespace Rustide.Host.Protocol;

/// <summary>The names of what an expression is, by its outermost operation (EXPREAD-012).</summary>
internal static class ExpressionSymbol
{
    /// <summary>A variable, <c>this</c>, or an element of an array.</summary>
    public const string Variable = "variable";

    /// <summary>A property, or an element of anything but an array.</summary>
    public const string Property = "property";

    /// <summary>A field or a constant of a type.</summary>
    public const string Field = "field";

    /// <summary>A call.</summary>
    public const string Method = "method";

    /// <summary>The name of a type.</summary>
    public const string Type = "type";

    /// <summary>Anything else.</summary>
    public const string Calculation = "calculation";
}
