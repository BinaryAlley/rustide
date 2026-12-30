using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Threading.Channels;
using System.Xml.Linq;
using Microsoft.Build.Evaluation;
using Microsoft.Build.Exceptions;
using Microsoft.Build.Execution;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Building;

/// <summary>
/// Builds one solution with the MSBuild of the .NET SDK that its folder selects: restores its packages, then builds each
/// project once the ones it needs are built. All of it runs in processes of MSBuild's own, so that no task can disturb this
/// one, hold a file open in it or keep it from answering. The request can also ask for one half of it: the packages alone, or
/// the build with the packages that are there. And it can ask to clean the projects, before they are built or instead, to make
/// packages of them, and to do all that with some projects only.
/// </summary>
/// <param name="request">What to build.</param>
/// <param name="reporter">Who tells the frontend.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class SolutionBuild(BuildSolutionRequest request, BuildReporter reporter, TextWriter diagnostics)
{
    // What has not ended so long after a cancellation is ended by force.
    private static readonly TimeSpan CancellationLimit = TimeSpan.FromSeconds(5);

    // How long MSBuild gets to notice that its processes are gone. After that, the build is over without it.
    private static readonly TimeSpan ForcedEndLimit = TimeSpan.FromSeconds(2);

    // Holds the project that restores the packages. The processes that build may keep it open until they have ended.
    private DirectoryInfo? _restoreFolder;

    // Holds the MSBuild file that keeps the projects from building those that are unloaded, when they need any.
    private DirectoryInfo? _targetsFolder;

    /// <summary>Builds the solution and sends the response. No program the build started runs after that.</summary>
    /// <param name="cancellationToken">Ends the build.</param>
    /// <returns>A task that ends once the response was sent.</returns>
    public async Task RunAsync(CancellationToken cancellationToken)
    {
        bool isCancelled = false;
        if (request.Restore == RestoreChoice.Only)
        {
            LowerPriority();
        }
        try
        {
            StartedPrograms programs = StartedPrograms.Track();
            try
            {
                Task<bool> build = Task.Run(() => BuildAsync(cancellationToken), CancellationToken.None);
                isCancelled = !await EndInTimeAsync(build, programs, cancellationToken).ConfigureAwait(false);
            }
            finally
            {
                // The compiler keeps a program running for the next compilation, and a tool may have left something behind.
                End(programs);
                Delete(_restoreFolder);
                Delete(_targetsFolder);
            }
        }
        catch (Exception exception)
        {
            diagnostics.WriteLine($"The build ended unexpectedly: {exception}");
            reporter.AddError(null, exception.Message);
        }
        reporter.Respond(isCancelled);
    }

    // Nobody waits for a restore by itself, so the computer belongs to what the user does (RESTORE-002). What this process
    // starts gets the same priority.
    private void LowerPriority()
    {
        try
        {
            using Process current = Process.GetCurrentProcess();
            current.PriorityClass = ProcessPriorityClass.BelowNormal;
        }
        catch (Win32Exception exception)
        {
            diagnostics.WriteLine($"The restore runs at the usual priority: {exception.Message}");
        }
    }

    // Waits for the build, but not for long once it was cancelled. Returns whether everything has ended by itself.
    private async Task<bool> EndInTimeAsync(Task<bool> build, StartedPrograms programs, CancellationToken cancellationToken)
    {
        try
        {
            return await build.WaitAsync(cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            await Task.WhenAny(build, Task.Delay(CancellationLimit, CancellationToken.None)).ConfigureAwait(false);
            if (!build.IsCompleted)
            {
                diagnostics.WriteLine("The cancelled build did not end by itself, so its programs are ended by force.");
                End(programs);
                await Task.WhenAny(build, Task.Delay(ForcedEndLimit, CancellationToken.None)).ConfigureAwait(false);
            }
            return build.IsCompletedSuccessfully && build.Result;
        }
    }

    private void End(StartedPrograms programs)
    {
        try
        {
            programs.EndAll();
        }
        catch (Win32Exception exception)
        {
            diagnostics.WriteLine($"Some programs of the build may still run: {exception.Message}");
        }
    }

    // Returns whether everything that could be built has ended, so false when the build was cancelled before.
    private async Task<bool> BuildAsync(CancellationToken cancellationToken)
    {
        if (cancellationToken.IsCancellationRequested)
        {
            return false;
        }
        string solutionFolder = Path.GetDirectoryName(request.SolutionPath) ?? request.SolutionPath;
        if (!await MSBuildRegistration.TryRegisterAsync(solutionFolder, diagnostics, cancellationToken).ConfigureAwait(false))
        {
            reporter.AddError(null, RequestedSdk.DescribeMissing(solutionFolder));
            return true;
        }
        // The .NET command line names its own program here, which some tasks start again.
        if (Environment.GetEnvironmentVariable("DOTNET_HOST_PATH") is null && Path.GetFileNameWithoutExtension(Environment.ProcessPath) == "dotnet")
        {
            Environment.SetEnvironmentVariable("DOTNET_HOST_PATH", Environment.ProcessPath);
        }
        return await BuildWithMSBuildAsync(cancellationToken).ConfigureAwait(false);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private async Task<bool> BuildWithMSBuildAsync(CancellationToken cancellationToken)
    {
        BuildPlan plan;
        bool isRestoreOnly = request.Restore == RestoreChoice.Only;
        try
        {
            plan = request.ProjectPaths is { } projectPaths
                ? BuildPlan.ReadForProjects(request, projectPaths, cancellationToken)
                : isRestoreOnly
                    ? BuildPlan.ReadForRestoring(request.SolutionPath, request.Configuration, request.Platform, cancellationToken, request.UnloadedProjectPaths)
                    : BuildPlan.Read(request.SolutionPath, request.Configuration, request.Platform, cancellationToken, request.UnloadedProjectPaths);
        }
        catch (OperationCanceledException)
        {
            return false;
        }
        catch (InvalidProjectFileException exception)
        {
            string place = exception.LineNumber > 0 ? $"{exception.ProjectFile}({exception.LineNumber})" : exception.ProjectFile;
            reporter.AddDiagnostic(null, $"{place}: error {exception.ErrorCode}: {exception.BaseMessage}", new BuildDiagnostic(
                BuildSeverity.Error, exception.ErrorCode, exception.BaseMessage, null, exception.ProjectFile, exception.LineNumber > 0 ? (uint)exception.LineNumber : null, null, null, null, null, null));
            return true;
        }
        catch (InvalidDataException exception)
        {
            reporter.AddError(null, exception.Message);
            return true;
        }
        if (!isRestoreOnly && plan.NeededUnloadedProjects.Count > 0)
        {
            _targetsFolder = Directory.CreateTempSubdirectory("rustide-build-");
            plan.ImportEverywhere(UnloadedReferences.WriteTargets(_targetsFolder.FullName, plan.NeededUnloadedProjects, plan.OwnTargets));
        }
        reporter.Start(plan.Configuration, plan.Platform, isRestoreOnly ? 0 : plan.Projects.Count + plan.ProjectsLeftOut.Count);

        using BuildManager manager = new("Rustide");
        BuildLogger logger = new(reporter);
        manager.BeginBuild(new BuildParameters
        {
            MaxNodeCount = (int)Math.Min(request.MaximumParallelProjectCount, (uint)Environment.ProcessorCount),
            DisableInProcNode = true,
            EnableNodeReuse = false,
            ForwardingLoggers = [logger.ToForwardingLoggerRecord()],
        });
        try
        {
            BuildOrder order = new(plan.Needs);
            // Deleting files needs no packages.
            if (request.Restore != RestoreChoice.LeaveOut && (isRestoreOnly || request.Task != BuildTask.Clean))
            {
                await RestoreAsync(manager, plan, order, cancellationToken).ConfigureAwait(false);
            }
            if (isRestoreOnly)
            {
                ReportLeftOut(plan, order);
                return true;
            }
            if (request.Task == BuildTask.Clean)
            {
                await CleanProjectsAsync(manager, logger, plan, cancellationToken).ConfigureAwait(false);
            }
            else
            {
                HashSet<int> notCleaned = request.Task == BuildTask.Rebuild ? await CleanBeforeBuildAsync(manager, plan, cancellationToken).ConfigureAwait(false) : [];
                await BuildProjectsAsync(manager, logger, plan, order, notCleaned, cancellationToken).ConfigureAwait(false);
            }
        }
        catch (Exception exception)
        {
            // Without this, EndBuild would wait until everything that runs has ended by itself. It is called here and not by the
            // token, because what waits with the same token may get here first.
            manager.CancelAllSubmissions();
            if (!cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            // MSBuild refuses in several ways to go on with a build that was cancelled.
            if (exception is not (OperationCanceledException or BuildAbortedException))
            {
                diagnostics.WriteLine($"The cancelled build ended with: {exception}");
            }
            return false;
        }
        finally
        {
            manager.EndBuild();
        }
        foreach (PlannedProject project in plan.ProjectsLeftOut)
        {
            reporter.SkipProject(project, new SkipReason.NotInConfiguration());
        }
        return true;
    }

    /// <summary>
    /// Restores the packages of all projects at once, as the .NET command line does before it builds. A project that cannot be
    /// read, or that is in a circle, would end the restore of all the others, so those and the ones that need them are left
    /// out; they fail or are skipped later anyway. So does a project whose packages could not be restored. When nothing is built
    /// later, it is said here that they were left out.
    /// </summary>
    private async Task RestoreAsync(BuildManager manager, BuildPlan plan, BuildOrder order, CancellationToken cancellationToken)
    {
        bool[] isHopeless = FindHopeless(plan, order);
        XElement[] projects = [.. plan.Projects.Where((_, position) => !isHopeless[position])
            .Select(project => new XElement("RestoreGraphProjectInputItems", new XAttribute("Include", ProjectCollection.Escape(project.Path))))];
        if (projects.Length == 0)
        {
            return;
        }
        using ProjectCollection collection = new();
        string targets = Path.Combine(collection.GetToolset(collection.DefaultToolsVersion).ToolsPath, "NuGet.targets");
        // The list is in a project file instead of a property, since every project would get the property.
        _restoreFolder = Directory.CreateTempSubdirectory("rustide-restore-");
        string path = Path.Combine(_restoreFolder.FullName, "Restore.proj");
        new XElement("Project", new XElement("ItemGroup", projects), new XElement("Import", new XAttribute("Project", ProjectCollection.Escape(targets)))).Save(path);
        Dictionary<string, string> properties = plan.GlobalPropertiesForRestore();
        // Restoring writes files that projects import, so MSBuild must not take a project read now for the one to build.
        properties["MSBuildRestoreSessionId"] = Guid.NewGuid().ToString("D");
        properties["MSBuildIsRestoring"] = "true";
        const BuildRequestDataFlags Flags = BuildRequestDataFlags.ClearCachesAfterBuild | BuildRequestDataFlags.SkipNonexistentTargets
            | BuildRequestDataFlags.IgnoreMissingEmptyAndInvalidImports;
        BuildSubmission submission = manager.PendBuildRequest(new BuildRequestData(path, properties!, null, ["Restore"], null, Flags));
        TaskCompletionSource<BuildResult> ended = new(TaskCreationOptions.RunContinuationsAsynchronously);
        DateTime startTime = DateTime.UtcNow;
        submission.ExecuteAsync(completed => ended.SetResult(completed.BuildResult!), null);
        BuildResult result = await ended.Task.WaitAsync(cancellationToken).ConfigureAwait(false);
        if (result.OverallResult == BuildResultCode.Success)
        {
            cancellationToken.ThrowIfCancellationRequested();
            NoteRestoreTime(plan.Projects.Where((_, position) => !isHopeless[position]), startTime);
        }
        else if (!reporter.HasError)
        {
            reporter.AddError(null, result.Exception?.Message ?? "The packages could not be restored.");
        }
    }

    // The projects that no restore can include: those that cannot be read or are in a circle, and the ones that need them.
    private static bool[] FindHopeless(BuildPlan plan, BuildOrder order) =>
        order.WithDependents([.. plan.Projects.Select((project, position) => !project.IsReadable || order.IsInCircle[position])]);

    // A project that cannot be read has said why already where it is shown, and other tools may build it.
    private void ReportLeftOut(BuildPlan plan, BuildOrder order)
    {
        bool[] isHopeless = FindHopeless(plan, order);
        foreach (PlannedProject project in plan.Projects.Where((_, position) => isHopeless[position]))
        {
            if (!project.IsReadable)
            {
                reporter.AddLine(null, $"{project.Path}: no packages are restored for this project, because it cannot be read.");
                continue;
            }
            const string Reason = "The packages of this project were not restored, because it needs itself through its references, or needs a project that cannot be restored.";
            reporter.AddDiagnostic(null, $"{project.Path} : error : {Reason}", new BuildDiagnostic(
                BuildSeverity.Error, null, Reason, null, project.Path, null, null, null, null, null, null));
        }
    }

    // NuGet leaves its files as they are when a changed project needs the same packages. So the time of its own note says when
    // the last restore began: whatever changed since then counts as newer (RESTORE-003). No other file is touched, because a
    // build would take it for changed.
    private void NoteRestoreTime(IEnumerable<PlannedProject> projects, DateTime startTime)
    {
        foreach (string folder in projects.Select(project => project.RestoreFolder).OfType<string>())
        {
            string path = Path.Combine(folder, "project.nuget.cache");
            try
            {
                if (File.Exists(path))
                {
                    File.SetLastWriteTimeUtc(path, startTime);
                }
            }
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
            {
                // The packages are there; at worst they are restored again.
                diagnostics.WriteLine($"The time of {path} stays as it is: {exception.Message}");
            }
        }
    }

    // Builds the projects, each once those it needs are built. A project of notCleaned fails without being built.
    private Task BuildProjectsAsync(BuildManager manager, BuildLogger logger, BuildPlan plan, BuildOrder order, HashSet<int> notCleaned, CancellationToken cancellationToken)
    {
        RunningProject?[] running = new RunningProject?[plan.Projects.Count];
        return RunInOrderAsync(
            order,
            position =>
            {
                PlannedProject project = plan.Projects[position];
                RunningProject started = reporter.StartProject(project);
                running[position] = started;
                if (notCleaned.Contains(position))
                {
                    reporter.AddError(started, "The project was not built, because what earlier builds produced for it could not be deleted.");
                    Finish(position, started, hasSucceeded: false, null, plan, order);
                    return null;
                }
                // What was asked for by another name than building is never up to date.
                started.HasWritten |= project.IsChosen && request.Task != BuildTask.Build;
                bool isPacked = project.IsChosen && request.Task == BuildTask.Pack;
                if (isPacked && !project.IsPackable)
                {
                    WarnOfNoPackage(started);
                }
                BuildSubmission submission = manager.PendBuildRequest(ToRequestData(plan, project, order.IsInCircle[position], isPacked && project.IsPackable));
                logger.Follow(submission.SubmissionId, started);
                return submission;
            },
            (position, result) => Finish(position, running[position]!, result.OverallResult == BuildResultCode.Success, result.Exception?.Message, plan, order),
            cancellationToken);
    }

    // No package is made of a project that says so itself, and the user should not look for one (BUILD-019).
    private void WarnOfNoPackage(RunningProject running)
    {
        const string Reason = "No package was made of this project, because its property IsPackable is false.";
        reporter.AddDiagnostic(running, $"{running.Project.Path} : warning : {Reason}", new BuildDiagnostic(
            BuildSeverity.Warning, null, Reason, null, running.Project.Path, null, null, null, null, running.TargetFramework, null));
    }

    // Deletes what earlier builds produced for the projects of the plan, and does nothing else (BUILD-014).
    private Task CleanProjectsAsync(BuildManager manager, BuildLogger logger, BuildPlan plan, CancellationToken cancellationToken)
    {
        BuildOrder order = AnyOrderOf(plan.Projects.Count);
        RunningProject?[] running = new RunningProject?[plan.Projects.Count];
        return RunInOrderAsync(
            order,
            position =>
            {
                BuildSubmission submission = manager.PendBuildRequest(ToCleanRequestData(plan, plan.Projects[position]));
                RunningProject started = reporter.StartProject(plan.Projects[position]);
                started.HasWritten = true;
                running[position] = started;
                logger.Follow(submission.SubmissionId, started);
                return submission;
            },
            (position, result) => Finish(position, running[position]!, result.OverallResult == BuildResultCode.Success, result.Exception?.Message, plan, order),
            cancellationToken);
    }

    // Deletes what earlier builds produced for the chosen projects before any project is built, so that no project loses what
    // another one has just put into its folder (BUILD-013). What MSBuild says meanwhile belongs to no project. Returns the
    // positions of the projects for which that failed.
    private async Task<HashSet<int>> CleanBeforeBuildAsync(BuildManager manager, BuildPlan plan, CancellationToken cancellationToken)
    {
        int[] chosen = [.. Enumerable.Range(0, plan.Projects.Count).Where(position => plan.Projects[position].IsChosen)];
        HashSet<int> failed = [];
        await RunInOrderAsync(
            AnyOrderOf(chosen.Length),
            index => manager.PendBuildRequest(ToCleanRequestData(plan, plan.Projects[chosen[index]])),
            (index, result) =>
            {
                if (result.OverallResult != BuildResultCode.Success)
                {
                    failed.Add(chosen[index]);
                }
            },
            cancellationToken).ConfigureAwait(false);
        return failed;
    }

    // An order in which no project waits for another one.
    private static BuildOrder AnyOrderOf(int projectCount) => new([.. Enumerable.Repeat<IReadOnlyCollection<int>>([], projectCount)]);

    // Starts each project as soon as the order allows it, never more than the request allows at the same time. MSBuild's
    // own limit is not enough for that: it counts processes, and a process that waits for a project takes up another one.
    // No submission from pend means that the project has ended already.
    private async Task RunInOrderAsync(BuildOrder order, Func<int, BuildSubmission?> pend, Action<int, BuildResult> finish, CancellationToken cancellationToken)
    {
        Channel<(int Position, BuildResult Result)> ended = Channel.CreateUnbounded<(int, BuildResult)>();
        int runningCount = 0;
        while (true)
        {
            while (runningCount < request.MaximumParallelProjectCount && order.TryStart(out int position))
            {
                cancellationToken.ThrowIfCancellationRequested();
                if (pend(position) is { } submission)
                {
                    submission.ExecuteAsync(completed => ended.Writer.TryWrite((position, completed.BuildResult!)), null);
                    runningCount++;
                }
            }
            if (runningCount == 0)
            {
                return;
            }
            (int endedPosition, BuildResult result) = await ended.Reader.ReadAsync(cancellationToken).ConfigureAwait(false);
            runningCount--;
            if (result.Exception is BuildAbortedException)
            {
                cancellationToken.ThrowIfCancellationRequested();
            }
            finish(endedPosition, result);
        }
    }

    // A project is built with its default targets, as a project that references it asks for it too, so that it is built once.
    // A project in a circle has no restored packages, and would fail for that reason first; restoring it names the circle.
    // A package is made with the same properties as the build, so that nothing is built a second time for it.
    private static BuildRequestData ToRequestData(BuildPlan plan, PlannedProject project, bool isInCircle, bool isPacked) => isInCircle
        ? new BuildRequestData(project.Path, plan.GlobalPropertiesOf(project)!, null, ["Restore", "Build"], null, BuildRequestDataFlags.SkipNonexistentTargets)
        : new BuildRequestData(project.Path, plan.GlobalPropertiesOf(project)!, null, isPacked ? ["Build", "Pack"] : [], null);

    // Without the property, cleaning a project cleans those it references too, and they may be none of the chosen ones.
    private static BuildRequestData ToCleanRequestData(BuildPlan plan, PlannedProject project)
    {
        Dictionary<string, string> properties = plan.GlobalPropertiesOf(project);
        properties["BuildProjectReferences"] = "false";
        return new BuildRequestData(project.Path, properties!, null, ["Clean"], null);
    }

    private void Finish(int position, RunningProject running, bool hasSucceeded, string? failure, BuildPlan plan, BuildOrder order)
    {
        if (hasSucceeded)
        {
            reporter.FinishProject(running, hasSucceeded: true);
            order.Succeed(position);
            return;
        }
        if (!running.HasError)
        {
            reporter.AddError(running, failure ?? "The project failed, and nothing it ran said why.");
        }
        reporter.FinishProject(running, hasSucceeded: false);
        foreach (int skipped in order.Fail(position))
        {
            reporter.SkipProject(plan.Projects[skipped], new SkipReason.DependencyFailed(running.Project.Path));
        }
    }

    private void Delete(DirectoryInfo? folder)
    {
        try
        {
            folder?.Delete(recursive: true);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            diagnostics.WriteLine($"Could not delete {folder}: {exception.Message}");
        }
    }
}
