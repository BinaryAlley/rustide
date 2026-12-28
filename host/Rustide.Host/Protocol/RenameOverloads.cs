namespace Rustide.Host.Protocol;

/// <summary>The names of what is known about the other methods of the same name in the type (RENAME-009).</summary>
internal static class RenameOverloads
{
    /// <summary>There are none.</summary>
    public const string None = "none";

    /// <summary>They are renamed too when the request says so.</summary>
    public const string Optional = "optional";

    /// <summary>The name stands for all of them, so they are always renamed too.</summary>
    public const string Always = "always";
}
