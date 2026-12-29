namespace Rustide.Host.Protocol;

/// <summary>Who a package belongs to at its source.</summary>
/// <param name="Name">The name.</param>
/// <param name="Address">The address of the owner's page at the source, or <see langword="null"/> when the source has none.</param>
internal sealed record PackageOwner(string Name, string? Address);
