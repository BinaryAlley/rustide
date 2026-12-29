using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>Something of which a dump can only have so much (MEMPROF-124).</summary>
[JsonConverter(typeof(JsonStringEnumConverter<DumpLimit>))]
internal enum DumpLimit
{
    /// <summary>The objects.</summary>
    [JsonStringEnumMemberName("objects")]
    Objects,

    /// <summary>The references between them.</summary>
    [JsonStringEnumMemberName("references")]
    References,

    /// <summary>The types.</summary>
    [JsonStringEnumMemberName("types")]
    Types,

    /// <summary>The fields of all types together.</summary>
    [JsonStringEnumMemberName("fields")]
    Fields,

    /// <summary>The bytes of all objects together, which cannot be many more than the dump has.</summary>
    [JsonStringEnumMemberName("contents")]
    Contents,
}
