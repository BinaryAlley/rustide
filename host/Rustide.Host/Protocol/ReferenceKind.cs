namespace Rustide.Host.Protocol;

/// <summary>The names of how a <see cref="ReferencePlace"/> uses its symbol (FINDREF-010).</summary>
internal static class ReferenceKind
{
    /// <summary>The value is read, or the method is called.</summary>
    public const string Read = "read";

    /// <summary>The value is set.</summary>
    public const string Write = "write";

    /// <summary>The value is read and set.</summary>
    public const string ReadWrite = "readWrite";

    /// <summary>An object of the type is created.</summary>
    public const string Constructor = "constructor";

    /// <summary>The symbol is only named: in a <c>nameof</c>, or a method that is not called.</summary>
    public const string Name = "name";

    /// <summary>Any other use, such as the type of a variable.</summary>
    public const string Other = "other";
}
