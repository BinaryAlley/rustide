namespace Rustide.Host.Protocol;

/// <summary>A batch of what a <see cref="FindReferencesRequest"/> has found so far (FINDREF-025, FINDREF-026).</summary>
/// <param name="RequestId">The request the batch belongs to.</param>
/// <param name="Definitions">The definitions that were not told before, in the order of their numbers.</param>
/// <param name="Places">The places. The definition of each is in this batch or in one before it.</param>
internal sealed record ReferencesFoundNotification(ulong RequestId, IReadOnlyList<ReferenceDefinition> Definitions, IReadOnlyList<ReferencePlace> Places) : IMessageFromHost;
