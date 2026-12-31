using System.Diagnostics;
using System.Text;
using System.Text.Json;

namespace RustyClock;

internal sealed record ClockSettings(bool Hour24, bool Seconds, bool AlwaysOnTop, bool Sound,
    bool Flash, bool Restore, int Snooze);
internal sealed record City(string Id, string Name, string Offset, string Time, string Day,
    int Second, string Difference);
internal sealed record Countdown(uint Id, string Label, int Seconds, long Remaining, string Time,
    string Button, string Detail);
internal sealed record Alarm(uint Id, string Label, string Zone, int Hour, int Minute, int Days,
    string Time, string Repeat, string? Next);
internal sealed record Alert(uint Id, string Label, string Kind, string Status, string When);
internal sealed record Workset(string Name, string[] Pages);
internal sealed record ClockView(City Primary, City[] Zones, int Shift, Countdown[] Timers, Alarm[] Alarms,
    Alert[] Alerts, bool Scheduled, long Elapsed, bool Running, long[] Laps, ClockSettings Settings,
    bool Saving, string? SaveError, string? AlertError);

internal sealed class ClockException(string message, bool disconnected = false) : Exception(message)
{
    public bool Disconnected { get; } = disconnected;
}

internal sealed class ClockClient : IAsyncDisposable
{
    private readonly SemaphoreSlim gate = new(1, 1);
    private readonly Process engine = new();
    private readonly CancellationTokenSource closing = new();
    private static readonly JsonSerializerOptions Json = new() { PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower };

    internal ClockClient(nint hwnd)
    {
        engine.StartInfo = new ProcessStartInfo(Path.Combine(AppContext.BaseDirectory, "clock-engine.exe"))
        {
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            StandardInputEncoding = new UTF8Encoding(false),
            StandardOutputEncoding = Encoding.UTF8,
            ArgumentList = { hwnd.ToString() }
        };
        try
        {
            engine.Start();
        }
        catch (System.ComponentModel.Win32Exception error)
        {
            engine.Dispose();
            throw new ClockException($"Cannot start the Rust engine. {error.Message}", true);
        }
    }

    internal async Task<T> ReadAsync<T>(object? request)
    {
        await gate.WaitAsync();
        try
        {
            if (closing.IsCancellationRequested)
                throw new ClockException("Clock has closed.", true);
            if (request is not null)
                await engine.StandardInput.WriteLineAsync(JsonSerializer.Serialize(request, Json));
            var line = await engine.StandardOutput.ReadLineAsync(closing.Token);
            if (line is null)
                throw new ClockException("The Rust engine stopped. Reopen Clock to reconnect.", true);
            using var response = JsonDocument.Parse(line);
            if (response.RootElement.TryGetProperty("error", out var error))
                throw new ClockException(error.GetString() ?? "Clock could not complete the request.");
            return response.RootElement.GetProperty("data").Deserialize<T>(Json)
                ?? throw new ClockException("Clock returned an empty reply.", true);
        }
        catch (Exception error) when (error is IOException or JsonException or OperationCanceledException)
        {
            throw new ClockException($"Clock engine connection lost. {error.Message}", true);
        }
        finally
        {
            gate.Release();
        }
    }

    public async ValueTask DisposeAsync()
    {
        closing.Cancel();
        await gate.WaitAsync();
        try
        {
            if (!engine.HasExited)
            {
                try { engine.StandardInput.Close(); }
                catch (IOException) when (engine.HasExited) { }
                await engine.StandardOutput.BaseStream.CopyToAsync(Stream.Null);
                await engine.WaitForExitAsync();
            }
            engine.Dispose();
            closing.Dispose();
        }
        finally
        {
            gate.Release();
        }
    }
}
