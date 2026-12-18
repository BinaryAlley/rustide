using System.Collections.Frozen;
using Microsoft.Build.Framework;

namespace Rustide.Host.WorkerLogging;

/// <summary>
/// Decides, in each worker process of MSBuild, what the host gets to know: errors, warnings, messages of high importance, and
/// the tasks that show that a project had something to do. The rest, most of it by far, never leaves the process. The order
/// stays, and nothing is held back for longer than <see cref="Delay"/>.
/// </summary>
public sealed class WorkerLogger : IForwardingLogger, IDisposable
{
    /// <summary>The names of the tasks that compile a project's code.</summary>
    internal static readonly FrozenSet<string> Compilers = FrozenSet.Create(StringComparer.Ordinal, "Csc", "Vbc", "Fsc");

    // MSBuild's own tasks that change files, and say so with a message of at least normal importance each time they do.
    private static readonly FrozenSet<string> TasksThatSayWhenTheyWrite = FrozenSet.Create(StringComparer.Ordinal, "Copy", "MakeDir", "Delete", "RemoveDir", "Touch");

    private const int MaximumJoinedLineCount = 1_000;

    private const int MaximumJoinedLength = 1 << 18;

    private static readonly TimeSpan Delay = TimeSpan.FromMilliseconds(20);

    // The worker process loads MSBuild from the folder of the .NET SDK.
    private static readonly string SdkFolder = Path.GetDirectoryName(typeof(ILogger).Assembly.Location) + Path.DirectorySeparatorChar;

    // MSBuild reports from one thread at a time, but the timer has its own.
    private readonly Lock _gate = new();
    private readonly Dictionary<int, ProjectContext> _contexts = [];
    private readonly List<string> _lines = [];
    private readonly Timer _timer;
    private BuildEventContext? _linesContext;
    private int _linesLength;

    /// <summary>Creates the logger, as MSBuild does in each worker process.</summary>
    public WorkerLogger()
    {
        _timer = new Timer(_ =>
        {
            lock (_gate)
            {
                ForwardLines();
            }
        });
    }

    /// <inheritdoc/>
    public IEventRedirector? BuildEventRedirector { get; set; }

    /// <inheritdoc/>
    public int NodeId { get; set; }

    /// <inheritdoc/>
    public LoggerVerbosity Verbosity { get; set; }

    /// <inheritdoc/>
    public string? Parameters { get; set; }

    /// <inheritdoc/>
    public void Initialize(IEventSource eventSource, int nodeCount) => Initialize(eventSource);

    /// <inheritdoc/>
    public void Initialize(IEventSource eventSource)
    {
        eventSource.ErrorRaised += (_, error) => ForwardWithContext(error);
        eventSource.WarningRaised += (_, warning) => ForwardWithContext(warning);
        eventSource.MessageRaised += (_, message) => HandleMessage(message);
        eventSource.ProjectStarted += (_, started) => HandleProjectStarted(started);
        eventSource.ProjectFinished += (_, finished) => HandleProjectFinished(finished);
        eventSource.TaskStarted += (_, started) => HandleTaskStarted(started);
    }

    /// <inheritdoc/>
    public void Shutdown()
    {
        lock (_gate)
        {
            ForwardLines();
        }
        Dispose();
    }

    /// <inheritdoc/>
    public void Dispose() => _timer.Dispose();

    private void HandleMessage(BuildMessageEventArgs message)
    {
        if (message.Importance > MessageImportance.Normal || message is TaskCommandLineEventArgs)
        {
            return;
        }
        lock (_gate)
        {
            if (ContextOf(message) is { HasWritten: false, WritingTask: { } writingTask } context)
            {
                context.HasWritten = true;
                Forward(writingTask);
            }
        }
        if (message.Importance != MessageImportance.High)
        {
            return;
        }
        if (string.IsNullOrWhiteSpace(message.Code))
        {
            AddLine(message.Message ?? "", message.BuildEventContext);
        }
        else
        {
            ForwardWithContext(message);
        }
    }

    private void HandleProjectStarted(ProjectStartedEventArgs started)
    {
        if (started.BuildEventContext is { } key)
        {
            lock (_gate)
            {
                _contexts[key.ProjectContextId] = new ProjectContext(started);
            }
        }
    }

    private void HandleProjectFinished(ProjectFinishedEventArgs finished)
    {
        lock (_gate)
        {
            // MSBuild reports the project's end to the host right after this, and its lines come before that.
            ForwardLines();
            if (finished.BuildEventContext is { } key && _contexts.Remove(key.ProjectContextId, out ProjectContext? context) && context.IsForwarded)
            {
                Forward(finished);
            }
        }
    }

    // Only the first task that counts is forwarded, and the first compiler.
    private void HandleTaskStarted(TaskStartedEventArgs started)
    {
        lock (_gate)
        {
            if (ContextOf(started) is not { } context)
            {
                return;
            }
            bool saysWhenItWrites = TasksThatSayWhenTheyWrite.Contains(started.TaskName);
            bool isCompiler = Compilers.Contains(started.TaskName);
            context.WritingTask = saysWhenItWrites ? started : null;
            if (saysWhenItWrites || QuietTasks.Contains(started.TaskName, started.TaskFile, SdkFolder) || (isCompiler ? context.IsCompiled : context.HasWritten))
            {
                return;
            }
            context.HasWritten = true;
            context.IsCompiled |= isCompiler;
            Forward(started);
        }
    }

    private ProjectContext? ContextOf(BuildEventArgs reported) =>
        reported.BuildEventContext is { } key && _contexts.TryGetValue(key.ProjectContextId, out ProjectContext? context) ? context : null;

    private void AddLine(string line, BuildEventContext? context)
    {
        lock (_gate)
        {
            if (_lines.Count > 0 && _linesContext?.SubmissionId != context?.SubmissionId)
            {
                ForwardLines();
            }
            _linesContext = context;
            _lines.Add(line);
            _linesLength += line.Length;
            if (_lines.Count >= MaximumJoinedLineCount || _linesLength >= MaximumJoinedLength)
            {
                ForwardLines();
            }
            else if (_lines.Count == 1)
            {
                _timer.Change(Delay, Timeout.InfiniteTimeSpan);
            }
        }
    }

    private void ForwardLines()
    {
        if (_lines.Count == 0)
        {
            return;
        }
        BuildMessageEventArgs joined = PlainLines.Join(_lines, _linesContext);
        _lines.Clear();
        _linesLength = 0;
        BuildEventRedirector?.ForwardEvent(joined);
    }

    // The host learns of a project's target framework from its start, which it only needs for what is sent here.
    private void ForwardWithContext(BuildEventArgs reported)
    {
        lock (_gate)
        {
            if (ContextOf(reported) is { IsForwarded: false } context)
            {
                context.IsForwarded = true;
                Forward(context.Started);
            }
            Forward(reported);
        }
    }

    private void Forward(BuildEventArgs reported)
    {
        ForwardLines();
        BuildEventRedirector?.ForwardEvent(reported);
    }

    // One project file while this process builds it with one set of global properties.
    private sealed class ProjectContext(ProjectStartedEventArgs started)
    {
        public ProjectStartedEventArgs Started => started;

        public bool IsForwarded { get; set; }

        public bool HasWritten { get; set; }

        public bool IsCompiled { get; set; }

        // The task that runs, when it is one that says when it writes.
        public TaskStartedEventArgs? WritingTask { get; set; }
    }
}
