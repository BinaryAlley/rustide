using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A source of packages on this computer that speaks the parts of NuGet's public server protocol, version 3, that searching and
/// reading need (https://learn.microsoft.com/nuget/api/overview). It notes every request, and a test can have it answer
/// wrongly, late or never. Its address holds a key, as those of private sources do, which nobody may ever tell.
/// </summary>
internal sealed class PackageServer : IDisposable
{
    // Only a guard against a test that never ends.
    private static readonly TimeSpan WaitLimit = TimeSpan.FromMinutes(3);

    private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
    private readonly CancellationTokenSource _end = new();
    private readonly ConcurrentQueue<SentRequest> _requests = new();
    private readonly MadePackage[] _packages;

    /// <param name="packages">What it has, the versions of each package from the lowest to the highest.</param>
    public PackageServer(params MadePackage[] packages)
    {
        _packages = packages;
        _listener.Start();
        Origin = $"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}";
        Resources = new()
        {
            ["SearchQueryService"] = PlaceOf("search"),
            ["SearchQueryService/3.0.0-beta"] = PlaceOf("search"),
            ["SearchQueryService/3.0.0-rc"] = PlaceOf("search"),
            ["SearchQueryService/3.5.0"] = PlaceOf("search"),
            ["RegistrationsBaseUrl"] = PlaceOf("registration/"),
            ["RegistrationsBaseUrl/3.4.0"] = PlaceOf("registration/"),
            ["RegistrationsBaseUrl/3.6.0"] = PlaceOf("registration/"),
            ["PackageBaseAddress/3.0.0"] = PlaceOf("flat/"),
            ["ReadmeUriTemplate/6.13.0"] = PlaceOf("flat/{lower_id}/{lower_version}/readme"),
            ["VulnerabilityInfo/6.7.0"] = PlaceOf("vulnerabilities/index.json"),
            // Only links to show, which nobody loads. NuGet takes no others here than those with https.
            ["PackageDetailsUriTemplate/5.1.0"] = "https://gallery.invalid/packages/{id}/{version}",
            ["ReportAbuseUriTemplate/3.0.0"] = "https://gallery.invalid/packages/{id}/{version}/report",
            ["OwnerDetailsUriTemplate/6.11.0"] = "https://gallery.invalid/profiles/{owner}",
        };
        _ = AcceptAsync();
    }

    /// <summary>The secret part of the address.</summary>
    public string Key { get; } = $"key-{Guid.NewGuid():N}";

    /// <summary>The scheme, the host and the port, which may be told.</summary>
    public string Origin { get; }

    /// <summary>The address that a configuration file names.</summary>
    public string Address => PlaceOf("v3/index.json");

    /// <summary>What the index of the server offers: the address for each kind of resource.</summary>
    public Dictionary<string, string> Resources { get; }

    /// <summary>Whether the versions of a package stand in a file of their own beside the index of the package, as for a package with many.</summary>
    public bool HasSeparatePages { get; init; }

    /// <summary>The name and the password without which the server answers nobody, or <see langword="null"/>.</summary>
    public (string Name, string Password)? Account { get; init; }

    /// <summary>What the server does instead of its usual answer; <see langword="null"/>, also as a result, for that one.</summary>
    public Func<SentRequest, ServerAnswer?>? Instead { get; set; }

    /// <summary>Every request that came so far, in order.</summary>
    public IReadOnlyList<SentRequest> Requests => [.. _requests];

    /// <summary>Returns the address of <paramref name="path"/> on this server.</summary>
    public string PlaceOf(string path) => $"{Origin}/{Key}/{path}";

    /// <summary>Waits until <paramref name="count"/> of the requests are such that <paramref name="isMeant"/>.</summary>
    public async Task WaitForRequestsAsync(Func<SentRequest, bool> isMeant, int count = 1)
    {
        using CancellationTokenSource limit = new(WaitLimit);
        while (Requests.Count(isMeant) < count)
        {
            await Task.Delay(20, limit.Token);
        }
    }

    public void Dispose()
    {
        _end.Cancel();
        _listener.Dispose();
    }

    private async Task AcceptAsync()
    {
        while (!_end.IsCancellationRequested)
        {
            TcpClient client;
            try
            {
                client = await _listener.AcceptTcpClientAsync(_end.Token);
            }
            catch (Exception error) when (error is OperationCanceledException or SocketException or ObjectDisposedException)
            {
                return;
            }
            _ = Task.Run(() => ServeAsync(client));
        }
    }

    private async Task ServeAsync(TcpClient client)
    {
        using (client)
        {
            try
            {
                NetworkStream stream = client.GetStream();
                if (await ReadHeadAsync(stream) is not { } head)
                {
                    return;
                }
                SentRequest request = new(head, Key);
                _requests.Enqueue(request);
                await AnswerAsync(stream, request);
            }
            catch (Exception error) when (error is IOException or OperationCanceledException or SocketException)
            {
                // The asking side went away, or the test is over.
            }
        }
    }

    private async Task<string?> ReadHeadAsync(NetworkStream stream)
    {
        List<byte> head = [];
        byte[] next = new byte[1];
        while (!head.TakeLast(4).SequenceEqual("\r\n\r\n"u8.ToArray()))
        {
            if (await stream.ReadAsync(next, _end.Token) == 0)
            {
                return null;
            }
            head.Add(next[0]);
        }
        return Encoding.UTF8.GetString([.. head]);
    }

    private async Task AnswerAsync(NetworkStream stream, SentRequest request)
    {
        ServerAnswer? answer = Instead?.Invoke(request);
        if (answer is ServerAnswer.Later later)
        {
            await later.Gate.WaitAsync(_end.Token);
            answer = null;
        }
        if (answer is ServerAnswer.Half half)
        {
            await stream.WriteAsync(Encoding.UTF8.GetBytes($"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {half.Body.Length}\r\n\r\n"), _end.Token);
            await stream.WriteAsync(half.Body.AsMemory(0, half.Body.Length / 2), _end.Token);
            await Task.Delay(Timeout.Infinite, _end.Token);
        }
        if (answer == ServerAnswer.BreakOff)
        {
            await stream.WriteAsync("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 1000\r\n\r\n{ \"ver"u8.ToArray(), _end.Token);
            return;
        }
        if (answer == ServerAnswer.NeverEnding)
        {
            await stream.WriteAsync("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{ \"version\": \"3.0.0\", \"data\": ["u8.ToArray(), _end.Token);
            byte[] more = Encoding.UTF8.GetBytes(string.Concat(Enumerable.Repeat("{ \"id\": \"River\" }, ", 1_000)));
            while (true)
            {
                await stream.WriteAsync(more, _end.Token);
            }
        }
        (int code, byte[] body, string headers) = answer as ServerAnswer.Complete ?? UsualAnswer(request);
        string head = $"HTTP/1.1 {code} Answer\r\nContent-Type: application/json\r\nContent-Length: {body.Length}\r\nConnection: close\r\n{headers}\r\n";
        await stream.WriteAsync(Encoding.UTF8.GetBytes(head), _end.Token);
        await stream.WriteAsync(body, _end.Token);
    }

    private ServerAnswer.Complete UsualAnswer(SentRequest request)
    {
        if (Account is var (name, password) && request.Header("Authorization") != $"Basic {Convert.ToBase64String(Encoding.UTF8.GetBytes($"{name}:{password}"))}")
        {
            return new ServerAnswer.Complete(401, [], "WWW-Authenticate: Basic realm=\"packages\"\r\n");
        }
        byte[]? body = request.Target.StartsWith($"/{Key}/", StringComparison.Ordinal) ? BodyFor(request) : null;
        return new ServerAnswer.Complete(body is null ? 404 : 200, body ?? [], "");
    }

    private byte[]? BodyFor(SentRequest request)
    {
        JsonNode? json = request.Path.Split('/') switch
        {
            ["v3", "index.json"] => Index(),
            ["search"] => Search(request),
            ["registration", var name, "index.json"] => Registration(name),
            ["registration", var name, "page", _, _] => VersionsOf(name) is [_, ..] versions ? Page(versions, isWhole: true) : null,
            ["registration", var name, var file] => _packages.FirstOrDefault(package => package.LowerName == name && $"{package.LowerVersion}.json" == file) is { } found ? Leaf(found) : null,
            ["vulnerabilities", "index.json"] => new JsonArray(
                new JsonObject { ["@name"] = "base", ["@id"] = PlaceOf("vulnerabilities/base.json"), ["@updated"] = "2026-01-01T00:00:00Z" }),
            ["vulnerabilities", "base.json"] => Vulnerabilities(),
            ["flat", var name, "index.json"] when VersionsOf(name) is [_, ..] versions =>
                new JsonObject { ["versions"] = new JsonArray([.. versions.Select(package => JsonValue.Create(package.LowerVersion))]) },
            _ => null,
        };
        return json is not null ? Encoding.UTF8.GetBytes(json.ToJsonString()) : ContentFor(request.Path.Split('/'));
    }

    private byte[]? ContentFor(string[] path)
    {
        if (path is not ["flat", var name, var version, var file]
            || _packages.FirstOrDefault(candidate => candidate.LowerName == name && candidate.LowerVersion == version) is not { } package)
        {
            return null;
        }
        return file switch
        {
            "icon" => FileOf(package, "icon"),
            "readme" => FileOf(package, "README"),
            "license" => FileOf(package, "LICENSE"),
            _ when file == $"{name}.nuspec" => Encoding.UTF8.GetBytes(package.NuspecText),
            _ when file == $"{name}.{version}.nupkg" => package.ToArchive(),
            _ => null,
        };
    }

    private static byte[]? FileOf(MadePackage package, string name) =>
        package.Files.Where(file => Path.GetFileNameWithoutExtension(file.Path) == name).Select(file => file.Content).FirstOrDefault();

    private MadePackage[] VersionsOf(string name) => [.. _packages.Where(package => package.LowerName == name)];

    private JsonObject Index() => new()
    {
        ["version"] = "3.0.0",
        ["resources"] = new JsonArray([.. Resources.Select(resource => new JsonObject { ["@type"] = resource.Key, ["@id"] = resource.Value })]),
    };

    private JsonObject Search(SentRequest request)
    {
        string text = request.Query("q") ?? "";
        string? exactName = text.StartsWith("packageid:", StringComparison.OrdinalIgnoreCase) ? text["packageid:".Length..] : null;
        bool countsPrerelease = request.Query("prerelease") == "true";
        MadePackage[][] found =
        [
            .. _packages
                .Where(package => !package.IsHidden && (countsPrerelease || !package.Version.Contains('-')))
                .Where(package => exactName?.Equals(package.Name, StringComparison.OrdinalIgnoreCase) ?? package.Name.Contains(text.Trim(), StringComparison.OrdinalIgnoreCase))
                .GroupBy(package => package.LowerName)
                .Select(versions => versions.ToArray()),
        ];
        IEnumerable<JsonObject> part = found
            .Skip(int.Parse(request.Query("skip") ?? "0"))
            .Take(int.Parse(request.Query("take") ?? "20"))
            .Select(versions => With(versions[^1], new JsonObject
            {
                ["@id"] = PlaceOf($"registration/{versions[^1].LowerName}/index.json"),
                ["@type"] = "Package",
                ["registration"] = PlaceOf($"registration/{versions[^1].LowerName}/index.json"),
                ["versions"] = new JsonArray([.. versions.Select(package => new JsonObject
                {
                    ["version"] = package.Version,
                    ["downloads"] = 1,
                    ["@id"] = PlaceOf($"registration/{package.LowerName}/{package.LowerVersion}.json"),
                })]),
            }));
        return new JsonObject { ["totalHits"] = found.Length, ["data"] = new JsonArray([.. part]) };
    }

    private JsonObject? Registration(string name) => VersionsOf(name) is not [_, ..] versions ? null : new JsonObject
    {
        ["@id"] = PlaceOf($"registration/{name}/index.json"),
        ["count"] = 1,
        ["items"] = new JsonArray(Page(versions, isWhole: !HasSeparatePages)),
    };

    private JsonObject Page(MadePackage[] versions, bool isWhole)
    {
        JsonObject page = new()
        {
            ["@id"] = PlaceOf($"registration/{versions[0].LowerName}/page/{versions[0].LowerVersion}/{versions[^1].LowerVersion}.json"),
            ["count"] = versions.Length,
            ["lower"] = versions[0].LowerVersion,
            ["upper"] = versions[^1].LowerVersion,
        };
        if (isWhole)
        {
            page["parent"] = PlaceOf($"registration/{versions[0].LowerName}/index.json");
            page["items"] = new JsonArray([.. versions.Select(Leaf)]);
        }
        return page;
    }

    private JsonObject Leaf(MadePackage package)
    {
        string address = PlaceOf($"registration/{package.LowerName}/{package.LowerVersion}.json");
        string content = PlaceOf($"flat/{package.LowerName}/{package.LowerVersion}/{package.LowerName}.{package.LowerVersion}.nupkg");
        return new JsonObject
        {
            ["@id"] = address,
            ["catalogEntry"] = With(package, new JsonObject
            {
                ["@id"] = address,
                ["listed"] = !package.IsHidden,
                ["published"] = package.IsHidden ? "1900-01-01T00:00:00+00:00" : "2026-03-01T10:00:00+00:00",
                ["packageContent"] = content,
            }),
            ["listed"] = !package.IsHidden,
            ["packageContent"] = content,
            ["registration"] = PlaceOf($"registration/{package.LowerName}/index.json"),
        };
    }

    // The same weaknesses as in the entries of the versions, by the names of the packages.
    private JsonObject Vulnerabilities()
    {
        JsonObject known = [];
        foreach (MadePackage package in _packages)
        {
            if (JsonNode.Parse(package.Served)!["vulnerabilities"] is JsonArray vulnerabilities)
            {
                known[package.LowerName] = new JsonArray([.. vulnerabilities.Select(vulnerability => new JsonObject
                {
                    ["url"] = vulnerability!["advisoryUrl"]!.DeepClone(),
                    ["severity"] = int.Parse(vulnerability["severity"]!.GetValue<string>()),
                    ["versions"] = $"[{package.Version}]",
                })]);
            }
        }
        return known;
    }

    private JsonObject With(MadePackage package, JsonObject entry)
    {
        entry["id"] = package.Name;
        entry["version"] = package.Version;
        entry["authors"] = package.Authors;
        entry["description"] = package.Description;
        if (FileOf(package, "icon") is not null)
        {
            // A server gives a picture that lies in the package an address of its own.
            entry["iconUrl"] = PlaceOf($"flat/{package.LowerName}/{package.LowerVersion}/icon");
        }
        foreach ((string name, JsonNode? value) in JsonNode.Parse(package.Served)!.AsObject())
        {
            entry[name] = value?.DeepClone();
        }
        return entry;
    }
}
