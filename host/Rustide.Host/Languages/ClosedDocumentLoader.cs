using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>
/// Gives a document that is not open the text of its file, read when it is first needed. A file that cannot be read leaves
/// the text the document had last (DIAG-008, DIAG-015).
/// </summary>
/// <param name="path">The absolute path of the file.</param>
/// <param name="lastText">The text the document had last, or <see langword="null"/> when its file was never read. It counts as empty then.</param>
/// <param name="declaresNothingWhenGone">
/// Whether a file that is gone has no text, because the host was told that it may be (DIAG-015). Otherwise it leaves the
/// last text as well (DIAG-008).
/// </param>
internal sealed class ClosedDocumentLoader(string path, SourceText? lastText, bool declaresNothingWhenGone) : TextLoader
{
    private static readonly SourceText NoText = SourceText.From(string.Empty);

    /// <inheritdoc/>
    public override async Task<TextAndVersion> LoadTextAndVersionAsync(LoadTextOptions options, CancellationToken cancellationToken)
    {
        try
        {
            return await new FileTextLoader(path, defaultEncoding: null).LoadTextAndVersionAsync(options, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (declaresNothingWhenGone && exception is FileNotFoundException or DirectoryNotFoundException)
        {
            return TextAndVersion.Create(NoText, VersionStamp.Create(), path);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or InvalidDataException or ArgumentException or NotSupportedException)
        {
            return TextAndVersion.Create(lastText ?? NoText, VersionStamp.Create(), path);
        }
    }
}
