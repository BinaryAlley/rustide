namespace Rustide.Host.Protocol;

/// <summary>A package that wants its license accepted before it is installed.</summary>
/// <param name="Package">The version.</param>
/// <param name="Authors">The authors, as the package names them.</param>
/// <param name="License">The license, or <see langword="null"/> when the package demands that one is accepted and names none.</param>
internal sealed record PackageLicenseDemand(PackageIdentity Package, string? Authors, PackageLicense? License);
