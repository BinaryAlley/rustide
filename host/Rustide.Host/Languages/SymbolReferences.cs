using System.Collections.Immutable;
using System.Threading.Channels;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.FindSymbols;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// One search for every place that uses a symbol, told in batches while it runs, at the pace the frontend sets: with too many
/// batches on their way it holds back (FINDREF-024 to FINDREF-027).
/// </summary>
/// <param name="requestId">The request the batches belong to.</param>
/// <param name="send">Sends a batch. Called for one at a time.</param>
internal sealed class SymbolReferences(ulong requestId, Action<ReferencesFoundNotification> send)
{
    /// <summary>The most places that are told.</summary>
    public const int MaximumPlaceCount = 100_000;

    private const int MaximumBatchPlaceCount = 200;

    private const uint MaximumPendingBatchCount = 4;

    // How long a batch waits for more places, so that a slow search does not become a message for each place.
    private static readonly TimeSpan BatchDelay = TimeSpan.FromMilliseconds(200);

    private readonly Lock _lock = new();
    private readonly PendingBatches _pendingBatches = new(MaximumPendingBatchCount);
    private TaskCompletionSource _taken = new(TaskCreationOptions.RunContinuationsAsynchronously);

    /// <summary>Takes note that the frontend has taken <paramref name="batchCount"/> batches.</summary>
    /// <param name="batchCount">The number of batches, more than were sent if the frontend miscounts.</param>
    public void Take(uint batchCount)
    {
        TaskCompletionSource taken;
        lock (_lock)
        {
            _pendingBatches.Take(batchCount);
            taken = _taken;
            _taken = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        }
        taken.SetResult();
    }

    /// <summary>Finds and tells the places that use the symbol named at <paramref name="position"/>. To be called once.</summary>
    /// <param name="document">The document.</param>
    /// <param name="position">The position, inside the document's text.</param>
    /// <param name="isLoose">Whether the document is a loose file, searched on its own.</param>
    /// <param name="cancellationToken">Cancels the search.</param>
    /// <returns>That the search was completed, with every batch sent.</returns>
    public async Task<FindReferencesOutcome> FindAsync(Document document, int position, bool isLoose, CancellationToken cancellationToken)
    {
        Solution solution = document.Project.Solution;
        if (await SearchedSymbolAsync(document, position, cancellationToken).ConfigureAwait(false) is not { } symbol)
        {
            return new FindReferencesOutcome.Completed("", HasMore: false);
        }
        ReferenceDefinitions definitions = new(solution);
        definitions.NumberOf(symbol);
        using CancellationTokenSource enough = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        FoundReferences found = new(MaximumPlaceCount, enough);
        Task searching = SearchAsync(symbol, solution, isLoose ? [document] : null, found, enough.Token);
        try
        {
            await TellAsync(found.Reader, definitions, ProjectNamesOf(solution), cancellationToken).ConfigureAwait(false);
        }
        catch
        {
            await enough.CancelAsync().ConfigureAwait(false);
            await searching.ConfigureAwait(ConfigureAwaitOptions.SuppressThrowing);
            throw;
        }
        await searching.ConfigureAwait(false);
        return new FindReferencesOutcome.Completed(SymbolLabels.NameOf(symbol), found.HasMore);
    }

    /// <summary>Returns the symbol to search for: the one named at <paramref name="position"/>, where it is declared, or <see langword="null"/>.</summary>
    private static async Task<ISymbol?> SearchedSymbolAsync(Document document, int position, CancellationToken cancellationToken)
    {
        ISymbol? symbol = await SymbolPlaces.NamedSymbolAtAsync(document, position, cancellationToken).ConfigureAwait(false) switch
        {
            // Nobody declared this constructor, so the name can only mean the type.
            IMethodSymbol { MethodKind: MethodKind.Constructor, IsImplicitlyDeclared: true } constructor => constructor.ContainingType,
            IMethodSymbol { ReducedFrom: { } extension } => extension,
            IAliasSymbol alias => alias.Target,
            var named => named,
        };
        return symbol is null
            ? null
            : (await SymbolFinder.FindSourceDefinitionAsync(symbol, document.Project.Solution, cancellationToken).ConfigureAwait(false) ?? symbol).OriginalDefinition;
    }

    private static async Task SearchAsync(ISymbol symbol, Solution solution, ImmutableHashSet<Document>? documents, FoundReferences found, CancellationToken cancellationToken)
    {
        try
        {
            await SymbolFinder.FindReferencesAsync(symbol, solution, found, documents, cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (found.HasMore)
        {
            // Enough places are known, so the search was stopped.
        }
        finally
        {
            found.Complete();
        }
    }

    /// <summary>
    /// Returns the name of every project as the frontend shows it. One with several target frameworks is several projects here, whose
    /// names Roslyn writes as <c>App(net11.0)</c>.
    /// </summary>
    private static Dictionary<ProjectId, string> ProjectNamesOf(Solution solution)
    {
        HashSet<string> severalTimes = [.. solution.Projects.GroupBy(project => project.FilePath).Where(projects => projects.Count() > 1).Select(projects => projects.Key ?? "")];
        return solution.Projects.ToDictionary(project => project.Id, project =>
        {
            string name = project.Name;
            int framework = severalTimes.Contains(project.FilePath ?? "") && name.EndsWith(')') ? name.LastIndexOf('(') : -1;
            return framework > 0 && name[framework - 1] != ' ' ? name.Insert(framework, " ") : name;
        });
    }

    private async Task TellAsync(
        ChannelReader<FoundReference> found,
        ReferenceDefinitions definitions,
        Dictionary<ProjectId, string> projectNames,
        CancellationToken cancellationToken)
    {
        List<FoundReference> batch = new(MaximumBatchPlaceCount);
        while (await ReadBatchAsync(found, batch, definitions.HasUntold, cancellationToken).ConfigureAwait(false))
        {
            await WaitUntilTakenAsync(cancellationToken).ConfigureAwait(false);
            IReadOnlyList<ReferencePlace> places = await DescribeAsync(batch, definitions, projectNames, cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            lock (_lock)
            {
                _pendingBatches.Add();
            }
            send(new ReferencesFoundNotification(requestId, definitions.TakeUntold(), places));
            batch.Clear();
        }
    }

    /// <summary>
    /// Fills <paramref name="batch"/>, which is empty, until it is full, nothing more comes, or its first place has waited long enough.
    /// A definition that waits to be told counts as the first place.
    /// </summary>
    /// <returns>Whether there is something to tell.</returns>
    private static async Task<bool> ReadBatchAsync(ChannelReader<FoundReference> found, List<FoundReference> batch, bool hasUntoldDefinition, CancellationToken cancellationToken)
    {
        if (!hasUntoldDefinition && !await found.WaitToReadAsync(cancellationToken).ConfigureAwait(false))
        {
            return false;
        }
        using CancellationTokenSource waited = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        waited.CancelAfter(BatchDelay);
        try
        {
            while (batch.Count < MaximumBatchPlaceCount && await found.WaitToReadAsync(waited.Token).ConfigureAwait(false))
            {
                while (batch.Count < MaximumBatchPlaceCount && found.TryRead(out FoundReference reference))
                {
                    batch.Add(reference);
                }
            }
        }
        catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested)
        {
            // It has waited long enough.
        }
        return batch.Count > 0 || hasUntoldDefinition;
    }

    /// <summary>Waits until one more batch may be on its way.</summary>
    private async Task WaitUntilTakenAsync(CancellationToken cancellationToken)
    {
        while (true)
        {
            Task taken;
            lock (_lock)
            {
                if (!_pendingBatches.IsFull)
                {
                    return;
                }
                taken = _taken.Task;
            }
            await taken.WaitAsync(cancellationToken).ConfigureAwait(false);
        }
    }

    private static async Task<IReadOnlyList<ReferencePlace>> DescribeAsync(
        List<FoundReference> batch,
        ReferenceDefinitions definitions,
        Dictionary<ProjectId, string> projectNames,
        CancellationToken cancellationToken)
    {
        FoundReference[][] documents = [.. batch.GroupBy(reference => reference.Document.Id).Select(places => places.OrderBy(place => place.Name.Start).ToArray())];
        IReadOnlyList<(ISymbol Definition, ReferencePlace Place)>[] described = new IReadOnlyList<(ISymbol, ReferencePlace)>[documents.Length];
        // The search beside it needs processor cores as well.
        ParallelOptions options = new() { CancellationToken = cancellationToken, MaxDegreeOfParallelism = Math.Max(1, Environment.ProcessorCount / 2) };
        await Parallel.ForAsync(0, documents.Length, options, async (index, stopToken) =>
        {
            Document document = documents[index][0].Document;
            described[index] = await ReferenceLines.DescribeAsync(document, documents[index], projectNames[document.Project.Id], stopToken).ConfigureAwait(false);
        }).ConfigureAwait(false);
        return [.. described.SelectMany(places => places).Select(found => found.Place with { Definition = definitions.NumberOf(found.Definition) })];
    }
}
