using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>Ends a request about packages with a failure that the protocol knows.</summary>
/// <param name="failure">What the frontend is told.</param>
internal sealed class PackageFailureException(PackageFailure failure) : Exception(failure.ToString())
{
    /// <summary>What the frontend is told.</summary>
    public PackageFailure Failure { get; } = failure;

    /// <summary>Returns the exception for a source that is in trouble.</summary>
    /// <param name="trouble">One of <see cref="PackageSourceTrouble"/>.</param>
    /// <param name="message">What to say about it, without a secret.</param>
    public static PackageFailureException OfSource(string trouble, string message) => new(new PackageFailure.Source(trouble, message));
}
