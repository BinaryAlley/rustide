using System.ComponentModel;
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
/// one, hold a file open in it or keep it from answering.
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

    /// <summary>Builds the solution and sends the response. No program the build started runs after that.</summary>
    /// <param name="cancellationToken">Ends the build.</param>
    /// <returns>A task that ends once the response was sent.</returns>
    public async Task RunAsync(CancellationToken cancellationToken)
    {
        bool isCancelled = false;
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
                DeleteRestoreFolder();
            }
        }
        catch (Exception exception)
        {
            diagnostics.WriteLine($"The build ended unexpectedly: {exception}");
            reporter.AddError(null, exception.Message);
        }
        reporter.Respond(isCancelled);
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
        if (!MSBuildRegistration.TryRegister(solutionFolder, out string? failure))
        {
            diagnostics.WriteLine(failure);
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
        try
        {
            plan = BuildPlan.Read(request.SolutionPath, request.Configuration, request.Platform, cancellationToken);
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
        reporter.Start(plan.Configuration, plan.Platform, plan.Projects.Count + plan.ProjectsLeftOut.Count);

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
            await RestoreAsync(manager, plan, order, cancellationToken).ConfigureAwait(false);
            await BuildProjectsAsync(manager, logger, plan, order, cancellationToken).ConfigureAwait(false);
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
    /// out; they fail or are skipped later anyway. So does a project whose packages could not be restored.
    /// </summary>
    private async Task RestoreAsync(BuildManager manager, BuildPlan plan, BuildOrder order, CancellationToken cancellationToken)
    {
        bool[] isHopeless = order.WithDependents([.. plan.Projects.Select((project, position) => !project.IsReadable || order.IsInCircle[position])]);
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
        submission.ExecuteAsync(completed => ended.SetResult(completed.BuildResult!), null);
        BuildResult result = await ended.Task.WaitAsync(cancellationToken).ConfigureAwait(false);
        if (result.OverallResult != BuildResultCode.Success && !reporter.HasError)
        {
            reporter.AddError(null, result.Exception?.Message ?? "The packages could not be restored.");
        }
    }

    // Starts each project as soon as those it needs are built, never more than the request allows at the same time. MSBuild's
    // own limit is not enough for that: it counts processes, and a process that waits for a project takes up another one.
    private async Task BuildProjectsAsync(BuildManager manager, BuildLogger logger, BuildPlan plan, BuildOrder order, CancellationToken cancellationToken)
    {
        Channel<(int Position, RunningProject Running, BuildResult Result)> ended = Channel.CreateUnbounded<(int, RunningProject, BuildResult)>();
        int runningCount = 0;
        while (true)
        {
            while (runningCount < request.MaximumParallelProjectCount && order.TryStart(out int position))
            {
                cancellationToken.ThrowIfCancellationRequested();
                PlannedProject project = plan.Projects[position];
                BuildSubmission submission = manager.PendBuildRequest(ToRequestData(plan, project, order.IsInCircle[position]));
                RunningProject running = reporter.StartProject(project);
                logger.Follow(submission.SubmissionId, running);
                submission.ExecuteAsync(completed => ended.Writer.TryWrite((position, running, completed.BuildResult!)), null);
                runningCount++;
            }
            if (runningCount == 0)
            {
                return;
            }
            (int endedPosition, RunningProject endedProject, BuildResult result) = await ended.Reader.ReadAsync(cancellationToken).ConfigureAwait(false);
            runningCount--;
            if (result.Exception is BuildAbortedException)
            {
                cancellationToken.ThrowIfCancellationRequested();
            }
            Finish(endedPosition, endedProject, result, plan, order);
        }
    }

    // A project is built with its default targets, as a project that references it asks for it too, so that it is built once.
    // A project in a circle has no restored packages, and would fail for that reason first; restoring it names the circle.
    private static BuildRequestData ToRequestData(BuildPlan plan, PlannedProject project, bool isInCircle) => isInCircle
        ? new BuildRequestData(project.Path, plan.GlobalPropertiesOf(project)!, null, ["Restore", "Build"], null, BuildRequestDataFlags.SkipNonexistentTargets)
        : new BuildRequestData(project.Path, plan.GlobalPropertiesOf(project)!, null, [], null);

    private void Finish(int position, RunningProject running, BuildResult result, BuildPlan plan, BuildOrder order)
    {
        if (result.OverallResult == BuildResultCode.Success)
        {
            reporter.FinishProject(running, hasSucceeded: true);
            order.Succeed(position);
            return;
        }
        if (!running.HasError)
        {
            reporter.AddError(running, result.Exception?.Message ?? "The project failed, and nothing it ran said why.");
        }
        reporter.FinishProject(running, hasSucceeded: false);
        foreach (int skipped in order.Fail(position))
        {
            reporter.SkipProject(plan.Projects[skipped], new SkipReason.DependencyFailed(running.Project.Path));
        }
    }

    private void DeleteRestoreFolder()
    {
        try
        {
            _restoreFolder?.Delete(recursive: true);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            diagnostics.WriteLine($"Could not delete {_restoreFolder}: {exception.Message}");
        }
    }
}
