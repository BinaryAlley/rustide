namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host that was started with the argument <c>projects</c> which kinds of projects there are (NEWPROJ-081). The host
/// answers with one <see cref="ListProjectKindsResponse"/>, writes nothing outside the cache folder, and runs neither a
/// program nor code of a kind.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">The absolute path of the folder that chooses the .NET SDK. It need not exist; those above it count then.</param>
/// <param name="CacheFolder">The absolute path of a folder of Rustide's for what is remembered about the kinds. It is made when it is missing.</param>
/// <param name="UserSettingsFolder">
/// The absolute path of the folder in which <c>dotnet new</c> keeps which kinds the user installed, or
/// <see langword="null"/> to leave those out. It is only read.
/// </param>
internal sealed record ListProjectKindsRequest(ulong RequestId, string Folder, string CacheFolder, string? UserSettingsFolder) : IMessageToHost;
