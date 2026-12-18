using System.Collections.Concurrent;
using Microsoft.Build.Framework;
using Microsoft.Build.Logging;
using Rustide.Host.Protocol;
using Rustide.Host.WorkerLogging;

namespace Rustide.Host.Building;

/// <summary>
/// Turns what <see cref="WorkerLogger"/> forwards from MSBuild's worker processes into output and diagnostics of
/// the projects. MSBuild calls it from one thread at a time.
/// </summary>
/// <param name="reporter">Who tells the frontend.</param>
internal sealed class BuildLogger(BuildReporter reporter) : ILogger
{
    private readonly ConcurrentDictionary<int, RunningProject> _projectsBySubmission = new();
    private readonly Dictionary<(int Node, int Context), string?> _targetFrameworks = [];

    /// <inheritdoc/>
    public LoggerVerbosity Verbosity { get; set; } = LoggerVerbosity.Minimal;

    /// <inheritdoc/>
    public string? Parameters { get; set; }

    /// <summary>Returns what MSBuild needs to connect this logger with the processes that build.</summary>
    /// <returns>The record for <c>BuildParameters.ForwardingLoggers</c>.</returns>
    public ForwardingLoggerRecord ToForwardingLoggerRecord() => new(
        this,
        new LoggerDescription(typeof(WorkerLogger).FullName, null, typeof(WorkerLogger).Assembly.Location, null, Verbosity));

    /// <summary>Attributes what the submission reports from now on to <paramref name="project"/>. Other submissions belong to no project.</summary>
    /// <param name="submissionId">MSBuild's number of the submission.</param>
    /// <param name="project">The project it builds.</param>
    public void Follow(int submissionId, RunningProject project) => _projectsBySubmission[submissionId] = project;

    /// <inheritdoc/>
    public void Initialize(IEventSource eventSource)
    {
        eventSource.ErrorRaised += (_, error) => AddDiagnostic(
            error, BuildSeverity.Error, error.Subcategory, error.Code, error.File, error.LineNumber, error.ColumnNumber, error.EndLineNumber, error.EndColumnNumber, error.ProjectFile, error.HelpLink);
        eventSource.WarningRaised += (_, warning) => AddDiagnostic(
            warning, BuildSeverity.Warning, warning.Subcategory, warning.Code, warning.File, warning.LineNumber, warning.ColumnNumber, warning.EndLineNumber, warning.EndColumnNumber, warning.ProjectFile, warning.HelpLink);
        eventSource.MessageRaised += (_, message) => AddMessage(message);
        eventSource.ProjectStarted += (_, started) => RememberTargetFramework(started);
        eventSource.ProjectFinished += (_, finished) => _targetFrameworks.Remove(KeyOf(finished));
        eventSource.TaskStarted += (_, started) => MarkAsBuilt(started);
    }

    /// <inheritdoc/>
    public void Shutdown()
    {
    }

    private static (int Node, int Context) KeyOf(BuildEventArgs reported) =>
        reported.BuildEventContext is { } context ? (context.NodeId, context.ProjectContextId) : default;

    private static string? ValueOrNull(string? value) => string.IsNullOrWhiteSpace(value) ? null : value;

    private static uint? NumberOrNull(int value) => value > 0 ? (uint)value : null;

    private RunningProject? ProjectOf(BuildEventArgs reported) =>
        reported.BuildEventContext is { } context && _projectsBySubmission.TryGetValue(context.SubmissionId, out RunningProject? project) ? project : null;

    private void RememberTargetFramework(ProjectStartedEventArgs started)
    {
        string? targetFramework = null;
        started.GlobalProperties?.TryGetValue("TargetFramework", out targetFramework);
        _targetFrameworks[KeyOf(started)] = ValueOrNull(targetFramework);
    }

    private void MarkAsBuilt(TaskStartedEventArgs started)
    {
        if (ProjectOf(started) is not { } project)
        {
            return;
        }
        project.HasWritten = true;
        project.IsCompiled |= WorkerLogger.Compilers.Contains(started.TaskName);
    }

    private void AddMessage(BuildMessageEventArgs message)
    {
        if (PlainLines.Split(message) is not { } lines)
        {
            AddDiagnostic(
                message, BuildSeverity.Message, message.Subcategory, message.Code, message.File, message.LineNumber, message.ColumnNumber, message.EndLineNumber, message.EndColumnNumber, message.ProjectFile, null);
            return;
        }
        RunningProject? project = ProjectOf(message);
        foreach (string line in lines)
        {
            reporter.AddLine(project, line);
        }
    }

    private void AddDiagnostic(
        BuildEventArgs reported,
        string severity,
        string? subcategory,
        string? code,
        string? origin,
        int line,
        int column,
        int endLine,
        int endColumn,
        string? projectFile,
        string? helpAddress)
    {
        RunningProject? project = ProjectOf(reported);
        string text = reported.Message ?? "";
        string? file = FileOf(ValueOrNull(origin), line, projectFile);
        string place = (file ?? ValueOrNull(origin)) is { } named ? $"{named}{FormatPlace(line, column, endLine, endColumn)}: " : "";
        string kind = string.Join(' ', new[] { ValueOrNull(subcategory), severity, ValueOrNull(code) }.Where(word => word is not null));
        _targetFrameworks.TryGetValue(KeyOf(reported), out string? targetFramework);
        reporter.AddDiagnostic(project, $"{place}{kind}: {text}", new BuildDiagnostic(
            severity,
            ValueOrNull(code),
            text,
            ValueOrNull(reported.SenderName),
            file,
            file is null ? null : NumberOrNull(line),
            file is null ? null : NumberOrNull(column),
            file is null ? null : NumberOrNull(endLine),
            file is null ? null : NumberOrNull(endColumn),
            targetFramework ?? project?.TargetFramework,
            ValueOrNull(helpAddress)));
    }

    // MSBuild calls the place an error comes from its file, also when it is a program such as "CSC". A path without a folder
    // is relative to the project.
    private static string? FileOf(string? origin, int line, string? projectFile)
    {
        try
        {
            if (origin is null || Path.IsPathFullyQualified(origin))
            {
                return origin;
            }
            if (Path.GetDirectoryName(ValueOrNull(projectFile)) is not { Length: > 0 } folder)
            {
                return null;
            }
            string path = Path.GetFullPath(Path.Combine(folder, origin));
            return line > 0 || File.Exists(path) ? path : null;
        }
        catch (ArgumentException)
        {
            return null;
        }
    }

    // As in the message format that MSBuild documents: (line), (line-line), (line,column), (line,column-column) or
    // (line,column,line,column).
    private static string FormatPlace(int line, int column, int endLine, int endColumn) => (line, column, endLine, endColumn) switch
    {
        ( <= 0, _, _, _) => "",
        (_, <= 0, <= 0, _) => $"({line})",
        (_, <= 0, _, _) => $"({line}-{endLine})",
        (_, _, <= 0, <= 0) => $"({line},{column})",
        (_, _, <= 0, _) => $"({line},{column}-{endColumn})",
        (_, _, _, <= 0) => $"({line},{column})",
        _ => $"({line},{column},{endLine},{endColumn})",
    };
}
