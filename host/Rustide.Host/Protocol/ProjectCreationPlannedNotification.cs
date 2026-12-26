namespace Rustide.Host.Protocol;

/// <summary>
/// Names everything that a <see cref="CreateProjectRequest"/> will make, before the first file or folder is made
/// (NEWPROJ-084). None of it exists yet. It is sent once, and never when the request is refused. By it the frontend takes
/// away what is left of a creation that did not come to its end.
/// </summary>
/// <param name="RequestId">The request this notification belongs to.</param>
/// <param name="Files">The absolute paths of all files, the solution file among them.</param>
/// <param name="Folders">The absolute paths of all folders, an outer one before what is in it.</param>
internal sealed record ProjectCreationPlannedNotification(ulong RequestId, IReadOnlyList<string> Files, IReadOnlyList<string> Folders) : IMessageFromHost;
