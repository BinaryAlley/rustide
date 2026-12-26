using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="CreateProjectRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Created), "created")]
[JsonDerivedType(typeof(Refused), "refused")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record CreateProjectOutcome
{
    private CreateProjectOutcome()
    {
    }

    /// <summary>All files are there.</summary>
    /// <param name="ProjectPaths">The absolute paths of the project files, in the kind's order. There is at least one.</param>
    /// <param name="SolutionPath">The absolute path of the solution file, or <see langword="null"/> when none was asked for. No project is in it yet.</param>
    /// <param name="FileToOpen">The absolute path of the file that the kind wants opened, if it names one.</param>
    /// <param name="LeftOutSteps">The steps that the kind asks for and that nobody does (NEWPROJ-060).</param>
    public sealed record Created(IReadOnlyList<string> ProjectPaths, string? SolutionPath, string? FileToOpen, IReadOnlyList<LeftOutStep> LeftOutSteps) : CreateProjectOutcome;

    /// <summary>Nothing was planned and nothing was written.</summary>
    /// <param name="Reason">Why.</param>
    public sealed record Refused(CreationRefusal Reason) : CreateProjectOutcome;

    /// <summary>The frontend cancelled the request before everything was done. Planned files can be there.</summary>
    public sealed record Cancelled : CreateProjectOutcome;

    /// <summary>The project could not be created. Planned files can be there.</summary>
    /// <param name="Message">Why, in the words of the SDK.</param>
    public sealed record Failed(string Message) : CreateProjectOutcome;
}
