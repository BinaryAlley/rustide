namespace Rustide.Host.Protocol;

/// <summary>The names of what a .NET SDK does not offer, in a <see cref="CreationRefusal.NotOffered"/>.</summary>
internal static class MissingOffer
{
    /// <summary>The kind of project.</summary>
    public const string Kind = "kind";

    /// <summary>The framework.</summary>
    public const string Framework = "framework";

    /// <summary>An option of the kind.</summary>
    public const string Option = "option";
}
