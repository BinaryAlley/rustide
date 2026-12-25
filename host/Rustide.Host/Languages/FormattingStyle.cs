using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Formatting;
using Microsoft.CodeAnalysis.Options;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Finds the style in which a document is formatted (FORMAT-009). Uses Roslyn's public APIs only.</summary>
internal static class FormattingStyle
{
    private const string FileName = ".editorconfig";

    /// <summary>
    /// Returns the options for <paramref name="document"/>: what the <c>.editorconfig</c> files above it say now, which can be
    /// something else than when its project was loaded, except for the indentation and the line endings, which
    /// <paramref name="style"/> has.
    /// </summary>
    /// <param name="document">The document, in a project or loose.</param>
    /// <param name="style">What the editor uses for the document, within its limits.</param>
    /// <param name="cancellationToken">Cancels the reading.</param>
    /// <returns>The options.</returns>
    public static async Task<OptionSet> OptionsAsync(Document document, FormatStyle style, CancellationToken cancellationToken)
    {
        ImmutableArray<DocumentInfo> files = await ReadFilesAsync(document.FilePath, cancellationToken).ConfigureAwait(false);
        // Roslyn gives the options of the files to a document of a project that has them, so an empty document stands at the same path.
        ProjectId projectId = ProjectId.CreateNewId();
        DocumentId documentId = DocumentId.CreateNewId(projectId);
        Solution solution = document.Project.Solution
            .AddProject(projectId, FileName, FileName, LanguageNames.CSharp)
            .AddDocument(documentId, document.Name, SourceText.From(string.Empty), filePath: document.FilePath)
            .AddAnalyzerConfigDocuments([.. files.Select(file => file.WithId(DocumentId.CreateNewId(projectId)))]);
        OptionSet options = await solution.GetDocument(documentId)!.GetOptionsAsync(cancellationToken).ConfigureAwait(false);
        return options
            .WithChangedOption(FormattingOptions.IndentationSize, LanguageNames.CSharp, (int)style.IndentSize)
            .WithChangedOption(FormattingOptions.TabSize, LanguageNames.CSharp, (int)style.TabSize)
            .WithChangedOption(FormattingOptions.UseTabs, LanguageNames.CSharp, style.UsesTabs)
            .WithChangedOption(FormattingOptions.NewLine, LanguageNames.CSharp, style.LineEnding);
    }

    /// <summary>Reads the <c>.editorconfig</c> files in the folders above <paramref name="path"/>. One that cannot be read says nothing.</summary>
    private static async Task<ImmutableArray<DocumentInfo>> ReadFilesAsync(string? path, CancellationToken cancellationToken)
    {
        ImmutableArray<DocumentInfo>.Builder files = ImmutableArray.CreateBuilder<DocumentInfo>();
        for (string? folder = Path.GetDirectoryName(path); !string.IsNullOrEmpty(folder); folder = Path.GetDirectoryName(folder))
        {
            string file = Path.Combine(folder, FileName);
            if (!File.Exists(file))
            {
                continue;
            }
            try
            {
                SourceText text = SourceText.From(await File.ReadAllTextAsync(file, cancellationToken).ConfigureAwait(false));
                TextLoader loader = TextLoader.From(TextAndVersion.Create(text, VersionStamp.Create(), file));
                files.Add(DocumentInfo.Create(DocumentId.CreateNewId(ProjectId.CreateNewId()), FileName, loader: loader, filePath: file));
            }
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
            {
                // Dropped on purpose: see the summary.
            }
        }
        return files.ToImmutable();
    }
}
