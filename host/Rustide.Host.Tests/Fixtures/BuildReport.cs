using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Everything the host said about one build, in the order it said it.</summary>
/// <param name="messages">The messages, from the build's first to its response.</param>
internal sealed class BuildReport(IReadOnlyList<IMessageFromHost> messages)
{
    public IReadOnlyList<IMessageFromHost> Messages { get; } = messages;

    public BuildSolutionResponse Response => Assert.IsType<BuildSolutionResponse>(Messages[^1]);

    public BuildStartedNotification Started => Assert.Single(Messages.OfType<BuildStartedNotification>());

    public IReadOnlyList<ProjectBuildFinishedNotification> Finished => [.. Messages.OfType<ProjectBuildFinishedNotification>()];

    public IReadOnlyList<BuildOutput> Outputs => [.. Messages.OfType<BuildOutputNotification>().SelectMany(batch => batch.Outputs)];

    /// <summary>The outputs that belong to a project, so not those of restoring packages.</summary>
    public IReadOnlyList<BuildOutput> ProjectOutputs => [.. Outputs.Where(output => output.ProjectNumber is not null)];

    /// <summary>The outputs that report an error, a warning or a message.</summary>
    public IReadOnlyList<(BuildOutput Output, BuildDiagnostic Diagnostic)> Diagnostics =>
        [.. Outputs.Where(output => output.Diagnostic is not null).Select(output => (output, output.Diagnostic!))];

    /// <summary>Returns how the project whose file is called <paramref name="fileName"/> ended.</summary>
    public ProjectBuildFinishedNotification FinishedOf(string fileName) =>
        Assert.Single(Finished, notification => Path.GetFileName(notification.Project.Path) == fileName);

    /// <summary>Returns the position among the messages of the first one for which <paramref name="isWanted"/> holds.</summary>
    public int PositionOf(Func<IMessageFromHost, bool> isWanted)
    {
        int position = Messages.TakeWhile(message => !isWanted(message)).Count();
        Assert.True(position < Messages.Count, "the host never sent the message looked for");
        return position;
    }
}
