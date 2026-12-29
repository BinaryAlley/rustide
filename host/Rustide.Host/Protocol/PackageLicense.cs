using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a package says under which license it is. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(ByExpression), "expression")]
[JsonDerivedType(typeof(ByFile), "file")]
[JsonDerivedType(typeof(ByAddress), "address")]
internal abstract record PackageLicense
{
    private PackageLicense()
    {
    }

    /// <summary>By the short names of licenses, such as <c>MIT OR Apache-2.0</c>.</summary>
    /// <param name="Expression">The expression.</param>
    /// <param name="Address">The address of a page with its text.</param>
    public sealed record ByExpression(string Expression, string? Address) : PackageLicense;

    /// <summary>By a text in the package, which a <see cref="ReadPackageTextRequest"/> reads.</summary>
    /// <param name="Address">The address of a page of the source with this text.</param>
    public sealed record ByFile(string? Address) : PackageLicense;

    /// <summary>By an address alone, as old packages do.</summary>
    /// <param name="Address">The address, which the author chose.</param>
    public sealed record ByAddress(string Address) : PackageLicense;
}
