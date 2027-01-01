<p align="center"><img src="docs/images/banner.svg" width="100%" alt="Rusty Clock: Track time with alarms, timers and a stopwatch"></p>
<h1 align="center"><img src="docs/images/icon.svg" width="40" height="40" align="middle" alt=""> Rusty Clock</h1>
<p align="center">
  <a href="https://github.com/rusty-win-tools/Clock/actions/workflows/windows.yml"><img src="https://github.com/rusty-win-tools/Clock/actions/workflows/windows.yml/badge.svg?branch=main" alt="Windows CI and release"></a>
  <a href="https://github.com/rusty-win-tools/Clock/actions/workflows/security.yml"><img src="https://github.com/rusty-win-tools/Clock/actions/workflows/security.yml/badge.svg?branch=main" alt="Repository security"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>
<p align="center"><a href="#windows-downloads">Install</a> &middot; <a href="#use-clock">Use Clock</a> &middot; <a href="#keyboard-shortcuts">Shortcuts</a> &middot; <a href="#timekeeping-and-privacy">Privacy</a> &middot; <a href="#build-from-source">Build</a> &middot; <a href="https://github.com/rusty-win-tools/Clock/blob/main/docs/images/icon.ico?raw=true">Windows icon</a></p>

An offline Windows clock with a live dial, world times, alarms, independent countdowns and a lap stopwatch.

## Windows downloads

Choose the download that matches **Settings > System > About > System type**. No GitHub account is required.

| Your PC | Installer | Portable |
| --- | --- | --- |
| Intel or AMD (x64) | [Install x64](https://github.com/rusty-win-tools/Clock/releases/latest/download/Clock-windows-x64.msi) | [x64 ZIP](https://github.com/rusty-win-tools/Clock/releases/latest/download/Clock-windows-x64.zip) |
| Windows on Arm (ARM64) | [Install ARM64](https://github.com/rusty-win-tools/Clock/releases/latest/download/Clock-windows-arm64.msi) | [ARM64 ZIP](https://github.com/rusty-win-tools/Clock/releases/latest/download/Clock-windows-arm64.zip) |

- **Installer:** Close the app before updating. Run the MSI, then open **Rusty Clock** from Start. It installs for your account only. Uninstall in **Settings > Apps** without removing your data or portable copies.
- **Portable:** Extract the **entire ZIP** into a new folder and run `Clock.exe`. Keep `clock-engine.exe`, the runtime, resources and subfolders together.

Both formats contain the WinUI 3 app, its local Rust engine, .NET and the Windows App SDK.
`Clock.exe` alone is not a portable copy. To check the download in PowerShell, run
`Get-FileHash .\Clock-windows-x64.msi -Algorithm SHA256`, replacing the filename with your MSI or ZIP.
Compare the hash with the entry in [SHA256SUMS.txt](https://github.com/rusty-win-tools/Clock/releases/latest/download/SHA256SUMS.txt) from the same release.

Use Windows 10 or 11 with a working graphics driver. No administrator account or sign-in is needed.

**Keep Clock open and Windows awake for alerts.** Minimizing is fine. Closing Clock stops the scheduler; it cannot wake a sleeping PC or notify you while closed. This is not a guaranteed or safety-critical alarm.

## Use Clock

- **World clock** — select **Add city** and search by IANA region or city, such as `New York` or `Asia`. Use **Main** or the city menu's **Show on main clock** to change the dial. The comparison slider previews other hours on the cards without changing the main clock, alarms or Windows time. **Now** resets the preview.
- **Alarms** — add a label, time and zone. Choose once, a preset or individual weekdays. Review the next local occurrence before saving. Turn an alarm off or edit it to clear its pending alert. Removing a world clock does not remove alarms in that zone.
- **Timers** — click a preset to start immediately or add a labeled countdown from one second to `99:59:59`. Pause, resume, reset and restart timers independently. Editing a timer resets it.
- **Stopwatch** — start, pause and record laps. The newest split appears first with its total elapsed time. **Copy laps** puts tab-separated results on the Windows clipboard. Reset clears all laps after confirmation.
- **Mini** — choose a world clock, timer or stopwatch in the smaller window. Enable **Keep Mini on top** in Settings if desired.
- **Settings** — choose 12/24-hour display, seconds and snooze length. Due items appear in the app with **Dismiss** and **Snooze**. Windows sound, taskbar flashing and restoring the minimized window are separate opt-ins, off by default. A sound plays once per due group, subject to the Windows sound scheme, audio device and volume.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+1` through `Ctrl+5` | World clock, alarms, timers, stopwatch, settings |
| `Ctrl+N` / `Ctrl+Enter` | Add a clock, alarm or timer / save an alarm or timer |
| `Space` / `L` / `R` | Start or pause / lap / confirm reset in the full stopwatch view |
| `Ctrl+M` / `Esc` | Toggle Mini / return to full view from Mini |
| `Ctrl+B` | Toggle the sidebar |

## Timekeeping and privacy

Clock uses Windows time and local-zone rules. Named zones use bundled IANA data; update the app for rule changes. Alarms skip nonexistent times during a forward clock change and use the first occurrence of a repeated time. Each recurring alarm keeps one outstanding alert.

While running, elapsed clocks use a monotonic time source rather than rendered frames. Across restarts, stored timestamps account for time away: running timers and the stopwatch continue, paused values stay fixed. Changing the system clock while the app is closed can affect elapsed time. On reopening, past deadlines appear as **missed** without replaying sounds. Use the header to review or clear missed and snoozed items.

Except for optional app update checks, Clock makes no network requests, installs no service and does not run at sign-in. Settings, zones, alarms, timers and laps are saved locally, unencrypted, under `%LOCALAPPDATA%\Rusty\Clock.WinUI`. Back up `clock.json` with the app closed. If it cannot be read, fix the file or move it aside and retry. A failed save can be retried before closing. Limits: 32 saved zones, 64 alarms, 64 timers and 1,000 laps.

## App updates

**App updates > Check for updates** compares this copy with the latest stable release on GitHub.
Turn on **Check automatically** for daily checks while the app is open and an in-app notice for each new version.
Checks are optional and off by default. They request only this app's public release address, never upload
your files or install anything. Check preferences and results are saved locally.

## Worksets and offline guide

Open **Worksets** from the sidebar or press **Ctrl+Alt+J**. Search page names,
saved worksets and the built-in guide. Press Enter to open the first matching page.
Choose **Build**, add pages in the order you use them, rearrange the steps and
save a named workset. Reopen it under **Saved** and choose a step to go there.
Press **Ctrl+Alt+J** again to pick up at the next step. A step changes the view;
it never automatically runs a command. Up to 24 worksets are stored locally in
`worksets.txt` alongside appearance settings.

## WinUI 3 and local builds

Clock uses C# and WinUI 3 for the window, controls and dialogs. A private Rust process handles time zones, scheduling, stopwatch state, Worksets and file storage. It exits when the window closes. The WinUI 3 app uses `%LOCALAPPDATA%\Rusty\Clock.WinUI`, separate from the classic Clock profile.

With the .NET 10 SDK, Windows App Runtime 2, Rust on PATH and the MSVC tools below, build from the repo root:

```powershell
dotnet build .\winui\RustyClock.csproj -c Release -r win-x64 -p:Platform=x64
cargo test --locked --no-default-features --features winui
```

Open `Clock.exe` in the reported build directory. Keep its `clock-engine.exe` and other output files together. Use `win-arm64` with the matching ARM64 toolchain for Windows on Arm.

For a self-contained build, run `.\release.ps1` from the repository root.
It checks the Rust engine, publishes the WinUI project and verifies the ZIP
under `dist`. The root Cargo project also contains the classic interface.
GitHub Actions builds x64 and ARM64, checks the installers against the ZIPs,
and publishes both formats and checksums only for the PR merge at the tip of `main`.

## Build from source

Use PowerShell 7, stable Rust for MSVC, Visual Studio Build Tools with C++ and the Windows SDK. Install the matching Rust targets and MSVC libraries for each architecture. Fetching Cargo dependencies for the first build requires network access.

```powershell
cargo test --locked
.\release.ps1 -Architecture x64
.\release.ps1 -Architecture arm64
```

The script checks formatting, tests and linting and writes the self-contained WinUI ZIP under `dist`. Run cross-compiled tests on the target architecture. Unit tests use synthetic clocks; they do not change Windows time or play alerts.

### Build the Windows installer

From the repository root in PowerShell 7.3 or later, with the .NET 10 SDK:

```powershell
.\release.ps1 -Architecture x64
.\installer\build.ps1 -Architecture x64
```

Use `arm64` in both commands for Windows on Arm. The installer script restores WiX 5.0.2
in a temporary folder and checks every installed file against the ZIP before writing
the MSI to `dist`.
