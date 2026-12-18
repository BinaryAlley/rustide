using Microsoft.Build.Framework;
using Rustide.Host.Evaluation;
using Rustide.Host.WorkerLogging;

namespace Rustide.Host.Tests.WorkerLogging;

/// <summary>Tests for <see cref="WorkerLogger"/>: what leaves a worker process, and in which order.</summary>
public sealed class WorkerLoggerTests
{
    // MSBuild has to be found before the first test that uses its types is compiled. Those types must not be in the signature
    // of a test either: xUnit would find neither that test nor the ones behind it, and say nothing.
    public WorkerLoggerTests() => Assert.True(MSBuildRegistration.TryRegister(AppContext.BaseDirectory, out string? failure), failure);

    [Fact]
    public void Initialize_WhenLinesAndAnErrorAreReported_ShouldForwardThemInOrderAndNameTheProjectFirst()
    {
        // Act
        IReadOnlyList<string> forwarded = Forward(
            [Started(), Message("one", MessageImportance.High), Message("two", MessageImportance.High), Error("bad"), Message("three", MessageImportance.High), Finished()]);

        // Assert
        Assert.Equal(["one|two", nameof(ProjectStartedEventArgs), "bad", "three", nameof(ProjectFinishedEventArgs)], forwarded);
    }

    [Fact]
    public void Initialize_WhenNothingIsForTheFrontend_ShouldForwardNothing()
    {
        // Act
        IReadOnlyList<string> forwarded = Forward(
            [Started(), Task("Message"), Message("detail", MessageImportance.Normal), Message("more detail", MessageImportance.Low), Finished()]);

        // Assert
        Assert.Empty(forwarded);
    }

    [Theory]
    [InlineData("Low", new string[0])]
    [InlineData("Normal", new[] { "task Copy" })]
    public void Initialize_WhenATaskCopiesFiles_ShouldForwardItOnlyOnceItSaysThatItWrites(string importanceName, string[] expected)
    {
        // Arrange
        MessageImportance importance = Enum.Parse<MessageImportance>(importanceName);

        // Act
        IReadOnlyList<string> forwarded = Forward([Started(), Task("Copy"), Message("copying", importance), Message("copying", importance), Finished()]);

        // Assert
        Assert.Equal(expected, forwarded);
    }

    [Fact]
    public void Initialize_WhenSeveralTasksWrite_ShouldForwardTheFirstAndTheCompiler()
    {
        // Act
        IReadOnlyList<string> forwarded = Forward([Started(), Task("Exec"), Task("Exec"), Task("Csc"), Task("Csc"), Finished()]);

        // Assert
        Assert.Equal(["task Exec", "task Csc"], forwarded);
    }

    [Fact]
    public void Shutdown_WhenLinesWait_ShouldForwardThem()
    {
        // Act
        IReadOnlyList<string> forwarded = Forward([Message("last", MessageImportance.High)]);

        // Assert
        Assert.Equal(["last"], forwarded);
    }

    [Fact]
    public void Initialize_WhenAProjectEnds_ShouldForwardItsLastLineAtOnce()
    {
        // Arrange
        EventSource source = new();
        Redirector redirector = new();
        using WorkerLogger logger = new() { BuildEventRedirector = redirector };
        logger.Initialize(source, 1);

        // Act
        foreach (BuildEventArgs reported in (BuildEventArgs[])[Started(), Message("last", MessageImportance.High), Finished()])
        {
            reported.BuildEventContext = new BuildEventContext(1, 2, 3, 4);
            source.Raise(reported);
        }

        // Assert: MSBuild reports the project's end to the host right after this.
        Assert.Single(redirector.Forwarded);
    }

    // Reports the events to a new logger, shuts it down, and returns what it forwarded: the text of lines, joined ones with a
    // bar between them, and of errors, the names of tasks, and the kind of everything else.
    private static IReadOnlyList<string> Forward(BuildEventArgs[] events)
    {
        EventSource source = new();
        Redirector redirector = new();
        using WorkerLogger logger = new() { BuildEventRedirector = redirector };
        logger.Initialize(source, 1);
        foreach (BuildEventArgs reported in events)
        {
            reported.BuildEventContext = new BuildEventContext(1, 2, 3, 4);
            source.Raise(reported);
        }
        logger.Shutdown();
        return [.. redirector.Forwarded.Select(forwarded => forwarded switch
        {
            BuildMessageEventArgs message => string.Join('|', PlainLines.Split(message) ?? ["not joined"]),
            BuildErrorEventArgs error => error.Message ?? "",
            TaskStartedEventArgs task => $"task {task.TaskName}",
            _ => forwarded.GetType().Name,
        })];
    }

    private static ProjectStartedEventArgs Started() => new("", "", "A.csproj", "", Array.Empty<object>(), Array.Empty<object>());

    private static ProjectFinishedEventArgs Finished() => new("", "", "A.csproj", true);

    private static TaskStartedEventArgs Task(string name) => new("", "", "A.csproj", "Any.targets", name);

    private static BuildMessageEventArgs Message(string text, MessageImportance importance) => new(text, "", "Exec", importance);

    private static BuildErrorEventArgs Error(string text) => new("", "E1", "A.cs", 1, 1, 0, 0, text, "", "Exec");

    private sealed class Redirector : IEventRedirector
    {
        public List<BuildEventArgs> Forwarded { get; } = [];

        public void ForwardEvent(BuildEventArgs buildEvent) => Forwarded.Add(buildEvent);
    }

    // Raises what the logger listens to. The other events of the interface are never raised.
    private sealed class EventSource : IEventSource
    {
        public event BuildMessageEventHandler? MessageRaised;

        public event BuildErrorEventHandler? ErrorRaised;

        public event ProjectStartedEventHandler? ProjectStarted;

        public event ProjectFinishedEventHandler? ProjectFinished;

        public event TaskStartedEventHandler? TaskStarted;

        public event BuildWarningEventHandler? WarningRaised { add { } remove { } }

        public event BuildStartedEventHandler? BuildStarted { add { } remove { } }

        public event BuildFinishedEventHandler? BuildFinished { add { } remove { } }

        public event TargetStartedEventHandler? TargetStarted { add { } remove { } }

        public event TargetFinishedEventHandler? TargetFinished { add { } remove { } }

        public event TaskFinishedEventHandler? TaskFinished { add { } remove { } }

        public event CustomBuildEventHandler? CustomEventRaised { add { } remove { } }

        public event BuildStatusEventHandler? StatusEventRaised { add { } remove { } }

        public event AnyEventHandler? AnyEventRaised { add { } remove { } }

        public void Raise(BuildEventArgs reported)
        {
            switch (reported)
            {
                case BuildMessageEventArgs message: MessageRaised?.Invoke(this, message); break;
                case BuildErrorEventArgs error: ErrorRaised?.Invoke(this, error); break;
                case ProjectStartedEventArgs started: ProjectStarted?.Invoke(this, started); break;
                case ProjectFinishedEventArgs finished: ProjectFinished?.Invoke(this, finished); break;
                case TaskStartedEventArgs started: TaskStarted?.Invoke(this, started); break;
                default: throw new ArgumentException($"no event for {reported.GetType().Name}", nameof(reported));
            }
        }
    }
}
