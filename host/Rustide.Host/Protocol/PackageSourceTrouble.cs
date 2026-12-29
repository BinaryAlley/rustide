namespace Rustide.Host.Protocol;

/// <summary>The names of what is wrong with a source, in a <see cref="PackageFailure.Source"/>.</summary>
internal static class PackageSourceTrouble
{
    /// <summary>It did not answer in the time that the request gave it (NUGET-048).</summary>
    public const string TimedOut = "timedOut";

    /// <summary>It could not be reached, or its folder is not there.</summary>
    public const string Unreachable = "unreachable";

    /// <summary>It wants an account, or another one than the configuration files hold (NUGET-059).</summary>
    public const string NeedsSigningIn = "needsSigningIn";

    /// <summary>It does not offer what was asked for, such as searching.</summary>
    public const string NotOffered = "notOffered";

    /// <summary>It answered with an error or with something that is no answer.</summary>
    public const string InvalidAnswer = "invalidAnswer";
}
