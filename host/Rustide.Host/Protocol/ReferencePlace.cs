namespace Rustide.Host.Protocol;

/// <summary>A place that uses a symbol (FINDREF-025). Lines and columns are counted from 1, columns in UTF-16 code units.</summary>
/// <param name="Definition">The number of the <see cref="ReferenceDefinition"/> it uses.</param>
/// <param name="Project">The name of the project it was found in.</param>
/// <param name="Path">The absolute path of its file.</param>
/// <param name="StartLine">The line where the name begins.</param>
/// <param name="StartColumn">The column where the name begins.</param>
/// <param name="EndLine">The line behind the last character of the name.</param>
/// <param name="EndColumn">The column behind the last character of the name.</param>
/// <param name="Kind">How it uses the symbol, one of <see cref="ReferenceKind"/>.</param>
/// <param name="Code">Its line of code without the white space at its beginning, or the part of a long one around the name, as the parts it is colored by.</param>
/// <param name="CodeStart">Where the name begins in the code, in UTF-16 code units.</param>
/// <param name="CodeEnd">Where the name ends in the code, in UTF-16 code units.</param>
internal sealed record ReferencePlace(
    uint Definition,
    string Project,
    string Path,
    uint StartLine,
    uint StartColumn,
    uint EndLine,
    uint EndColumn,
    string Kind,
    IReadOnlyList<DescriptionPart> Code,
    uint CodeStart,
    uint CodeEnd);
