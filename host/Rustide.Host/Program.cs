using System.Text;
using Rustide.Host;
using Rustide.Host.Protocol;

// Standard output carries protocol lines and nothing else. Everything else that writes to the console, such as MSBuild
// or a library, goes to standard error instead.
Stream protocolOutput = Console.OpenStandardOutput();
Console.SetOut(Console.Error);

using StreamReader input = new(Console.OpenStandardInput(), new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), detectEncodingFromByteOrderMarks: false);
HostSession session = new(input, new MessageWriter(protocolOutput), Console.Error);
await session.RunAsync();
return 0;
