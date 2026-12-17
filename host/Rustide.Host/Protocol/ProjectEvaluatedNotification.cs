namespace Rustide.Host.Protocol;

/// <summary>Reports that the host finished evaluating one project of an <see cref="EvaluateProjectsRequest"/>.</summary>
/// <param name="RequestId">The request the project belongs to.</param>
/// <param name="ProjectPath">The project file's path, as the request gave it.</param>
/// <param name="Outcome">What the evaluation produced.</param>
internal sealed record ProjectEvaluatedNotification(ulong RequestId, string ProjectPath, ProjectEvaluationOutcome Outcome) : IMessageFromHost;
