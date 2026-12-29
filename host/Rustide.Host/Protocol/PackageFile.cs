namespace Rustide.Host.Protocol;

/// <summary>A NuGet configuration file that counts.</summary>
/// <param name="Path">Its absolute path.</param>
/// <param name="IsMachineWide">Whether it is one of those for the whole computer, which NuGet does not write.</param>
internal sealed record PackageFile(string Path, bool IsMachineWide);
