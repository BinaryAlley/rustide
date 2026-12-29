using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ProjectPropertiesRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Evaluated), "evaluated")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ProjectPropertiesOutcome
{
    private ProjectPropertiesOutcome()
    {
    }

    /// <summary>The project was evaluated.</summary>
    /// <param name="Configurations">The properties in each pair, in the order of the request.</param>
    /// <param name="StartupObjects">
    /// The full names of the types with a <c>Main</c> that a program can start with, sorted; empty while the language services do not know the project.
    /// </param>
    /// <param name="GlobalUsings">
    /// The global usings in the first pair, those of the project file and those that others bring, in the order in which MSBuild has them.
    /// </param>
    public sealed record Evaluated(
        IReadOnlyList<EvaluatedConfiguration> Configurations,
        IReadOnlyList<string> StartupObjects,
        IReadOnlyList<EvaluatedUsing> GlobalUsings) : ProjectPropertiesOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : ProjectPropertiesOutcome;

    /// <summary>The project could not be evaluated.</summary>
    /// <param name="Message">Why, in the words of MSBuild or the SDK.</param>
    public sealed record Failed(string Message) : ProjectPropertiesOutcome;
}
