namespace Rustide.Host.Protocol;

/// <summary>A step after the files are there that a kind asks for and that was not done.</summary>
/// <param name="Description">What the step does, as the kind says it.</param>
/// <param name="Instructions">What to do by hand instead, as the kind says it.</param>
internal sealed record LeftOutStep(string? Description, string? Instructions);
