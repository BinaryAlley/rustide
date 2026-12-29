using System.Text;
using NuGet.Common;
using NuGet.Packaging;
using NuGet.Protocol;
using NuGet.Protocol.Core.Types;
using NuGet.Versioning;
using Rustide.Host.Protocol;
using NuGetIdentity = NuGet.Packaging.Core.PackageIdentity;
using PackageIdentity = Rustide.Host.Protocol.PackageIdentity;

namespace Rustide.Host.Packages;

/// <summary>
/// Reads the texts and the picture of a package, from this computer if it is here, and else from a source that the request names (NUGET-052). An address that
/// the author chose is never loaded.
/// </summary>
internal static class PackageContentReader
{
    // Every character takes at most four bytes, so with one more than allowed, and a mark for the encoding, it is certain that the text is longer.
    private const int MaximumTextBytes = (4 * (PackageMessageLimits.PackageTextLength + 1)) + 4;

    // The files of a package at a server with an index (https://learn.microsoft.com/nuget/api/package-base-address-resource).
    private const string FilesResource = "PackageBaseAddress/3.0.0";

    // The pattern of the addresses of READMEs (https://learn.microsoft.com/nuget/api/readme-template-resource).
    private const string ReadmeResource = "ReadmeUriTemplate/6.13.0";

    /// <summary>Reads the text of <paramref name="request"/>.</summary>
    /// <param name="configuration">The configuration of the folder.</param>
    /// <param name="connections">The connections of the host.</param>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>The text.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source is in trouble or may not be asked.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<ReadPackageTextOutcome> ReadTextAsync(
        PackageConfiguration configuration, SourceConnections connections, ReadPackageTextRequest request, CancellationToken cancellationToken)
    {
        Wanted wanted = request.Text == PackageText.Readme
            ? new Wanted(description => description.GetReadme(), ReadmeAddressAsync, MaximumTextBytes)
            : new Wanted(
                description => description.GetLicenseMetadata() is { Type: LicenseType.File } license ? license.License : null,
                (repository, package, end) => FileAddressAsync(repository, package, "license", end),
                MaximumTextBytes);
        Start? start = await ReadAsync(configuration, connections, request.SourceName, request.Package, wanted, request.MaximumWaitMilliseconds, cancellationToken).ConfigureAwait(false);
        return start is null ? new ReadPackageTextOutcome.Missing() : TextOf(start);
    }

    /// <summary>Reads the picture of the package of <paramref name="request"/>.</summary>
    /// <param name="configuration">The configuration of the folder.</param>
    /// <param name="connections">The connections of the host.</param>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>The picture.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source is in trouble or may not be asked.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<ReadPackageIconOutcome> ReadIconAsync(
        PackageConfiguration configuration, SourceConnections connections, ReadPackageIconRequest request, CancellationToken cancellationToken)
    {
        Wanted wanted = new(description => description.GetIcon(), (repository, package, end) => FileAddressAsync(repository, package, "icon", end), PackageMessageLimits.IconBytes);
        Start? start = await ReadAsync(configuration, connections, request.SourceName, request.Package, wanted, request.MaximumWaitMilliseconds, cancellationToken).ConfigureAwait(false);
        return start is { HasMore: false } && FormatOf(start.Bytes) is { } format
            ? new ReadPackageIconOutcome.Read(format, Convert.ToBase64String(start.Bytes))
            : new ReadPackageIconOutcome.Missing();
    }

    // Returns the start of the file, or nothing when the package has none or nobody has the package.
    private static async Task<Start?> ReadAsync(
        PackageConfiguration configuration, SourceConnections connections, string? sourceName, PackageIdentity identity, Wanted wanted, uint maximumWaitMilliseconds, CancellationToken cancellationToken)
    {
        if (!PackageFields.IsPackageName(identity.Name) || !NuGetVersion.TryParse(identity.Version, out NuGetVersion? version))
        {
            return null;
        }
        NuGetIdentity package = new(identity.Name, version);
        using (PackageFiles? files = configuration.OpenUnpacked(package.Id, package.Version))
        {
            if (files is not null)
            {
                return ReadFile(files, wanted);
            }
        }
        if (sourceName is null)
        {
            return null;
        }
        NamedSource named = configuration.Find(sourceName);
        configuration.CheckMapped(package.Id, named);
        using AskedSource source = new(configuration, connections, named, maximumWaitMilliseconds, cancellationToken);
        return named.Folder is null
            ? await source.AskAsync((repository, end) => DownloadAsync(repository, package, wanted, end)).ConfigureAwait(false)
            : await source.ReadPackedAsync(package, files => ReadFile(files, wanted) ?? Start.Nothing).ConfigureAwait(false) is { } start && start != Start.Nothing ? start : null;
    }

    private static Start? ReadFile(PackageFiles files, Wanted wanted)
    {
        if (wanted.PathIn(files.ReadDescription()) is not { Length: > 0 } path)
        {
            return null;
        }
        using Stream? file = files.Open(path);
        return file is null ? null : Start.ReadAsync(file, wanted.MaximumLength, CancellationToken.None).GetAwaiter().GetResult();
    }

    private static async Task<Start?> DownloadAsync(SourceRepository repository, NuGetIdentity package, Wanted wanted, CancellationToken cancellationToken)
    {
        // A server with the older protocol, or one that does not name a place for it, has none.
        if (await wanted.FindAddressAsync(repository, package, cancellationToken).ConfigureAwait(false) is not { } address
            || await repository.GetResourceAsync<HttpSourceResource>(cancellationToken).ConfigureAwait(false) is not { HttpSource: { } server })
        {
            return null;
        }
        HttpSourceRequest request = new(() =>
        {
            HttpRequestMessage message = HttpRequestMessageFactory.Create(HttpMethod.Get, address, NullLogger.Instance);
            message.Options.Set(SourceHandler.StaysHere, true);
            return message;
        })
        {
            IgnoreNotFounds = true,
        };
        return await server.ProcessStreamAsync(
            request,
            async stream => stream is null ? null : await Start.ReadAsync(stream, wanted.MaximumLength, cancellationToken).ConfigureAwait(false),
            NullLogger.Instance,
            cancellationToken).ConfigureAwait(false);
    }

    private static async Task<Uri?> ReadmeAddressAsync(SourceRepository repository, NuGetIdentity package, CancellationToken cancellationToken) =>
        await repository.GetResourceAsync<ServiceIndexResourceV3>(cancellationToken).ConfigureAwait(false) is { } index
        && index.GetServiceEntryUri(ReadmeResource) is { } template
            ? PackageFields.FillIn(template, package)
            : null;

    private static async Task<Uri?> FileAddressAsync(SourceRepository repository, NuGetIdentity package, string file, CancellationToken cancellationToken) =>
        await repository.GetResourceAsync<ServiceIndexResourceV3>(cancellationToken).ConfigureAwait(false) is { } index && index.GetServiceEntryUri(FilesResource) is { } files
            ? new Uri($"{files.AbsoluteUri.TrimEnd('/')}/{package.Id.ToLowerInvariant()}/{package.Version.ToNormalizedString().ToLowerInvariant()}/{file}")
            : null;

    private static ReadPackageTextOutcome TextOf(Start start)
    {
        (Encoding encoding, int markLength) = start.Bytes switch
        {
            [0xEF, 0xBB, 0xBF, ..] => (Encoding.UTF8, 3),
            [0xFF, 0xFE, ..] => (Encoding.Unicode, 2),
            [0xFE, 0xFF, ..] => (Encoding.BigEndianUnicode, 2),
            _ => (Encoding.UTF8, 0),
        };
        string text = encoding.GetString(start.Bytes, markLength, start.Bytes.Length - markLength);
        // Old licenses are not always UTF-8, and one with a few wrong characters can be read. What holds a zero is no text.
        if (text.Contains('\0'))
        {
            return new ReadPackageTextOutcome.Missing();
        }
        string cut = ProjectText.Cut(text, PackageMessageLimits.PackageTextLength);
        return new ReadPackageTextOutcome.Read(cut, start.HasMore || cut.Length != text.Length);
    }

    private static string? FormatOf(byte[] picture) => picture switch
    {
        [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, ..] => PackageIconFormat.Png,
        [0xFF, 0xD8, 0xFF, ..] => PackageIconFormat.Jpeg,
        _ => null,
    };

    // What is read: where a package says that it lies, where a server has it, and how many bytes of it are enough.
    private sealed record Wanted(Func<NuspecReader, string?> PathIn, Func<SourceRepository, NuGetIdentity, CancellationToken, Task<Uri?>> FindAddressAsync, int MaximumLength);

    // The first bytes of a file, and whether there are more.
    private sealed record Start(byte[] Bytes, bool HasMore)
    {
        public static readonly Start Nothing = new([], HasMore: false);

        public static async Task<Start> ReadAsync(Stream file, int maximumLength, CancellationToken cancellationToken)
        {
            using MemoryStream read = new();
            byte[] part = new byte[81_920];
            while (read.Length <= maximumLength && await file.ReadAsync(part, cancellationToken).ConfigureAwait(false) is > 0 and var count)
            {
                read.Write(part, 0, count);
            }
            bool hasMore = read.Length > maximumLength;
            read.SetLength(Math.Min(read.Length, maximumLength));
            return new Start(read.ToArray(), hasMore);
        }
    }
}
