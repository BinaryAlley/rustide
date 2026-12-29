namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the types and members that the source files of the solution declare (GOTOALL-022). The host tells them in
/// <see cref="DeclarationsFoundNotification"/>s and ends with one <see cref="ListDeclarationsResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies the request.</param>
/// <param name="KnownRevision">The revision of the list that the frontend has, or <see langword="null"/> to be told everything.</param>
internal sealed record ListDeclarationsRequest(ulong RequestId, ulong? KnownRevision) : IMessageToHost;
