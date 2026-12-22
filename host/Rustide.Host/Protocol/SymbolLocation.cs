namespace Rustide.Host.Protocol;

/// <summary>A place in a source file that a symbol is at (GODEF-010).</summary>
/// <param name="Path">The absolute path of the file.</param>
/// <param name="StartLine">The line where the name begins, counted from 1.</param>
/// <param name="StartColumn">The column where the name begins, counted from 1 in UTF-16 code units.</param>
/// <param name="EndLine">The line behind the last character of the name, counted from 1.</param>
/// <param name="EndColumn">The column behind the last character of the name, counted from 1 in UTF-16 code units.</param>
/// <param name="Code">The declaration's label shown in the results list, such as <c>class EntityId&lt;TId&gt;</c>.</param>
internal readonly record struct SymbolLocation(string Path, uint StartLine, uint StartColumn, uint EndLine, uint EndColumn, string Code);
