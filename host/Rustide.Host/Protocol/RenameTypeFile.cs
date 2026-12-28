namespace Rustide.Host.Protocol;

/// <summary>The names of how the name of a type compares with that of its file (RENAME-008).</summary>
internal static class RenameTypeFile
{
    /// <summary>The file has the name of the type.</summary>
    public const string Same = "same";

    /// <summary>The file has another name.</summary>
    public const string Different = "different";
}
