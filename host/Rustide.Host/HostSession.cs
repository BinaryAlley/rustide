using Rustide.Host.Building;
using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host;

/// <summary>
/// One run of the host: announces itself, then answers each message the frontend sends until its input ends. Requests
/// run in the background, so a cancellation can arrive while they work.
/// </summary>
/// <param name="input">The frontend's messages, one per line.</param>
/// <param name="output">Where messages to the frontend go.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class HostSession(TextReader input, MessageWriter output, TextWriter diagnostics)
{
    private readonly TextWriter _diagnostics = TextWriter.Synchronized(diagnostics);
    private readonly Lock _requestsLock = new();
    private readonly Dictionary<ulong, CancellationTokenSource> _cancellationByRequest = [];
    private readonly List<Task> _requestTasks = [];
    // How fast the frontend takes the batches of each request that tells its answer in several of them.
    private readonly Dictionary<ulong, BatchPace> _pacesByRequest = [];
    private readonly LanguageWorkspace _workspace = new();

    /// <summary>
    /// Sends the ready notification, handles every line of the input, and returns once the input has ended and every
    /// request it started has been answered.
    /// </summary>
    /// <returns>A task that ends with the session.</returns>
    public async Task RunAsync()
    {
        _workspace.KnowledgeChanged += () => output.Write(new LanguageKnowledgeChangedNotification());
        output.Write(new HostReadyNotification(ProtocolVersion.Current));
        // The messages are read on a thread of their own: a request that keeps the whole thread pool busy must not delay the
        // messages after it, least of all its own cancellation.
        await Task.Factory.StartNew(ReadMessages, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default).ConfigureAwait(false);
        Task[] remainingTasks;
        lock (_requestsLock)
        {
            // Nobody can say any more that a batch was taken, so a search that holds back would never end.
            foreach (ulong requestId in _pacesByRequest.Keys)
            {
                _cancellationByRequest.GetValueOrDefault(requestId)?.Cancel();
            }
            remainingTasks = [.. _requestTasks];
        }
        await Task.WhenAll(remainingTasks).ConfigureAwait(false);
        // Nothing may be written once the session is over.
        await _workspace.WaitForComparisonsAsync().ConfigureAwait(false);
        _workspace.Dispose();
    }

    /// <summary>Answers the request: one notification per project, then the response.</summary>
    /// <param name="request">The request to answer.</param>
    /// <param name="cancellationToken">Cancels the request: projects not started yet are skipped.</param>
    /// <returns>A task that ends once the response is written.</returns>
    internal async Task AnswerRequestAsync(EvaluateProjectsRequest request, CancellationToken cancellationToken)
    {
        EvaluationCompletion completion = await EvaluateAsync(request, cancellationToken).ConfigureAwait(false);
        output.Write(new EvaluateProjectsResponse(request.RequestId, completion));
    }

    private void ReadMessages()
    {
        while (input.ReadLine() is { } line)
        {
            HandleLine(line);
        }
    }

    private void HandleLine(string line)
    {
        IMessageToHost message;
        try
        {
            message = MessageCodec.DecodeMessageToHost(line);
        }
        catch (InvalidMessageException exception)
        {
            _diagnostics.WriteLine($"Ignored a line from the frontend: {exception.Message}");
            return;
        }
        switch (message)
        {
            case EvaluateProjectsRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerRequestAsync(request, cancellationToken));
                break;
            case ProjectPropertiesRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerProjectPropertiesAsync(request, cancellationToken));
                break;
            case OpenWorkspaceRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerOpenWorkspaceAsync(request, cancellationToken));
                break;
            case ClassifyRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerClassifyAsync(request, cancellationToken), readsDocuments: true);
                break;
            case CompletionRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerCompletionAsync(request, cancellationToken), readsDocuments: true);
                break;
            case CompletionDescriptionRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerCompletionDescriptionAsync(request, cancellationToken), readsDocuments: true);
                break;
            case CompletionCommitRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerCompletionCommitAsync(request, cancellationToken), readsDocuments: true);
                break;
            case FindCallersRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerFindCallersAsync(request, cancellationToken), readsDocuments: true);
                break;
            case CountReferencesRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerCountReferencesAsync(request, cancellationToken), readsDocuments: true);
                break;
            case HighlightSymbolRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerHighlightSymbolAsync(request, cancellationToken), readsDocuments: true);
                break;
            case DescribeSymbolRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerDescribeSymbolAsync(request, cancellationToken), readsDocuments: true);
                break;
            case ParameterInfoRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerParameterInfoAsync(request, cancellationToken), readsDocuments: true);
                break;
            case InheritanceMarginRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerInheritanceMarginAsync(request, cancellationToken), readsDocuments: true);
                break;
            case SymbolLocationRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerSymbolLocationsAsync(request, cancellationToken), readsDocuments: true);
                break;
            case UnnecessaryCodeRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerUnnecessaryCodeAsync(request, cancellationToken), readsDocuments: true);
                break;
            case DiagnosticsRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerDiagnosticsAsync(request, cancellationToken), readsDocuments: true);
                break;
            case QuickActionsRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerQuickActionsAsync(request, cancellationToken), readsDocuments: true);
                break;
            case QuickActionChangesRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerQuickActionChangesAsync(request, cancellationToken), readsDocuments: true);
                break;
            case RenamePlacesRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerRenamePlacesAsync(request, cancellationToken), readsDocuments: true);
                break;
            case RenameRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerRenameAsync(request, cancellationToken), readsDocuments: true);
                break;
            case ReadExpressionRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerReadExpressionAsync(request, cancellationToken), readsDocuments: true);
                break;
            case FormatRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerFormatAsync(request, cancellationToken), readsDocuments: true);
                break;
            case OrganizeUsingsRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerOrganizeUsingsAsync(request, cancellationToken), readsDocuments: true);
                break;
            case FindReferencesRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerFindReferencesAsync(request, cancellationToken), readsDocuments: true);
                break;
            case ReferencesTakenNotification taken:
                TakeBatches(taken.RequestId, taken.BatchCount);
                break;
            case ListDeclarationsRequest request:
                StartRequest(request.RequestId, cancellationToken => AnswerListDeclarationsAsync(request, cancellationToken), readsDocuments: true);
                break;
            case DeclarationsTakenNotification taken:
                TakeBatches(taken.RequestId, taken.BatchCount);
                break;
            case WorkspaceClosedNotification:
                _workspace.CloseSolution();
                break;
            case DocumentOpenedNotification opened:
                _workspace.OpenDocument(opened.Path, opened.Version, opened.Text);
                break;
            case DocumentChangedNotification changed when !_workspace.ChangeDocument(changed.Path, changed.Version, changed.Changes):
                _diagnostics.WriteLine($"Ignored the changes to {changed.Path}: the document is not open, or the changes do not fit its text.");
                break;
            case DocumentChangedNotification:
                break;
            case DocumentClosedNotification closed:
                _workspace.CloseDocument(closed.Path);
                break;
            case SourceFilesAddedNotification added:
                _workspace.AddSourceFiles(added.ProjectPath, added.Paths);
                break;
            case SourceFilesChangedNotification changedFiles:
                _workspace.ChangeSourceFiles(changedFiles.Paths);
                break;
            case CancelRequestNotification cancellation:
                CancelRequest(cancellation.RequestId);
                break;
            case BuildSolutionRequest or BuildOutputTakenNotification:
                _diagnostics.WriteLine($"Ignored a {message.GetType().Name}: only a host started with the argument `build` builds.");
                break;
            case DiscoverTestsRequest or RunTestsRequest:
                _diagnostics.WriteLine($"Ignored a {message.GetType().Name}: only a host started with the argument `test` finds and runs tests.");
                break;
            case ListProjectKindsRequest or CreateProjectRequest:
                _diagnostics.WriteLine($"Ignored a {message.GetType().Name}: only a host started with the argument `projects` lists kinds of projects and creates projects.");
                break;
        }
    }

    private async Task AnswerOpenWorkspaceAsync(OpenWorkspaceRequest request, CancellationToken cancellationToken)
    {
        EvaluationCompletion completion = await _workspace
            .OpenSolutionAsync(request.SolutionPath, cancellationToken, request.Configuration, request.Platform, request.UnloadedProjectPaths)
            .ConfigureAwait(false);
        output.Write(new OpenWorkspaceResponse(request.RequestId, completion));
    }

    private async Task AnswerClassifyAsync(ClassifyRequest request, CancellationToken cancellationToken)
    {
        ClassifyOutcome outcome;
        try
        {
            outcome = await _workspace
                .ClassifyAsync(
                    request.Path,
                    request.Version,
                    request.Start,
                    request.End,
                    request.ColorizeRegularExpressions,
                    request.ColorizeJson,
                    cancellationToken)
                .ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new ClassifyOutcome.Failed(exception.Message);
        }
        output.Write(new ClassifyResponse(request.RequestId, outcome));
    }

    private async Task AnswerCompletionAsync(CompletionRequest request, CancellationToken cancellationToken)
    {
        CompletionOutcome outcome;
        try
        {
            outcome = request.Input is { } input
                ? await _workspace.CompleteInputAsync(request.Path, request.Version, request.Position, input, request.Trigger, cancellationToken).ConfigureAwait(false)
                : await _workspace.CompleteAsync(request.Path, request.Version, request.Position, request.Trigger, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new CompletionOutcome.Failed(exception.Message);
        }
        output.Write(new CompletionResponse(request.RequestId, outcome));
    }

    private async Task AnswerCompletionDescriptionAsync(CompletionDescriptionRequest request, CancellationToken cancellationToken)
    {
        CompletionDescriptionOutcome outcome;
        try
        {
            outcome = await _workspace.DescribeCompletionAsync(request.Path, request.EntryId, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new CompletionDescriptionOutcome.Failed(exception.Message);
        }
        output.Write(new CompletionDescriptionResponse(request.RequestId, outcome));
    }

    private async Task AnswerCompletionCommitAsync(CompletionCommitRequest request, CancellationToken cancellationToken)
    {
        CompletionCommitOutcome outcome;
        try
        {
            outcome = await _workspace.CommitCompletionAsync(request.Path, request.Version, request.EntryId, request.CommitCharacter, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new CompletionCommitOutcome.Failed(exception.Message);
        }
        output.Write(new CompletionCommitResponse(request.RequestId, outcome));
    }

    private async Task AnswerCountReferencesAsync(CountReferencesRequest request, CancellationToken cancellationToken)
    {
        CountReferencesOutcome outcome;
        try
        {
            outcome = await _workspace.CountReferencesAsync(request.Path, request.Version, request.Position, request.Limit, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new CountReferencesOutcome.Failed(exception.Message);
        }
        output.Write(new CountReferencesResponse(request.RequestId, outcome));
    }

    private async Task AnswerFindCallersAsync(FindCallersRequest request, CancellationToken cancellationToken)
    {
        FindCallersOutcome outcome;
        try
        {
            outcome = await _workspace.FindCallersAsync(request.Path, request.Version, request.Position, request.ProjectPaths, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new FindCallersOutcome.Failed(exception.Message);
        }
        output.Write(new FindCallersResponse(request.RequestId, outcome));
    }

    private async Task AnswerHighlightSymbolAsync(HighlightSymbolRequest request, CancellationToken cancellationToken)
    {
        HighlightSymbolOutcome outcome;
        try
        {
            outcome = await _workspace.HighlightSymbolAsync(request.Path, request.Version, request.Position, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new HighlightSymbolOutcome.Failed(exception.Message);
        }
        output.Write(new HighlightSymbolResponse(request.RequestId, outcome));
    }

    private async Task AnswerInheritanceMarginAsync(InheritanceMarginRequest request, CancellationToken cancellationToken)
    {
        InheritanceMarginOutcome outcome;
        try
        {
            outcome = await _workspace.InheritanceMarginAsync(request.Path, request.Version, request.Start, request.End, request.IncludeGlobalImports, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new InheritanceMarginOutcome.Failed(exception.Message);
        }
        output.Write(new InheritanceMarginResponse(request.RequestId, outcome));
    }

    private async Task AnswerDescribeSymbolAsync(DescribeSymbolRequest request, CancellationToken cancellationToken)
    {
        DescribeSymbolOutcome outcome;
        try
        {
            outcome = await _workspace.DescribeSymbolAsync(request.Path, request.Version, request.Position, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new DescribeSymbolOutcome.Failed(exception.Message);
        }
        output.Write(new DescribeSymbolResponse(request.RequestId, outcome));
    }

    private async Task AnswerParameterInfoAsync(ParameterInfoRequest request, CancellationToken cancellationToken)
    {
        ParameterInfoOutcome outcome;
        try
        {
            outcome = await _workspace.DescribeCallAsync(request.Path, request.Version, request.Position, request.TypedCharacter, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new ParameterInfoOutcome.Failed(exception.Message);
        }
        output.Write(new ParameterInfoResponse(request.RequestId, outcome));
    }

    private async Task AnswerSymbolLocationsAsync(SymbolLocationRequest request, CancellationToken cancellationToken)
    {
        SymbolLocationOutcome outcome;
        try
        {
            outcome = await _workspace
                .FindSymbolLocationsAsync(request.Path, request.Version, request.Position, request.Relation, cancellationToken)
                .ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new SymbolLocationOutcome.Failed(exception.Message);
        }
        output.Write(new SymbolLocationResponse(request.RequestId, outcome));
    }

    private async Task AnswerUnnecessaryCodeAsync(UnnecessaryCodeRequest request, CancellationToken cancellationToken)
    {
        UnnecessaryCodeOutcome outcome;
        try
        {
            outcome = await _workspace.FindUnnecessaryCodeAsync(request.Path, request.Version, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new UnnecessaryCodeOutcome.Failed(exception.Message);
        }
        output.Write(new UnnecessaryCodeResponse(request.RequestId, outcome));
    }

    private async Task AnswerDiagnosticsAsync(DiagnosticsRequest request, CancellationToken cancellationToken)
    {
        DiagnosticsOutcome outcome;
        try
        {
            outcome = await _workspace.FindDiagnosticsAsync(request.Path, request.Version, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new DiagnosticsOutcome.Failed(exception.Message);
        }
        output.Write(new DiagnosticsResponse(request.RequestId, outcome));
    }

    private async Task AnswerQuickActionsAsync(QuickActionsRequest request, CancellationToken cancellationToken)
    {
        QuickActionsOutcome outcome;
        try
        {
            outcome = await _workspace.FindQuickActionsAsync(request.Path, request.Version, request.Start, request.End, _diagnostics.WriteLine, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new QuickActionsOutcome.Failed(exception.Message);
        }
        output.Write(new QuickActionsResponse(request.RequestId, outcome));
    }

    private async Task AnswerQuickActionChangesAsync(QuickActionChangesRequest request, CancellationToken cancellationToken)
    {
        QuickActionChangesOutcome outcome;
        try
        {
            outcome = await _workspace
                .WorkOutQuickActionAsync(request.Path, request.Version, request.List, request.Action, request.FixAll, _diagnostics.WriteLine, cancellationToken)
                .ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new QuickActionChangesOutcome.Failed(exception.Message);
        }
        output.Write(new QuickActionChangesResponse(request.RequestId, outcome));
    }

    private async Task AnswerRenamePlacesAsync(RenamePlacesRequest request, CancellationToken cancellationToken)
    {
        RenamePlacesOutcome outcome;
        try
        {
            RenameScope scope = new(request.IncludeOverloads, request.IncludeComments, request.IncludeStrings);
            outcome = await _workspace.FindRenamePlacesAsync(request.Path, request.Version, request.Position, scope, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new RenamePlacesOutcome.Failed(exception.Message);
        }
        output.Write(new RenamePlacesResponse(request.RequestId, outcome));
    }

    private async Task AnswerRenameAsync(RenameRequest request, CancellationToken cancellationToken)
    {
        RenameOutcome outcome;
        try
        {
            RenameScope scope = new(request.IncludeOverloads, request.IncludeComments, request.IncludeStrings);
            outcome = await _workspace.WorkOutRenameAsync(request.Path, request.Version, request.Position, scope, request.NewName, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new RenameOutcome.Failed(exception.Message);
        }
        output.Write(new RenameResponse(request.RequestId, outcome));
    }

    private async Task AnswerReadExpressionAsync(ReadExpressionRequest request, CancellationToken cancellationToken)
    {
        ReadExpressionOutcome outcome;
        try
        {
            outcome = await _workspace.ReadExpressionAsync(request, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new ReadExpressionOutcome.Failed(exception.Message);
        }
        output.Write(new ReadExpressionResponse(request.RequestId, outcome));
    }

    private async Task AnswerFormatAsync(FormatRequest request, CancellationToken cancellationToken)
    {
        FormatOutcome outcome;
        try
        {
            outcome = await _workspace.FormatAsync(request.Path, request.Version, request.Scope, request.Style, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new FormatOutcome.Failed(exception.Message);
        }
        output.Write(new FormatResponse(request.RequestId, outcome));
    }

    private async Task AnswerOrganizeUsingsAsync(OrganizeUsingsRequest request, CancellationToken cancellationToken)
    {
        OrganizeUsingsOutcome outcome;
        try
        {
            outcome = await _workspace.OrganizeUsingsAsync(request, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new OrganizeUsingsOutcome.Failed(exception.Message);
        }
        output.Write(new OrganizeUsingsResponse(request.RequestId, outcome));
    }

    private async Task AnswerFindReferencesAsync(FindReferencesRequest request, CancellationToken cancellationToken)
    {
        SymbolReferences references = new(request.RequestId, output.Write);
        lock (_requestsLock)
        {
            _pacesByRequest.Add(request.RequestId, references.Pace);
        }
        FindReferencesOutcome outcome;
        try
        {
            outcome = await _workspace.FindReferencesAsync(request.Path, request.Version, request.Position, references, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new FindReferencesOutcome.Failed(exception.Message);
        }
        finally
        {
            lock (_requestsLock)
            {
                _pacesByRequest.Remove(request.RequestId);
            }
        }
        output.Write(new FindReferencesResponse(request.RequestId, outcome));
    }

    private async Task AnswerListDeclarationsAsync(ListDeclarationsRequest request, CancellationToken cancellationToken)
    {
        SolutionDeclarations declarations = new(request.RequestId, output.Write);
        lock (_requestsLock)
        {
            _pacesByRequest.Add(request.RequestId, declarations.Pace);
        }
        ListDeclarationsOutcome outcome;
        try
        {
            outcome = await _workspace.ListDeclarationsAsync(request.KnownRevision, declarations, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception exception) when (exception is not OperationCanceledException)
        {
            outcome = new ListDeclarationsOutcome.Failed(exception.Message);
        }
        finally
        {
            lock (_requestsLock)
            {
                _pacesByRequest.Remove(request.RequestId);
            }
        }
        output.Write(new ListDeclarationsResponse(request.RequestId, outcome));
    }

    private void TakeBatches(ulong requestId, uint batchCount)
    {
        BatchPace? pace;
        lock (_requestsLock)
        {
            pace = _pacesByRequest.GetValueOrDefault(requestId);
        }
        // The last batches of a request are said to be taken when it has ended already.
        pace?.Take(batchCount);
    }

    /// <summary>
    /// Starts answering a request. A request that reads the open documents starts on the reading thread, so it reads them
    /// as the messages before it left them, not as later ones change them; it yields as soon as it has read them.
    /// </summary>
    /// <param name="requestId">The request's identifier.</param>
    /// <param name="answer">Answers the request.</param>
    /// <param name="readsDocuments">Whether the request reads the open documents.</param>
    private void StartRequest(ulong requestId, Func<CancellationToken, Task> answer, bool readsDocuments = false)
    {
        CancellationTokenSource cancellation = new();
        lock (_requestsLock)
        {
            if (_cancellationByRequest.ContainsKey(requestId))
            {
                _diagnostics.WriteLine($"Ignored request {requestId}: a request with that id is still running.");
                cancellation.Dispose();
                return;
            }
            _cancellationByRequest.Add(requestId, cancellation);
            _requestTasks.RemoveAll(task => task.IsCompleted);
        }
        Task running = readsDocuments ? RunRequestAsync(requestId, answer, cancellation) : Task.Run(() => RunRequestAsync(requestId, answer, cancellation));
        lock (_requestsLock)
        {
            _requestTasks.Add(running);
        }
    }

    private async Task RunRequestAsync(ulong requestId, Func<CancellationToken, Task> answer, CancellationTokenSource cancellation)
    {
        try
        {
            await answer(cancellation.Token).ConfigureAwait(false);
        }
        catch (Exception exception)
        {
            _diagnostics.WriteLine($"Request {requestId} could not be answered: {exception}");
        }
        finally
        {
            lock (_requestsLock)
            {
                _cancellationByRequest.Remove(requestId);
                cancellation.Dispose();
            }
        }
    }

    private void CancelRequest(ulong requestId)
    {
        lock (_requestsLock)
        {
            if (_cancellationByRequest.TryGetValue(requestId, out CancellationTokenSource? cancellation))
            {
                cancellation.Cancel();
            }
            else
            {
                _diagnostics.WriteLine($"Ignored the cancellation of request {requestId}: no such request is running.");
            }
        }
    }

    private async Task AnswerProjectPropertiesAsync(ProjectPropertiesRequest request, CancellationToken cancellationToken)
    {
        ProjectPropertiesOutcome outcome;
        try
        {
            outcome = await ReadProjectPropertiesAsync(request, cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            outcome = new ProjectPropertiesOutcome.Cancelled();
        }
        catch (Exception exception)
        {
            outcome = new ProjectPropertiesOutcome.Failed(exception.Message);
        }
        output.Write(new ProjectPropertiesResponse(request.RequestId, outcome));
    }

    private async Task<ProjectPropertiesOutcome> ReadProjectPropertiesAsync(ProjectPropertiesRequest request, CancellationToken cancellationToken)
    {
        // A path that is not absolute would mean something in the folder in which the host happens to run (BUILDCONFIG-025).
        if (!Path.IsPathFullyQualified(request.SolutionPath) || !Path.IsPathFullyQualified(request.ProjectPath))
        {
            return new ProjectPropertiesOutcome.Failed("The project was not read, because the path of the solution or of the project is not absolute.");
        }
        string folder = Path.GetDirectoryName(request.SolutionPath) ?? request.SolutionPath;
        if (!await MSBuildRegistration.TryRegisterAsync(folder, _diagnostics, cancellationToken).ConfigureAwait(false))
        {
            return new ProjectPropertiesOutcome.Failed(RequestedSdk.DescribeMissingForLoading(folder));
        }
        // The thread that reads the frontend's messages does not wait for MSBuild.
        await Task.Yield();
        (IReadOnlyList<EvaluatedConfiguration> configurations, IReadOnlyList<EvaluatedUsing> globalUsings) =
            ProjectPropertyReader.Read(request.ProjectPath, request.Pairs, request.Names, cancellationToken);
        IReadOnlyList<string> startupObjects = await _workspace.FindStartupObjectsAsync(request.ProjectPath, cancellationToken).ConfigureAwait(false);
        return new ProjectPropertiesOutcome.Evaluated(configurations, startupObjects, globalUsings);
    }

    private async Task<EvaluationCompletion> EvaluateAsync(EvaluateProjectsRequest request, CancellationToken cancellationToken)
    {
        if (cancellationToken.IsCancellationRequested)
        {
            return new EvaluationCompletion.Cancelled();
        }
        // A path that is not absolute would mean something in the folder in which the host happens to run (BUILDCONFIG-025).
        if (!request.ProjectPaths.Prepend(request.SolutionPath).All(Path.IsPathFullyQualified))
        {
            return new EvaluationCompletion.Failed("The projects were not read, because the path of the solution or of a project is not absolute.");
        }
        string folder = Path.GetDirectoryName(request.SolutionPath) ?? request.SolutionPath;
        try
        {
            if (!await MSBuildRegistration.TryRegisterAsync(folder, _diagnostics, cancellationToken).ConfigureAwait(false))
            {
                return new EvaluationCompletion.Failed(RequestedSdk.DescribeMissingForLoading(folder));
            }
            await ProjectEvaluator.EvaluateAsync(
                    request.SolutionPath,
                    request.ProjectPaths,
                    (projectPath, outcome) => output.Write(new ProjectEvaluatedNotification(request.RequestId, projectPath, outcome)),
                    request.Configuration,
                    request.Platform,
                    cancellationToken)
                .ConfigureAwait(false);
            return new EvaluationCompletion.Completed();
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            return new EvaluationCompletion.Cancelled();
        }
    }
}
