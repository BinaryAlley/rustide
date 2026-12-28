using System.Security.Cryptography;
using System.Text;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Text;

namespace Rustide.Host.Languages;

/// <summary>A file that a change of several files would change, and which text of it is meant (RENAME-030). Quick actions and renames share it.</summary>
/// <param name="Path">Its path, as the frontend writes it when it is open.</param>
/// <param name="Version">The version of the open document, or <see langword="null"/> for a file that is not open.</param>
/// <param name="TextHash">The hash of the text of a file that is not open, or <see langword="null"/> for an open document.</param>
internal sealed record ChangedFile(string Path, ulong? Version, string? TextHash)
{
    /// <summary>The largest number of files that change.</summary>
    internal const int MaximumFileCount = 10_000;

    /// <summary>The largest number of edits in all files together.</summary>
    internal const int MaximumEditCount = 100_000;

    /// <summary>Why a file is not changed whose edits differ between two of its projects (RENAME-031).</summary>
    internal const string MeansDifferentThings = "This file means different things in two projects.";

    /// <summary>Says which text of <paramref name="document"/> is meant.</summary>
    /// <param name="document">The document before the change.</param>
    /// <param name="text">Its text.</param>
    /// <param name="open">The open documents of the solution.</param>
    /// <returns>The file, or <see langword="null"/> for a document that has none, so that nobody could apply edits to it.</returns>
    public static ChangedFile? Of(Document document, SourceText text, IReadOnlyDictionary<DocumentId, OpenDocument> open)
    {
        if (open.GetValueOrDefault(document.Id) is { } opened)
        {
            return new ChangedFile(opened.Path, opened.Version, null);
        }
        return document.FilePath is { } path ? new ChangedFile(path, null, HashOf(text)) : null;
    }

    /// <summary>Returns the SHA-256 of <paramref name="text"/> as RENAME-030 asks for it.</summary>
    private static string HashOf(SourceText text) => Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(text.ToString())));
}

/// <summary>A document that the frontend has open.</summary>
/// <param name="Path">Its path, as the frontend writes it.</param>
/// <param name="Version">The version of its text.</param>
internal sealed record OpenDocument(string Path, ulong Version);
