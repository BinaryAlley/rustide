namespace Rustide.Host.Protocol;

/// <summary>
/// Has collectors take part in the run that a <see cref="RunTestsRequest"/> with the same number asks for. It comes right
/// before that request.
/// </summary>
/// <param name="RequestId">The request that the collectors take part in.</param>
/// <param name="Collectors">The collectors.</param>
internal sealed record UseTestCollectorsNotification(ulong RequestId, IReadOnlyList<TestCollector> Collectors) : IMessageToHost
{
    /// <summary>Checks what the JSON reader does not: that no element of a list is null, and that each setting has a name that an XML element can have.</summary>
    /// <exception cref="InvalidMessageException">One of them does not hold.</exception>
    public void Check()
    {
        if (Collectors.Any(collector => collector is null || collector.Settings.Any(setting => setting is null) || collector.KeptAssemblyNames.Any(name => name is null)))
        {
            throw new InvalidMessageException("the field `collectors` holds a null");
        }
        foreach (TestCollectorSetting setting in Collectors.SelectMany(collector => collector.Settings))
        {
            try
            {
                System.Xml.XmlConvert.VerifyNCName(setting.Name);
            }
            catch (Exception exception) when (exception is System.Xml.XmlException or ArgumentException)
            {
                throw new InvalidMessageException($"a setting of a collector cannot be named `{setting.Name}`", exception);
            }
        }
        if (Collectors.SelectMany(collector => collector.KeptAssemblyNames).FirstOrDefault(name => name.Length == 0 || name != Path.GetFileName(name)) is { } path)
        {
            throw new InvalidMessageException($"the field `keptAssemblyNames` holds what is no name of an assembly: `{path}`");
        }
    }
}
