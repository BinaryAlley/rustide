namespace Rustide.Host.Protocol;

/// <summary>
/// Tells the frontend that the language services know more or something else than before, so that what they answered until
/// now may be different when it is asked for again. Sent once every open document is where it belongs now, never before.
/// </summary>
internal sealed record LanguageKnowledgeChangedNotification : IMessageFromHost;
