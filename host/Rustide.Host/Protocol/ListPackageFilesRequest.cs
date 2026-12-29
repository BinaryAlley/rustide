namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host that was started with the argument <c>packages</c> which NuGet configuration files count (OPTNUGET-012). It answers with one
/// <see cref="ListPackageFilesResponse"/> and asks no source. What the files say is not told, because they can hold passwords.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">
/// The folder whose configuration counts, as in <see cref="ListPackageSourcesRequest"/>, or <see langword="null"/> for the files of the user and of the
/// computer alone.
/// </param>
internal sealed record ListPackageFilesRequest(ulong RequestId, string? Folder) : IMessageToHost;
