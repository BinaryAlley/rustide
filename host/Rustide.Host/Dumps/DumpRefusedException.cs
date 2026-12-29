using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>Ends the reading of a dump that cannot be read.</summary>
/// <param name="refusal">Why it cannot.</param>
internal sealed class DumpRefusedException(DumpRefusal refusal) : Exception(refusal.GetType().Name)
{
    /// <summary>Why the dump cannot be read.</summary>
    public DumpRefusal Refusal { get; } = refusal;
}
