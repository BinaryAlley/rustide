using Rustide.Host.Packages;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for what packages and sources say and messages may hold (NUGET-061, NUGET-065 and NUGET-068).</summary>
public sealed class PackageFieldsTests
{
    /// <summary>Covers NUGET-061: a link leads to a server and names no account.</summary>
    [Theory]
    [InlineData("https://a.example/river?x=1", "https://a.example/river?x=1")]
    [InlineData("http://a.example", "http://a.example/")]
    [InlineData("https://ann:word@a.example/river", null)]
    [InlineData("file:///C:/secret.txt", null)]
    [InlineData("javascript:alert(1)", null)]
    [InlineData("river", null)]
    [InlineData("", null)]
    [InlineData(null, null)]
    public void LinkOf_WhateverTheText_ShouldReturnOnlyWhatLeadsToAServer(string? text, string? expected) => Assert.Equal(expected, PackageFields.LinkOf(text));

    /// <summary>Covers NUGET-065: an address is whole or not there.</summary>
    [Theory]
    [InlineData(2_048, true)]
    [InlineData(2_049, false)]
    public void LinkOf_WhenTheAddressIsLong_ShouldReturnItUpToTheLimit(int length, bool isLink) =>
        Assert.Equal(isLink, PackageFields.LinkOf("https://a.example/".PadRight(length, 'r')) is not null);

    /// <summary>Covers NUGET-065 and NUGET-068.</summary>
    [Theory]
    [InlineData("River", true)]
    [InlineData(" ", false)]
    [InlineData(null, false)]
    [InlineData("Ri\u202Ever", false)]
    public void IsName_WhateverTheText_ShouldTakeOnlyWhatShowsItselfAsItIs(string? name, bool isName) => Assert.Equal(isName, PackageFields.IsName(name));
}
