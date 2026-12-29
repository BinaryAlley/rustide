using Rustide.Host.Packages;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for texts that leave the host without the secrets of addresses (NUGET-044, NUGET-061 and NUGET-068).</summary>
public sealed class PlainWordsTests
{
    /// <summary>Covers NUGET-061.</summary>
    [Theory]
    [InlineData("no address", "no address")]
    [InlineData("", "")]
    [InlineData("Failed 'https://a.example/key/index.json?k=1'.", "Failed 'https://a.example")]
    [InlineData("at https://ann:word@a.example:8443/key and http://b.example then", "at https://a.example:8443 and http://b.example then")]
    [InlineData("\"https://ann:w@rd@a.example\" is", "\"https://a.example\" is")]
    [InlineData("two https://a.example/x\nhttps://b.example?y", "two https://a.example\nhttps://b.example")]
    [InlineData("a file file:///C:/packages/river.txt", "a file file:///C:/packages/river.txt")]
    [InlineData("://", "://")]
    public void ShortenAddresses_WhateverTheTextHolds_ShouldKeepOnlySchemeHostAndPort(string text, string expected) => Assert.Equal(expected, PlainWords.ShortenAddresses(text));

    /// <summary>Covers NUGET-044: the reason of a reason is told once, and there is always one.</summary>
    [Fact]
    public void Describe_WhenExceptionsHaveCauses_ShouldTellEachOnce()
    {
        // Act
        string told = PlainWords.Describe(new InvalidOperationException("Outer.", new InvalidOperationException("Outer.", new InvalidOperationException("Inner."))));
        string nothing = PlainWords.Describe(new InvalidOperationException(" "));

        // Assert
        Assert.Equal("Outer. Inner.", told);
        Assert.NotEmpty(nothing);
    }

    /// <summary>Covers NUGET-068.</summary>
    [Theory]
    [InlineData('a', false)]
    [InlineData('é', false)]
    [InlineData(' ', false)]
    [InlineData('\n', true)]
    [InlineData('\u001B', true)]
    [InlineData('\u0085', true)]
    [InlineData('\u061C', true)]
    [InlineData('\u202E', true)]
    [InlineData('\u2069', true)]
    public void IsHarmful_WhateverTheCharacter_ShouldNameThoseThatHideSomething(char character, bool isHarmful) => Assert.Equal(isHarmful, PlainWords.IsHarmful(character));
}
