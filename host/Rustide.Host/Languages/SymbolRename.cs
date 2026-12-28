using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Rename;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// Works out what a rename changes (RENAME-026 to RENAME-031): the difference between a solution and what Roslyn makes of it. The places come from the same call as the
/// edits, with a name that stands nowhere, so that both cannot disagree. Nothing is applied and no file is written. Uses Roslyn's public APIs only.
/// </summary>
/// <param name="document">The document that the rename starts in.</param>
/// <param name="isLoose">Whether it is in no project.</param>
/// <param name="open">The open documents of its solution.</param>
internal sealed class SymbolRename(Document document, bool isLoose, IReadOnlyDictionary<DocumentId, OpenDocument> open)
{
    /// <summary>The largest length of a new name, in UTF-16 code units (RENAME-028).</summary>
    private const int MaximumNameLength = 512;

    /// <summary>What Roslyn does not take as a name, though the language does.</summary>
    private static readonly HashSet<string> NamesNotTaken = new(["var", "dynamic", "unmanaged", "notnull"], StringComparer.Ordinal);

    private readonly Solution _solution = document.Project.Solution;

    /// <summary>Finds the places that a rename of the name at <paramref name="position"/> would change.</summary>
    /// <param name="position">A place in the name or directly behind it.</param>
    /// <param name="scope">What is renamed besides the symbol.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The places, or why there are none.</returns>
    public async Task<RenamePlacesOutcome> FindPlacesAsync(int position, RenameScope scope, CancellationToken cancellationToken)
    {
        (RenameTarget? target, bool hasTooManyUses, string reason, string? libraryName) = await TargetAsync(position, scope, cancellationToken).ConfigureAwait(false);
        if (target is null)
        {
            return new RenamePlacesOutcome.NotRenamable(reason, libraryName);
        }
        if (hasTooManyUses)
        {
            return new RenamePlacesOutcome.TooMany();
        }
        string name = target.Symbol.Name;
        string elsewhere = $"Renamed{Guid.NewGuid():N}" + (name.EndsWith(RenamedName.AttributeEnding, StringComparison.Ordinal) ? RenamedName.AttributeEnding : "");
        RenamedSolution renamed = await RenameAsync(target, scope, elsewhere, cancellationToken).ConfigureAwait(false);
        if (await MergedFilesAsync(renamed, cancellationToken).ConfigureAwait(false) is not { } files)
        {
            return new RenamePlacesOutcome.Failed(ChangedFile.MeansDifferentThings);
        }
        if (IsTooMuch(files))
        {
            return new RenamePlacesOutcome.TooMany();
        }
        RenamedFile? asked = files.FirstOrDefault(file => file.Holders.Contains(document.Id));
        if (asked is null || !asked.Edits.Any(edit => edit.Span == target.Name) || files.Any(file => file.Edits.Any(edit => edit.NameOffset is null)))
        {
            return new RenamePlacesOutcome.Failed("The places of the name cannot be told apart from what else the rename changes.");
        }
        string? typeFile = target.Symbol is not INamedTypeSymbol ? null
            : name == Path.GetFileNameWithoutExtension(asked.File.Path) ? RenameTypeFile.Same
            : RenameTypeFile.Different;
        IEnumerable<FilePlaces> places = files.Select(file => new FilePlaces(
            file.File.Path,
            file.File.Version,
            file.File.TextHash,
            [.. file.Edits.Select(edit => new RenamePlace((uint)edit.Span.Start, (uint)edit.Span.End, edit.Kind))]));
        return new RenamePlacesOutcome.Found(name, (uint)target.Name.Start, (uint)target.Name.End, target.Overloads, typeFile, [.. places]);
    }

    /// <summary>Works out the edits that give what the name at <paramref name="position"/> stands for the name <paramref name="newName"/>.</summary>
    /// <param name="position">A place in the name or directly behind it.</param>
    /// <param name="scope">What is renamed besides the symbol.</param>
    /// <param name="newName">The new name.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The edits and the conflicts, or why there are none.</returns>
    public async Task<RenameOutcome> WorkOutAsync(int position, RenameScope scope, string newName, CancellationToken cancellationToken)
    {
        if (newName.Length > MaximumNameLength)
        {
            return new RenameOutcome.Failed($"The new name has {newName.Length} characters, more than {MaximumNameLength}.");
        }
        if (!SyntaxFacts.IsValidIdentifier(newName) || NamesNotTaken.Contains(newName))
        {
            return new RenameOutcome.InvalidName();
        }
        (RenameTarget? target, bool hasTooManyUses, string reason, string? libraryName) = await TargetAsync(position, scope, cancellationToken).ConfigureAwait(false);
        if (target is null)
        {
            return new RenameOutcome.NotRenamable(reason, libraryName);
        }
        if (target.Symbol.Name == newName)
        {
            return new RenameOutcome.Renamed([], [], HasMoreConflicts: false);
        }
        if (hasTooManyUses)
        {
            return new RenameOutcome.TooMany();
        }
        RenamedSolution renamed = await RenameAsync(target, scope, newName, cancellationToken).ConfigureAwait(false);
        if (await MergedFilesAsync(renamed, cancellationToken).ConfigureAwait(false) is not { } files)
        {
            return new RenameOutcome.Failed(ChangedFile.MeansDifferentThings);
        }
        if (IsTooMuch(files))
        {
            return new RenameOutcome.TooMany();
        }
        (IReadOnlyList<RenameConflict> conflicts, bool hasMore) = await new RenameConflicts(renamed, target.Symbol, newName, document.Id, open).FindAsync(cancellationToken).ConfigureAwait(false);
        IEnumerable<FileEdits> edits = files.Select(file => new FileEdits(
            file.File.Path,
            file.File.Version,
            file.File.TextHash,
            [.. file.Edits.Select(edit => new DocumentChange((uint)edit.Span.Start, (uint)edit.Span.End, edit.Text))]));
        return new RenameOutcome.Renamed([.. edits], conflicts, hasMore);
    }

    private static bool IsTooMuch(IReadOnlyList<RenamedFile> files) => files.Count > ChangedFile.MaximumFileCount || files.Sum(file => file.Edits.Count) > ChangedFile.MaximumEditCount;

    /// <summary>Returns what is renamed, or why nothing is. A member of a library that belongs together with it is found with its uses.</summary>
    private async Task<(RenameTarget? Target, bool HasTooManyUses, string Reason, string? LibraryName)> TargetAsync(int position, RenameScope scope, CancellationToken cancellationToken)
    {
        (RenameTarget? target, string reason, string? libraryName) = await RenameTarget.FindAsync(document, position, cancellationToken).ConfigureAwait(false);
        if (target is null)
        {
            return (null, false, reason, libraryName);
        }
        ISymbol[] symbols = IncludesOverloads(target, scope) ? [target.Symbol, .. RenameTarget.OverloadsOf(target.Symbol)] : [target.Symbol];
        RenameUses uses = await RenameUses.FindAsync(symbols, document, isLoose, cancellationToken).ConfigureAwait(false);
        // The search for an alias or a type goes on to members too, which are not renamed with it.
        bool belongsToLibrary = target.Symbol is IMethodSymbol or IPropertySymbol or IEventSymbol && uses.BelongToLibrary;
        return belongsToLibrary ? (null, false, RenameObstacle.Library, target.Symbol.Name) : (target, uses.AreTooMany, reason, libraryName);
    }

    private static bool IncludesOverloads(RenameTarget target, RenameScope scope) =>
        target.Overloads == RenameOverloads.Always || (target.Overloads == RenameOverloads.Optional && scope.IncludeOverloads);

    /// <summary>Lets Roslyn rename <paramref name="target"/>, and splits what it changes into edits.</summary>
    private async Task<RenamedSolution> RenameAsync(RenameTarget target, RenameScope scope, string newName, CancellationToken cancellationToken)
    {
        SymbolRenameOptions options = new(IncludesOverloads(target, scope), scope.IncludeStrings, scope.IncludeComments, RenameFile: false);
        Solution after = await Renamer.RenameSymbolAsync(_solution, target.Symbol, options, newName, cancellationToken).ConfigureAwait(false);
        Dictionary<DocumentId, RenamedDocument> documents = [];
        foreach (ProjectChanges project in after.GetChanges(_solution).GetProjectChanges())
        {
            foreach (DocumentId id in project.GetChangedDocuments())
            {
                cancellationToken.ThrowIfCancellationRequested();
                if (project.OldProject.GetDocument(id) is not { } old
                    || project.NewProject.GetDocument(id) is not { } changed
                    || await old.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is not { } root)
                {
                    continue;
                }
                SourceText text = await old.GetTextAsync(cancellationToken).ConfigureAwait(false);
                IEnumerable<TextChange> changes = await changed.GetTextChangesAsync(old, cancellationToken).ConfigureAwait(false);
                IReadOnlyList<RenameEdit> edits = RenameEdits.Of(text.ToString(), changes, new RenamedName(target.Symbol.Name), new RenamedName(newName), start => KindAt(root, start));
                if (edits.Count > 0)
                {
                    documents.Add(id, new RenamedDocument(old, root, text, edits));
                }
            }
        }
        return new RenamedSolution(_solution, after, documents);
    }

    /// <summary>Returns what the text at <paramref name="position"/> is part of, one of <see cref="RenamePlaceKind"/>.</summary>
    private static string KindAt(SyntaxNode root, int position)
    {
        SyntaxToken token = root.FindToken(position, findInsideTrivia: true);
        if (!token.Span.Contains(position) || token.Kind() is SyntaxKind.XmlTextLiteralToken or SyntaxKind.XmlEntityLiteralToken)
        {
            return RenamePlaceKind.Comment;
        }
        return token.Kind() is SyntaxKind.StringLiteralToken
            or SyntaxKind.InterpolatedStringTextToken
            or SyntaxKind.SingleLineRawStringLiteralToken
            or SyntaxKind.MultiLineRawStringLiteralToken
            or SyntaxKind.Utf8StringLiteralToken
            or SyntaxKind.Utf8SingleLineRawStringLiteralToken
            or SyntaxKind.Utf8MultiLineRawStringLiteralToken
            or SyntaxKind.CharacterLiteralToken
            ? RenamePlaceKind.String
            : RenamePlaceKind.Code;
    }

    /// <summary>
    /// Returns the edits of each file, the file asked about first, or <see langword="null"/> when code that is active in two projects is changed differently, or in one and not in
    /// the other (RENAME-031). A file in several projects, or for several target frameworks, is told once.
    /// </summary>
    private async Task<List<RenamedFile>?> MergedFilesAsync(RenamedSolution renamed, CancellationToken cancellationToken)
    {
        Dictionary<string, RenamedFile> files = new(ProjectPath.Comparer);
        foreach ((DocumentId id, RenamedDocument changed) in renamed.Documents)
        {
            cancellationToken.ThrowIfCancellationRequested();
            if (ChangedFile.Of(changed.Document, changed.Text, open) is not { } file || files.ContainsKey(file.Path))
            {
                continue;
            }
            DocumentId[] holders = isLoose ? [id] : [id, .. changed.Document.GetLinkedDocumentIds()];
            if (holders.Length == 1)
            {
                files.Add(file.Path, new RenamedFile(file, holders, changed.Edits));
                continue;
            }
            if (await MergedAsync(renamed, holders, changed, cancellationToken).ConfigureAwait(false) is not { } edits)
            {
                return null;
            }
            files.Add(file.Path, new RenamedFile(file, holders, edits));
        }
        return [.. files.Values.OrderBy(file => file.Holders.Contains(document.Id) ? 0 : 1).ThenBy(file => file.File.Path, StringComparer.Ordinal)];
    }

    /// <summary>Returns the edits of all <paramref name="holders"/> of one file, or <see langword="null"/> when they contradict each other.</summary>
    private static async Task<IReadOnlyList<RenameEdit>?> MergedAsync(RenamedSolution renamed, IReadOnlyList<DocumentId> holders, RenamedDocument first, CancellationToken cancellationToken)
    {
        SortedDictionary<(int Start, int End), RenameEdit> merged = [];
        foreach (RenameEdit edit in holders.SelectMany(id => renamed.Documents.GetValueOrDefault(id)?.Edits ?? []))
        {
            (int Start, int End) place = (edit.Span.Start, edit.Span.End);
            if (!merged.TryAdd(place, edit) && merged[place].Text != edit.Text)
            {
                return null;
            }
        }
        foreach (DocumentId id in holders)
        {
            HashSet<TextSpan> own = [.. (renamed.Documents.GetValueOrDefault(id)?.Edits ?? []).Select(edit => edit.Span)];
            // Words in comments and strings mean the same in every project, whether or not Roslyn looks at them there.
            RenameEdit[] missing = [.. merged.Values.Where(edit => edit.Kind == RenamePlaceKind.Code && !own.Contains(edit.Span))];
            if (missing.Length > 0 && !await LeavesOutAsync(renamed.Before.GetDocument(id), first.Text, missing, cancellationToken).ConfigureAwait(false))
            {
                return null;
            }
        }
        IReadOnlyList<RenameEdit> edits = [.. merged.Values];
        return edits.Zip(edits.Skip(1)).All(pair => pair.First.Span.End <= pair.Second.Span.Start) ? edits : null;
    }

    /// <summary>Returns whether <paramref name="document"/> leaves out all the code that <paramref name="edits"/> change in <paramref name="text"/>, by <c>#if</c>.</summary>
    private static async Task<bool> LeavesOutAsync(Document? document, SourceText text, IEnumerable<RenameEdit> edits, CancellationToken cancellationToken) =>
        document is not null
        && await document.GetSyntaxRootAsync(cancellationToken).ConfigureAwait(false) is { } root
        && text.ContentEquals(await document.GetTextAsync(cancellationToken).ConfigureAwait(false))
        && edits.All(edit => root.FindTrivia(edit.Span.Start).IsKind(SyntaxKind.DisabledTextTrivia));
}

/// <summary>What is renamed besides a symbol (RENAME-008).</summary>
/// <param name="IncludeOverloads">Whether the other methods of the same name in the type are renamed too.</param>
/// <param name="IncludeComments">Whether the name is renamed in comments too.</param>
/// <param name="IncludeStrings">Whether the name is renamed in strings too.</param>
internal readonly record struct RenameScope(bool IncludeOverloads, bool IncludeComments, bool IncludeStrings);

/// <summary>What Roslyn made of a solution for a rename.</summary>
/// <param name="Before">The solution before the rename.</param>
/// <param name="After">The solution after it.</param>
/// <param name="Documents">The documents that changed.</param>
internal sealed record RenamedSolution(Solution Before, Solution After, IReadOnlyDictionary<DocumentId, RenamedDocument> Documents);

/// <summary>A document that a rename changes.</summary>
/// <param name="Document">The document before the rename.</param>
/// <param name="Root">Its syntax.</param>
/// <param name="Text">Its text.</param>
/// <param name="Edits">The edits, in order.</param>
internal sealed record RenamedDocument(Document Document, SyntaxNode Root, SourceText Text, IReadOnlyList<RenameEdit> Edits);

/// <summary>A file that a rename changes.</summary>
/// <param name="File">Which text of the file is meant.</param>
/// <param name="Holders">Its documents, one for each project that has it.</param>
/// <param name="Edits">The edits of all projects, in order.</param>
internal sealed record RenamedFile(ChangedFile File, IReadOnlyList<DocumentId> Holders, IReadOnlyList<RenameEdit> Edits);
