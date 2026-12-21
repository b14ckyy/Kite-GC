# Log import problems

Find the heading that matches what you see. For the formats Kite imports and how an import works, see
**[Flight logbook → Importing logs](../guides/logbook.md#importing-logs)**.

## An INAV Blackbox log does not import, or the flight looks wrong

**What you see:** the import ends with an error, a log of the file is listed as failed, or the imported
flight has gaps or values that cannot be right.

**Cause:** in most cases the log itself is damaged. A flash chip or SD card that could not keep up with
the logging rate, a brown-out or a full memory leaves broken data in the file. Kite reads INAV logs with
its own decoder and refuses what it cannot read safely.

**Fix:**

1. **Look at the header.** Open the file in a text editor that handles large files (Notepad++ does). A
   Blackbox log starts with plain text lines that begin with `H `, the first one `H Product:…`, with the
   firmware version and the list of logged fields below it. Compare it with the header of a log that
   imports. If the header is missing, cut off or full of unreadable characters, the log is corrupt, and
   no decoder will read it.
2. **Lower the logging rate in INAV.** A Blackbox rate of **1/4** or **1/8** writes far less data and
   avoids most damaged logs.
3. **For a corrupt log, ask where INAV is supported** (the INAV Discord or its GitHub discussions):
   whether such a log can be rescued is a question about the firmware and the board, not about Kite.
4. **If the header is fine and Kite still fails,** please
   [report it](reporting-issues.md) with the log attached, and use the old decoder meanwhile (below).

## Workaround: the old Blackbox decoder (`KITE_BLACKBOX_LEGACY`)

**When to use it:** a new INAV version changed the log format and Kite's decoder does not read it yet,
or an intact log fails to import. Until a Kite update fixes it, Kite can read INAV logs with INAV's own
tool `blackbox_decode` instead. Desktop only.

Start Kite with the environment variable `KITE_BLACKBOX_LEGACY` set to `1`:

| System | How |
|---|---|
| **Windows** | In a terminal: `setx KITE_BLACKBOX_LEGACY 1`, then start Kite again. The setting stays until you remove it: `reg delete "HKCU\Environment" /v KITE_BLACKBOX_LEGACY /f` |
| **Linux** | In a terminal: `KITE_BLACKBOX_LEGACY=1 kite-gc` (portable copy: `KITE_BLACKBOX_LEGACY=1 ./kite-gc` in its folder) |
| **macOS** | In the Terminal: `KITE_BLACKBOX_LEGACY=1 "/Applications/Kite Ground Control.app/Contents/MacOS/kite-gc"` |

Started this way:

- **Settings → Data** shows a row **INAV Blackbox Decoder** with a **Download** button. Kite fetches
  `blackbox_decode` from INAV's releases the first time; **Update** gets a newer one after a new INAV
  version.
- Imports and the high-resolution replay of INAV logs use that tool. It loses some stretches of a
  flight after a flight-mode change that Kite's own decoder keeps, so go back to the normal start once
  the problem is fixed.

## Still stuck?

Attach the log file and a [diagnostic log](connection.md#getting-a-diagnostic-log) when you
[report the problem](reporting-issues.md).
