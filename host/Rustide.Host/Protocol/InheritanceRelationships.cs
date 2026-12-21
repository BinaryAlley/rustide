namespace Rustide.Host.Protocol;

/// <summary>The names of how an <see cref="InheritanceTarget"/> relates to its declaration, as the protocol writes them.</summary>
internal static class InheritanceRelationships
{
    /// <summary>An interface a class or struct implements.</summary>
    public const string ImplementedInterface = "implementedInterface";

    /// <summary>A base class or struct.</summary>
    public const string BaseType = "baseType";

    /// <summary>A class or struct that derives from this type.</summary>
    public const string DerivedType = "derivedType";

    /// <summary>An interface this interface inherits from.</summary>
    public const string InheritedInterface = "inheritedInterface";

    /// <summary>A class, struct or interface that implements this interface.</summary>
    public const string ImplementingType = "implementingType";

    /// <summary>An interface member this member implements.</summary>
    public const string ImplementedMember = "implementedMember";

    /// <summary>A member of a base type that this member overrides.</summary>
    public const string OverriddenMember = "overriddenMember";

    /// <summary>A member of a derived type that overrides this member.</summary>
    public const string OverridingMember = "overridingMember";

    /// <summary>A member that implements this interface member.</summary>
    public const string ImplementingMember = "implementingMember";

    /// <summary>A global import in scope at the top of the document.</summary>
    public const string InheritedImport = "inheritedImport";
}
