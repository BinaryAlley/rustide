namespace Rustide.Host.Protocol;

/// <summary>What the properties of a project come to in one pair.</summary>
/// <param name="Pair">The pair.</param>
/// <param name="Properties">The properties that have a value there, in the order of the request. One that is missing has none.</param>
internal sealed record EvaluatedConfiguration(ConfigurationPair Pair, IReadOnlyList<EvaluatedProperty> Properties);
