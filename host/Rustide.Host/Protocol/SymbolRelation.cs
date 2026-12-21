namespace Rustide.Host.Protocol;

/// <summary>The names of the places a <see cref="SymbolLocationRequest"/> can ask for.</summary>
internal static class SymbolRelation
{
    /// <summary>Where the symbol is declared.</summary>
    public const string Definition = "definition";

    /// <summary>The base type, base member or interface member the symbol stands on.</summary>
    public const string Base = "base";

    /// <summary>What implements, overrides or derives from the symbol.</summary>
    public const string Implementation = "implementation";
}
