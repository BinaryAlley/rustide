namespace Rustide.Host.Protocol;

/// <summary>One setting of a <see cref="TestCollector"/>.</summary>
/// <param name="Name">Its name, which the name of an XML element can be.</param>
/// <param name="Value">Its value.</param>
internal sealed record TestCollectorSetting(string Name, string Value);
