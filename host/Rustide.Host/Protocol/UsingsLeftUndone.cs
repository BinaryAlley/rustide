namespace Rustide.Host.Protocol;

/// <summary>The names of what was not done with the using directives, and why (USINGS-042).</summary>
internal static class UsingsLeftUndone
{
    /// <summary>None was removed: the file is in no project that the host has loaded.</summary>
    public const string NoProject = "noProject";

    /// <summary>None was removed: the project lacks the library with the basic types.</summary>
    public const string MissingReferences = "missingReferences";

    /// <summary>Some were not removed: they are marked with an error themselves.</summary>
    public const string Errors = "errors";

    /// <summary>None was removed: the projects of the file need different ones.</summary>
    public const string OtherProjects = "otherProjects";

    /// <summary>Some were not sorted: preprocessor directives stand between them.</summary>
    public const string PreprocessorDirectives = "preprocessorDirectives";
}
