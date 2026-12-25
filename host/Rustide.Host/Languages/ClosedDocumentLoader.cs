using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>
/// Gives a document that the frontend closed the text of its file again, read when it is first needed. A file that is gone or
/// cannot be read leaves the text the document had last (DIAG-008).
/// </summary>
/// <param name="path">The absolute path of the file.</param>
/// <param name="lastText">The text the document had last.</param>
internal sealed class ClosedDocumentLoader(string path, SourceText lastText) : TextLoader
{
    /// <inheritdoc/>
    public override async Task<TextAndVersion> LoadTextAndVersionAsync(LoadTextOptions options, CancellationToken cancellationToken)
    {
        try
        {
            return await new FileTextLoader(path, defaultEncoding: null).LoadTextAndVersionAsync(options, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or InvalidDataException or ArgumentException or NotSupportedException)
        {
            return TextAndVersion.Create(lastText, VersionStamp.Create(), path);
        }
    }
}
