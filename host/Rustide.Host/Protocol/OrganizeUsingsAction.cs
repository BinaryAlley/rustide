namespace Rustide.Host.Protocol;

/// <summary>The names of what an <see cref="OrganizeUsingsRequest"/> can ask for.</summary>
internal static class OrganizeUsingsAction
{
    /// <summary>The directives are sorted.</summary>
    public const string Sort = "sort";

    /// <summary>Those that nothing needs are removed, and the rest is sorted.</summary>
    public const string RemoveAndSort = "removeAndSort";
}
