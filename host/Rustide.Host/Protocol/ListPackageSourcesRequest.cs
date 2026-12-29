namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host that was started with the argument <c>packages</c> where packages come from (NUGET-063). Such a host takes many requests and is ended by
/// closing its input (NUGET-046). It answers with one <see cref="ListPackageSourcesResponse"/> and asks no source.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">
/// The absolute path of the folder whose NuGet configuration files count, with those of the folders above it, of the user and of the computer. It also
/// chooses the .NET SDK. The first request of a host decides about the SDK, so a host serves one solution.
/// </param>
internal sealed record ListPackageSourcesRequest(ulong RequestId, string Folder) : IMessageToHost;
