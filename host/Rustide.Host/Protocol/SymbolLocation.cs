namespace Rustide.Host.Protocol;

/// <summary>A place in a source file that a symbol is at (GODEF-010, GODEF-015).</summary>
/// <param name="Path">The absolute path of the file.</param>
/// <param name="StartLine">The line where the name begins, counted from 1.</param>
/// <param name="StartColumn">The column where the name begins, counted from 1 in UTF-16 code units.</param>
/// <param name="EndLine">The line behind the last character of the name, counted from 1.</param>
/// <param name="EndColumn">The column behind the last character of the name, counted from 1 in UTF-16 code units.</param>
/// <param name="Code">
/// The declaration's label shown in the results list, such as <c>class EntityId&lt;TId&gt;</c>, as the parts it is colored by, in reading order. The
/// label a person reads is the texts of the parts, joined.
/// </param>
internal readonly record struct SymbolLocation(string Path, uint StartLine, uint StartColumn, uint EndLine, uint EndColumn, IReadOnlyList<DescriptionPart> Code)
{
    /// <summary>Returns whether <paramref name="other"/> is the same place with the same label: a label is compared part by part, not as a list.</summary>
    /// <param name="other">The place to compare with.</param>
    /// <returns>Whether the two are the same.</returns>
    public bool Equals(SymbolLocation other) =>
        Path == other.Path
        && StartLine == other.StartLine
        && StartColumn == other.StartColumn
        && EndLine == other.EndLine
        && EndColumn == other.EndColumn
        && (ReferenceEquals(Code, other.Code) || (Code is not null && other.Code is not null && Code.SequenceEqual(other.Code)));

    /// <inheritdoc/>
    public override int GetHashCode() => HashCode.Combine(Path, StartLine, StartColumn, EndLine, EndColumn, Code?.Count);
}
