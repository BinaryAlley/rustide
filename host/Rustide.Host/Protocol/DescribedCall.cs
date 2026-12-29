namespace Rustide.Host.Protocol;

/// <summary>A call and everything that it could mean (PARAMINFO-014).</summary>
/// <param name="Start">Where the called expression begins, in UTF-16 code units.</param>
/// <param name="Open">Where the opening bracket is, in UTF-16 code units.</param>
/// <param name="IsAttribute">Whether it is an attribute, in which <c>Name = value</c> is no argument of the constructor.</param>
/// <param name="Called">The index of the overload that a finished call calls, or <see langword="null"/> when that is not known.</param>
/// <param name="Overloads">The overloads in the order in which they are shown, at least one.</param>
internal sealed record DescribedCall(uint Start, uint Open, bool IsAttribute, uint? Called, IReadOnlyList<DescribedOverload> Overloads);

/// <summary>One overload of a <see cref="DescribedCall"/>.</summary>
/// <param name="BeforeParameters">The signature up to its first parameter, with the opening bracket.</param>
/// <param name="Parameters">The parameters.</param>
/// <param name="AfterParameters">The signature behind its last parameter, with the closing bracket.</param>
/// <param name="Documentation">The summary of its documentation, empty when it has none.</param>
internal sealed record DescribedOverload(
    IReadOnlyList<DescriptionPart> BeforeParameters,
    IReadOnlyList<DescribedParameter> Parameters,
    IReadOnlyList<DescriptionPart> AfterParameters,
    IReadOnlyList<DescriptionPart> Documentation);

/// <summary>One parameter of a <see cref="DescribedOverload"/>.</summary>
/// <param name="Name">Its name, as a named argument writes it.</param>
/// <param name="Parts">How the signature shows it, with its type, and in square brackets with its default when it may be left out.</param>
/// <param name="TakesRest">Whether it takes all arguments from its place on (<c>params</c>).</param>
/// <param name="Documentation">What the documentation says about it, empty when that says nothing.</param>
internal sealed record DescribedParameter(string Name, IReadOnlyList<DescriptionPart> Parts, bool TakesRest, IReadOnlyList<DescriptionPart> Documentation);
