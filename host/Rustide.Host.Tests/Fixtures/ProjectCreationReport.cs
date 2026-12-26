using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Everything the host said about one request to create a project, in the order it said it.</summary>
/// <param name="messages">The messages, from the first to the response.</param>
internal sealed class ProjectCreationReport(IReadOnlyList<IMessageFromHost> messages)
{
    public CreateProjectOutcome Outcome => Assert.IsType<CreateProjectResponse>(messages[^1]).Outcome;

    public CreateProjectOutcome.Created Created => Assert.IsType<CreateProjectOutcome.Created>(Outcome);

    /// <summary>Why the request was refused; fails when it was not, or when the host planned something before.</summary>
    public CreationRefusal Refusal
    {
        get
        {
            Assert.Null(PlanOrNull);
            return Assert.IsType<CreateProjectOutcome.Refused>(Outcome).Reason;
        }
    }

    /// <summary>The plan, or <see langword="null"/> when there was none; fails when there was more than one.</summary>
    public ProjectCreationPlannedNotification? PlanOrNull => messages.OfType<ProjectCreationPlannedNotification>().SingleOrDefault();

    public ProjectCreationPlannedNotification Plan
    {
        get
        {
            Assert.NotNull(PlanOrNull);
            return PlanOrNull;
        }
    }
}
