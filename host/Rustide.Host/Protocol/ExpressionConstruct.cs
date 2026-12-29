namespace Rustide.Host.Protocol;

/// <summary>The names of what the debugger cannot do in an expression (EXPREAD-014).</summary>
internal static class ExpressionConstruct
{
    /// <summary>A lambda expression or an anonymous method.</summary>
    public const string Lambda = "lambda";

    /// <summary>A query expression.</summary>
    public const string Query = "query";

    /// <summary>The creation of an object.</summary>
    public const string Creation = "creation";

    /// <summary>Waiting for a task.</summary>
    public const string Await = "await";

    /// <summary>A pattern.</summary>
    public const string Pattern = "pattern";

    /// <summary>A test for a type, with <c>is</c> or <c>as</c>.</summary>
    public const string TypeTest = "typeTest";

    /// <summary>A conversion to another type.</summary>
    public const string Conversion = "conversion";

    /// <summary>An argument whose type the debugger does not take.</summary>
    public const string Argument = "argument";

    /// <summary>Several arguments for one parameter with <c>params</c>.</summary>
    public const string ParameterArray = "parameterArray";

    /// <summary>A comparison of two objects by reference.</summary>
    public const string ReferenceComparison = "referenceComparison";

    /// <summary>A member that a derived type hides, or that implements an interface explicitly.</summary>
    public const string HiddenMember = "hiddenMember";

    /// <summary>A range of elements.</summary>
    public const string Range = "range";

    /// <summary>An assignment in the middle of an expression.</summary>
    public const string Assignment = "assignment";

    /// <summary>The declaration of a variable.</summary>
    public const string Declaration = "declaration";

    /// <summary>Anything else.</summary>
    public const string Other = "other";
}
