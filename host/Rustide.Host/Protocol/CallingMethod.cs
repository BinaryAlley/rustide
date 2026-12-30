namespace Rustide.Host.Protocol;

/// <summary>A method that uses a member in its own body.</summary>
/// <param name="ProjectPath">The absolute path of the project file the method belongs to.</param>
/// <param name="TypeName">The full name of the type it is in, with dots and without type parameters.</param>
/// <param name="MethodName">Its name, without type parameters.</param>
internal sealed record CallingMethod(string ProjectPath, string TypeName, string MethodName);
