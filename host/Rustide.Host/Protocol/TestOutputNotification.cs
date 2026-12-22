namespace Rustide.Host.Protocol;

/// <summary>Carries what finding and running tests say, for the frontend's output of tests.</summary>
/// <param name="RequestId">The request the outputs belong to.</param>
/// <param name="Outputs">The outputs, in order.</param>
internal sealed record TestOutputNotification(ulong RequestId, IReadOnlyList<TestOutput> Outputs) : IMessageFromHost;
