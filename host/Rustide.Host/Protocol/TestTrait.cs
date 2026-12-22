namespace Rustide.Host.Protocol;

/// <summary>A trait of a test, such as a category.</summary>
/// <param name="Name">The name of the trait.</param>
/// <param name="Value">Its value, which may be empty.</param>
internal sealed record TestTrait(string Name, string Value);
