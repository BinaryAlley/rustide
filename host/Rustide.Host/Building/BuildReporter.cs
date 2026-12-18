using Rustide.Host.Protocol;

namespace Rustide.Host.Building;

/// <summary>Tells the frontend what happens in one build: it numbers the projects and counts how they end, the errors and the warnings. Any thread may use it.</summary>
/// <param name="requestId">The request the build belongs to.</param>
/// <param name="sender">Where the messages go.</param>
internal sealed class BuildReporter(ulong requestId, BuildMessageSender sender)
{
    private readonly long _startTimestamp = TimeProvider.System.GetTimestamp();
    private readonly DateTimeOffset _startTime = TimeProvider.System.GetLocalNow();
    private readonly Lock _countsLock = new();
    private uint _projectCount;
    private uint _numberedCount;
    private uint _succeededCount;
    private uint _failedCount;
    private uint _upToDateCount;
    private uint _errorCount;
    private uint _warningCount;

    /// <summary>Whether an error was reported, for a project or for the build as a whole.</summary>
    public bool HasError
    {
        get
        {
            lock (_countsLock)
            {
                return _errorCount > 0;
            }
        }
    }

    /// <summary>Reports that the build starts.</summary>
    /// <param name="configuration">The solution configuration.</param>
    /// <param name="platform">The solution platform.</param>
    /// <param name="projectCount">The number of projects the build covers.</param>
    public void Start(string configuration, string platform, int projectCount)
    {
        lock (_countsLock)
        {
            _projectCount = (uint)projectCount;
        }
        sender.Send(new BuildStartedNotification(requestId, configuration, platform, (uint)projectCount, _startTime.ToString("yyyy-MM-dd'T'HH:mm:sszzz", System.Globalization.CultureInfo.InvariantCulture)));
    }

    /// <summary>Reports that <paramref name="project"/> starts.</summary>
    /// <param name="project">The project.</param>
    /// <returns>The project while it runs, which its output and its end refer to.</returns>
    public RunningProject StartProject(PlannedProject project)
    {
        RunningProject running = new(WithNumber(project), project.TargetFramework);
        sender.Send(new ProjectBuildStartedNotification(requestId, running.Project));
        return running;
    }

    /// <summary>Reports how <paramref name="running"/> ended.</summary>
    /// <param name="running">The project.</param>
    /// <param name="hasSucceeded">Whether MSBuild built it, or found nothing to do.</param>
    public void FinishProject(RunningProject running, bool hasSucceeded)
    {
        ProjectBuildOutcome outcome;
        lock (_countsLock)
        {
            if (!hasSucceeded)
            {
                _failedCount++;
                outcome = new ProjectBuildOutcome.Failed();
            }
            else if (running.HasWritten)
            {
                _succeededCount++;
                outcome = new ProjectBuildOutcome.Succeeded();
            }
            else
            {
                _upToDateCount++;
                outcome = new ProjectBuildOutcome.UpToDate();
            }
        }
        sender.Send(new ProjectBuildFinishedNotification(requestId, running.Project, outcome, (ulong)running.Duration.TotalMilliseconds, running.IsCompiled));
    }

    /// <summary>Reports that <paramref name="project"/> is not built.</summary>
    /// <param name="project">The project.</param>
    /// <param name="reason">Why.</param>
    public void SkipProject(PlannedProject project, SkipReason reason) =>
        sender.Send(new ProjectBuildFinishedNotification(requestId, WithNumber(project), new ProjectBuildOutcome.Skipped(reason), 0, IsCompiled: false));

    /// <summary>Sends a plain line.</summary>
    /// <param name="running">The project it belongs to, or <see langword="null"/> for the whole build.</param>
    /// <param name="text">The line.</param>
    public void AddLine(RunningProject? running, string text) => sender.Send(new BuildOutput(running?.Project.Number, text, null));

    /// <summary>Sends an error, a warning or a message.</summary>
    /// <param name="running">The project it belongs to, or <see langword="null"/> for the whole build.</param>
    /// <param name="text">The text to show.</param>
    /// <param name="diagnostic">The same as data.</param>
    public void AddDiagnostic(RunningProject? running, string text, BuildDiagnostic diagnostic)
    {
        lock (_countsLock)
        {
            switch (diagnostic.Severity)
            {
                case BuildSeverity.Error:
                    _errorCount++;
                    running?.HasError = true;
                    break;
                case BuildSeverity.Warning:
                    _warningCount++;
                    break;
            }
        }
        sender.Send(new BuildOutput(running?.Project.Number, text, diagnostic));
    }

    /// <summary>Sends an error in our own words, or in those of an exception of MSBuild, that belongs to no file.</summary>
    /// <param name="running">The project it belongs to, or <see langword="null"/> for the whole build.</param>
    /// <param name="text">What is wrong.</param>
    public void AddError(RunningProject? running, string text) =>
        AddDiagnostic(running, $"error : {text}", new BuildDiagnostic(BuildSeverity.Error, null, text, null, null, null, null, null, null, running?.TargetFramework, null));

    /// <summary>
    /// Sends the response, with every project that has not ended counted as skipped, and returns once it was sent. Nothing can
    /// follow it.
    /// </summary>
    /// <param name="isCancelled">Whether the build was cancelled before everything had ended.</param>
    public void Respond(bool isCancelled)
    {
        BuildSolutionResponse response;
        lock (_countsLock)
        {
            response = new BuildSolutionResponse(
                requestId,
                isCancelled ? BuildOutcome.Cancelled : _failedCount > 0 || _errorCount > 0 ? BuildOutcome.Failed : BuildOutcome.Succeeded,
                _succeededCount,
                _failedCount,
                _upToDateCount,
                _projectCount - _succeededCount - _failedCount - _upToDateCount,
                _errorCount,
                _warningCount,
                (ulong)TimeProvider.System.GetElapsedTime(_startTimestamp).TotalMilliseconds);
        }
        sender.Send(response);
        sender.Complete();
    }

    private BuildProject WithNumber(PlannedProject project)
    {
        lock (_countsLock)
        {
            _numberedCount++;
            return new BuildProject(_numberedCount, project.Path, project.Configuration, project.Platform);
        }
    }
}
