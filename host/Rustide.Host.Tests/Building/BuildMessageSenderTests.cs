using System.Text.Json;
using Rustide.Host.Building;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Building;

/// <summary>Tests for <see cref="BuildMessageSender"/>: the order, the size and the pace of what a build sends.</summary>
public sealed class BuildMessageSenderTests
{
    private const ulong RequestId = 7;

    private static readonly BuildProject Project = new(1, "a", null, null);

    private static readonly BuildDiagnostic Warning = new("warning", "A1", "a", null, null, null, null, null, null, null, null);

    [Fact]
    public void Send_WhenOutputAndMessagesAlternate_ShouldKeepTheirOrder()
    {
        // Arrange
        HostOutput output = new();
        BuildMessageSender sender = new(output.Writer, RequestId, 10);

        // Act
        sender.Send(new ProjectBuildStartedNotification(RequestId, Project));
        sender.Send(Line("first"));
        sender.Send(Line("second"));
        sender.Send(new ProjectBuildStartedNotification(RequestId, Project));
        sender.Send(Line("third"));
        sender.Complete();

        // Assert
        Assert.Equal(["projectBuildStartedNotification", "buildOutputNotification", "projectBuildStartedNotification", "buildOutputNotification"], output.MessageTypes);
        Assert.Equal(["first", "second", "third"], OutputsOf(output).Select(each => each.Text));
    }

    [Fact]
    public void Send_WhenMuchOutputComes_ShouldLimitEachBatch()
    {
        // Arrange
        HostOutput output = new();
        BuildMessageSender sender = new(output.Writer, RequestId, uint.MaxValue);
        string longText = new('x', 600_000);

        // Act
        for (int line = 0; line < 2_500; line++)
        {
            sender.Send(Line("short"));
        }
        for (int line = 0; line < 4; line++)
        {
            sender.Send(Line(longText));
        }
        sender.Complete();

        // Assert
        IReadOnlyList<BuildOutputNotification> batches = BatchesOf(output);
        Assert.Equal(2_504, batches.Sum(batch => batch.Outputs.Count));
        Assert.All(batches, batch => Assert.InRange(batch.Outputs.Count, 1, BuildMessageSender.MaximumBatchOutputCount));
        Assert.All(batches, batch => Assert.InRange(batch.Outputs.Count(each => each.Text.Length == longText.Length), 0, 1));
    }

    [Fact]
    public async Task Send_WhenNobodyTakesTheOutput_ShouldLeaveOutOnlyPlainLinesAndCountThem()
    {
        // Arrange
        const int LineCount = 3 * BuildMessageSender.MaximumWaitingOutputCount;
        HostOutput output = new();
        BuildMessageSender sender = new(output.Writer, RequestId, 1);

        // Act
        for (int line = 0; line < LineCount; line++)
        {
            sender.Send(Line("line"));
            if (line % 10_000 == 0)
            {
                sender.Send(new BuildOutput(1, "warning A1: a", Warning));
            }
        }
        await CompleteWhileTakingAsync(sender);

        // Assert
        IReadOnlyList<BuildOutput> sent = OutputsOf(output);
        ulong omitted = BatchesOf(output).Aggregate(0UL, (sum, batch) => sum + batch.OmittedOutputCount);
        Assert.True(omitted > 0, "there is no room for all lines");
        Assert.Equal(LineCount, sent.Count(each => each.Diagnostic is null) + (int)omitted);
        Assert.Equal(LineCount / 10_000, sent.Count(each => each.Diagnostic is not null));
    }

    [Fact]
    public void Complete_WhenTheSenderIsAbandoned_ShouldReturnWithoutWaitingForTheFrontend()
    {
        // Arrange
        HostOutput output = new();
        BuildMessageSender sender = new(output.Writer, RequestId, 1);
        sender.Send(Line("sent at most"));
        sender.Send(new ProjectBuildStartedNotification(RequestId, Project));
        sender.Send(Line("never taken"));

        // Act
        sender.Abandon();
        sender.Complete();

        // Assert
        Assert.DoesNotContain(OutputsOf(output), each => each.Text == "never taken");
    }

    [Fact]
    public void Send_WhenTheSenderIsComplete_ShouldDoNothing()
    {
        // Arrange
        HostOutput output = new();
        BuildMessageSender sender = new(output.Writer, RequestId, 1);
        sender.Complete();

        // Act
        sender.Send(Line("late"));
        sender.Send(new ProjectBuildStartedNotification(RequestId, Project));
        sender.Complete();

        // Assert
        Assert.Empty(output.Lines);
    }

    /// <summary>Covers NUGET-063: whoever cancels a change does not wait for a frontend that takes nothing, and nothing follows the answer.</summary>
    [Fact]
    public void CutShort_WhenOutputWaits_ShouldSendTheLastMessageInItsPlace()
    {
        // Arrange
        HostOutput output = new();
        BuildMessageSender sender = new(output.Writer, RequestId, 1);
        for (int line = 0; line < 3 * BuildMessageSender.MaximumBatchOutputCount; line++)
        {
            sender.Send(Line("line"));
        }

        // Act
        bool isSent = sender.CutShort(new ProjectBuildStartedNotification(RequestId, Project));
        sender.Send(Line("late"));
        sender.Complete();

        // Assert
        Assert.True(isSent);
        Assert.InRange(BatchesOf(output).Count, 0, 1);
        Assert.Equal("projectBuildStartedNotification", HostOutput.ParseEnvelope(output.Lines[^1]).Type);
        Assert.DoesNotContain(OutputsOf(output), each => each.Text == "late");
    }

    /// <summary>Covers NUGET-063: then the answer is on its way already.</summary>
    [Fact]
    public void CutShort_WhenEverythingWasSent_ShouldSendNothing()
    {
        // Arrange
        HostOutput output = new();
        BuildMessageSender sender = new(output.Writer, RequestId, 1);
        sender.Complete();

        // Act
        bool isSent = sender.CutShort(new ProjectBuildStartedNotification(RequestId, Project));

        // Assert
        Assert.False(isSent);
        Assert.Empty(output.Lines);
    }

    private static BuildOutput Line(string text) => new(1, text, null);

    // Takes batches as fast as they come, until everything was sent.
    private static async Task CompleteWhileTakingAsync(BuildMessageSender sender)
    {
        Task completion = Task.Run(sender.Complete, TestContext.Current.CancellationToken);
        while (!completion.IsCompleted)
        {
            sender.Take(1);
            await Task.Yield();
        }
        await completion;
    }

    private static IReadOnlyList<BuildOutput> OutputsOf(HostOutput output) => [.. BatchesOf(output).SelectMany(batch => batch.Outputs)];

    private static IReadOnlyList<BuildOutputNotification> BatchesOf(HostOutput output) =>
    [
        .. output.Lines.Select(HostOutput.ParseEnvelope)
            .Where(envelope => envelope.Type == "buildOutputNotification")
            .Select(envelope => envelope.Body.Deserialize(HostOutput.TypeInfoOf<BuildOutputNotification>())!),
    ];
}
