namespace Rustide.Host.Protocol;

/// <summary>The names of what a <see cref="DescriptionSection"/> tells.</summary>
internal static class DescriptionSectionKind
{
    /// <summary>What the symbol is and how it is declared.</summary>
    public const string Signature = "signature";

    /// <summary>The summary of its documentation, or a parameter's own text.</summary>
    public const string Documentation = "documentation";

    /// <summary>The remarks of its documentation.</summary>
    public const string Remarks = "remarks";

    /// <summary>Anything else, such as what it returns or whether it may be null.</summary>
    public const string More = "more";
}
