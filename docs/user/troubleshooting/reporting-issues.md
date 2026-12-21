# Reporting a problem

Found a bug, or something not working as described? Reports are very welcome — a good one gets it fixed
much faster. Kite is developed openly on GitHub:

[:material-github: Open an issue on GitHub](https://github.com/b14ckyy/Kite-GC/issues){ .md-button }
[:fontawesome-brands-discord: Ask in #help on Discord](https://discord.gg/3FM7EWhkg9){ .md-button }

## Before you file

- **Not sure it's a bug?** Ask in `#help` on the [Kite Discord](https://discord.gg/3FM7EWhkg9) first (English) —
  a quick answer is often all it takes, and a confirmed bug becomes an issue from there.
- **Check the troubleshooting pages** — many common snags are covered under
  **[Connection](connection.md)**, **[Video](video.md)** and **[RC control](rc-control.md)**.
- **Search existing issues.** Someone may have already reported it; adding your details to an open issue
  is more useful than a duplicate. If it's there, a 👍 or a comment with your specifics helps.
- **Try to reproduce it.** A problem you can trigger on demand is far easier to fix than a one-off.

## What to include

The more of this you provide, the quicker it can be diagnosed:

1. **A clear description** — what went wrong, in one or two sentences.
2. **Expected vs. actual** — what you thought would happen, and what actually did.
3. **Steps to reproduce** — numbered, from a known starting point, so someone else can follow them:
   ```
   1. Connect to INAV over USB serial
   2. Open the Mission planner
   3. Click "Download" …
   4. → the app shows X instead of Y
   ```
4. **Your environment:**
    - **Kite version** (under **About** in Settings; on the desktop also in the top bar when the
      window is wide enough).
    - **Operating system** and version (Windows / Linux / macOS / Android / iOS / iPadOS, and which).
    - **Autopilot and firmware version** — INAV / ArduPilot / PX4 and the exact version.
    - **Connection type** — USB serial, Bluetooth (SPP / BLE), TCP or UDP.
5. **Screenshots or a short screen recording** — especially for anything visual (map, widgets, 3D).
6. **The diagnostic log** — see below.

## Attach a diagnostic log

The log usually pinpoints the cause. To capture a good one:

1. Open **Settings → Data → Diagnostics** and set **Log Level** to **Debug (verbose)**.
2. **Reproduce** the problem.
3. Click **Open Folder** and attach the log file to the issue (on Android, iPhone and iPad **Share log
   file** → pick the day → send it to mail or a messenger, then attach it).

The log locations and what the file contains (port names and firmware strings, but no personal data) are
listed under **[Connection → Getting a diagnostic log](connection.md#getting-a-diagnostic-log)**.

## Advanced: the Debug Monitor (`--debug`)

When a log is not enough, we may ask you to start Kite with the **Debug Monitor**. It shows live what
Kite sends and receives (link traffic, telemetry rates, video statistics and more) and is hidden in a
normal start. Kite on the desktop shows it when it is started with the option `--debug`:

| System | How to start Kite with `--debug` |
|---|---|
| **Windows**, installed | Copy Kite's shortcut, open its **Properties** and add ` --debug` at the end of **Target**, after the closing quotation mark. Start Kite with that shortcut |
| **Windows**, portable | In the folder of the portable copy, in a terminal: `.\kite-gc.exe --debug` |
| **Linux** | In a terminal: `kite-gc --debug` (portable copy: `./kite-gc --debug` in its folder) |
| **macOS** | In the Terminal: `open -a "Kite Ground Control" --args --debug` |

Started this way, Kite:

- shows a **🔧 Debug** button in the status bar, which opens the Debug Monitor, and a few more
  developer tools in the interface that you can ignore;
- writes the diagnostic log at **Debug (verbose)** from the very first line, whatever **Log Level**
  is set to, so problems during start-up are in the log as well.

Close Kite and start it the normal way to get back. Android, iPhone and iPad have no such option.

!!! tip "One problem per issue"
    If you've hit several unrelated things, file them separately — each gets tracked and fixed on its own.
