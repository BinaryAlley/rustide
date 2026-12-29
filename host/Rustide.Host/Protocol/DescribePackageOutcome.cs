using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="DescribePackageRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Described), "described")]
[JsonDerivedType(typeof(NotFound), "notFound")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record DescribePackageOutcome
{
    private DescribePackageOutcome()
    {
    }

    /// <summary>The version is known.</summary>
    /// <param name="Details">Its details.</param>
    public sealed record Described(PackageDetails Details) : DescribePackageOutcome;

    /// <summary>The version is not there.</summary>
    public sealed record NotFound : DescribePackageOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : DescribePackageOutcome;

    /// <summary>The version could not be described.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : DescribePackageOutcome;
}
