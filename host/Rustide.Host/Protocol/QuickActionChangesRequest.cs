namespace Rustide.Host.Protocol;

/// <summary>
/// Asks what a quick action changes, for its preview and for applying it (QUICKACT-025). The host answers with one
/// <see cref="QuickActionChangesResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document that the list is for.</param>
/// <param name="Version">The version of the document's text that the list is for.</param>
/// <param name="List">The number of the list that the action is in.</param>
/// <param name="Action">The number of the action.</param>
/// <param name="FixAll">Where everything that is the same is fixed, one of <see cref="FixAllScope"/>, or <see langword="null"/> for the one place.</param>
internal sealed record QuickActionChangesRequest(ulong RequestId, string Path, ulong Version, ulong List, uint Action, string? FixAll) : IMessageToHost;
