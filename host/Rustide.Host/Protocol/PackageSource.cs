namespace Rustide.Host.Protocol;

/// <summary>A place that packages come from. Nothing in it tells an account, a password or a key (NUGET-061).</summary>
/// <param name="Name">The name, which identifies the source in the other requests. Two names that differ only in the case of their letters are the same.</param>
/// <param name="Place">Where it is.</param>
/// <param name="IsEnabled">Whether it is switched on. Only then can it be asked.</param>
internal sealed record PackageSource(string Name, PackageSourcePlace Place, bool IsEnabled);
