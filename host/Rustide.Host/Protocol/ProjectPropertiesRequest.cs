namespace Rustide.Host.Protocol;

/// <summary>
/// Asks what properties of a project come to, in several of its configurations (PROJPROP-021, PROJPROP-022). The host answers with one
/// <see cref="ProjectPropertiesResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="SolutionPath">The absolute path of the solution file, or of the project itself without a solution. Its folder chooses the .NET SDK.</param>
/// <param name="ProjectPath">The absolute path of the project file.</param>
/// <param name="Pairs">The project's own configurations and platforms to evaluate it in, at most <see cref="MaximumPairCount"/>.</param>
/// <param name="Names">The names of the properties, at most <see cref="MaximumNameCount"/>.</param>
internal sealed record ProjectPropertiesRequest(
    ulong RequestId,
    string SolutionPath,
    string ProjectPath,
    IReadOnlyList<ConfigurationPair> Pairs,
    IReadOnlyList<string> Names) : IMessageToHost
{
    /// <summary>The most pairs that one request names.</summary>
    public const int MaximumPairCount = 64;

    /// <summary>The most properties that one request names.</summary>
    public const int MaximumNameCount = 256;

    /// <summary>Checks what the JSON reader does not: the elements of the lists, and how many there are.</summary>
    /// <exception cref="InvalidMessageException">Thrown when the request breaks a rule of the protocol.</exception>
    public void Check()
    {
        if (Pairs.Any(pair => pair is null))
        {
            throw new InvalidMessageException("the field `pairs` holds a null");
        }
        if (Names.Any(name => name is null))
        {
            throw new InvalidMessageException("the field `names` holds a null");
        }
        if (Pairs.Count is 0 or > MaximumPairCount)
        {
            throw new InvalidMessageException($"the field `pairs` holds {Pairs.Count} pairs, not 1 to {MaximumPairCount}");
        }
        if (Names.Count > MaximumNameCount)
        {
            throw new InvalidMessageException($"the field `names` holds {Names.Count} names, more than {MaximumNameCount}");
        }
    }
}
