using Rustide.ConsoleHook;

/// <summary>
/// What the .NET runtime runs in a debugged console program before any code of the program. The runtime asks for this name, without a namespace.
/// </summary>
internal class StartupHook
{
    /// <summary>Moves the program into the console window that Rustide has opened for it. No exception leaves this, because it would end the program.</summary>
    public static void Initialize()
    {
        try
        {
            if (ConsoleInvitation.Take() is { } invitation)
            {
                ConsoleMove.Follow(invitation);
            }
        }
        catch
        {
            // The program runs without the window then, and Rustide notices that the hook has said nothing.
        }
    }
}
