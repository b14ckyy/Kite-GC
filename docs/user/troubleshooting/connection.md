# Connection problems

Find the heading that matches what you see; each entry gives the cause and the fix. The entries run
from a port that is missing, through a link that connects but gets no data, to a link that drops.
For how the connection controls work in the first place, see the
**[Connecting guide](../guides/connecting.md)**.

## No COM port / serial device in the list

**Cause:** a charge-only cable, a missing USB-serial driver, the wrong entry, or (on Linux) no
permission to use serial devices.

**Fix:**

- **Plug the FC in directly** with a known-good **data** USB cable (some cables are charge-only) and
  wait a few seconds for the OS to enumerate it.
- **Install the USB-serial driver.** Boards using a CP210x or CH340 USB-to-serial chip need a one-time
  driver from the chip vendor (Silicon Labs / WCH). After installing it, unplug and replug the board.
- **Confirm it's the FC.** Open the port dropdown, unplug the board, reopen the list: the entry that
  disappears is your flight controller. Plug it back in and select that one.
- On **Linux**, your user must be allowed to use serial devices: add yourself to the `dialout` group
  (`sudo usermod -aG dialout $USER`) and log out/in once.

## "Port already in use" / access denied

**Cause:** a serial port can be open in **only one application at a time**. **INAV Configurator**,
**Mission Planner**, **QGroundControl** or another GCS still holds it, or a crashed app left a stale
connection.

**Fix:** disconnect in the other application first. A stale connection from a crashed app sometimes
needs a replug (or, rarely, a reboot) to release the port.

## It connects to the wrong thing / nothing happens

**What you see:** the handshake never completes, or the link connects but no data arrives.

**Cause:** the protocol or the baud rate doesn't match the flight controller. A wrong baud is the most
common "connects but no data" cause on serial links.

**Fix:**

- **Match the protocol to the firmware:** **MSP** for INAV, **MAVLink** for ArduPilot/PX4. Connecting
  with the wrong protocol won't handshake.
- **Check the baud rate.** Kite presets **115200** for MSP and **57600** for MAVLink. If you changed
  the FC's port speed, set the matching rate here.

## Bluetooth (SPP) won't connect

**What you see:** a classic-Bluetooth serial (SPP) link does not open, often with a "semaphore
timeout" (Windows error 121) on the first try.

**Cause:** the device is not paired, or the radio is still bringing the RFCOMM channel up: the very
first open can time out meanwhile. This is a known Bluetooth behaviour.

**What Kite already does:** on Windows a paired SPP device creates *two* COM ports, outgoing and
incoming; Kite **hides the incoming (server) one** automatically, so just pick the port it shows. After
a semaphore timeout Kite **retries the open automatically** (three attempts), so it usually succeeds on
the second try.

**Fix:**

- **Pair the device in the OS first.** It then appears as a normal COM port (Windows) or
  `rfcomm`/`tty` device (Linux).
- Make sure the device is **paired and in range**, and not connected in another app.
- Try connecting **once more**: a cold radio sometimes needs a moment.
- If another GCS (e.g. Mission Planner) *can* open the same port but Kite can't, grab the
  [log](#getting-a-diagnostic-log) and share it: it records the exact OS error and how each Bluetooth
  port was classified.

!!! note "BLE is different"
    The above is for **classic Bluetooth SPP** (a COM port). **Bluetooth Low Energy** adapters use the
    **BLE** transport instead — see the [Connecting guide](../guides/connecting.md#ble-bluetooth-low-energy).

## A network (TCP/UDP) link gets no data

**Cause:** the host, port or protocol doesn't match the other end, the endpoint isn't running or
reachable, or on UDP another program already holds the port.

**Fix:**

- **Host and port** must match your endpoint. Kite's default follows the protocol and the transport
  (**MAVLink** UDP 14550 or TCP 5760, **MSP** TCP 5761); a simulator or router may use something else
  (e.g. a second **SITL on 5762**).
- Make sure the bridge/router/simulator is actually **running and reachable** (firewall, same
  network), and that the **protocol** matches what it speaks.
- **UDP: is another program already listening on that port?** A second ground station (Mission
  Planner on `14550`, for example) holds the port, so the vehicle's telemetry goes to it, not to Kite.
  Kite then listens on the port **plus 10000** instead (`24550`), and the failed handshake says which
  port was busy. Close the other program's UDP connection, or point the vehicle (or the other
  program's MAVLink forward) at a port Kite can own. See
  **[Connecting → TCP and UDP](../guides/connecting.md#tcp-and-udp-network-links)**.

!!! tip "`read 0 bytes … parser errors=0` in the log"
    A MAVLink handshake timeout that reports **0 bytes read and 0 parser errors** means *nothing arrived
    at all* — it is never a baud, dialect or framing problem. Look at the source and the network, not at
    Kite's decoding.

### No data from an ELRS backpack (MAVLink over WiFi)

**What you see:** an ExpressLRS TX backpack forwarding MAVLink over UDP connects, but the handshake
times out having read **0 bytes**.

**Cause:** the backpack has three settings that must all line up; any one of them missing gives this
symptom.

**Fix:**

- **Set Telemetry to WiFi from the handset**, under the ELRS **Backpack** menu. Enabling WiFi manually
  (*WiFi Connectivity → Enable Backpack WiFi*) starts **firmware-update mode**, which does *not*
  forward MAVLink.
- **Re-check the MAVLink ports after switching modes.** Changing the backpack's telemetry mode can
  reset its **Send Port** and **Listen Port** to `0`, which silently forwards nowhere. Open the
  backpack's web page, set both back to **14550**, and **Save Configuration**.
- **Use the right address.** `10.0.0.1` is the backpack's own access-point address. If the backpack
  joins your home network instead (STA mode), use the **LAN IP it was given** by your router.

The backpack won't send anything until it knows where to send: its page shows **GCS IP: IP UNSET**
until a ground station speaks to it first. Kite's initial GCS **HEARTBEAT** is what sets it, so simply
pressing **Connect** is enough; there's nothing to configure on Kite's side.

!!! note "Checking the backpack directly"
    Most backpack firmware exposes its state as JSON at `http://<backpack-ip>/mavlink`. A healthy,
    forwarding backpack reports `"enabled":true`, non-zero `listen`/`send` ports, a climbing
    `packets_down`, and a real address in `ip.gcs` once a GCS has connected — a quick way to tell a
    backpack problem from a Kite problem.

## The link drops shortly after connecting

**Cause:** usually power or a marginal cable or radio link.

**Fix:**

- **Power.** A board running only off USB may brown out when GPS/peripherals draw current: power the
  craft from its normal supply (**props off** on the bench).
- **Cable / radio quality.** A marginal USB cable or a weak Bluetooth/telemetry link causes dropouts;
  try a different cable or move closer.

## The status bar shows "Reconnecting…"

**Cause:** this is not a dropped connection: the aircraft has sent nothing for three seconds (five on a passive telemetry link) while the
link itself is still open, typically a radio hole. Kite keeps the link and switches back by itself once
data arrives (details per link type: [Connecting → When the link goes quiet or
breaks](../guides/connecting.md#when-the-link-goes-quiet-or-breaks)).

**Fix:** if it stays there, the data path is broken somewhere between the flight controller and Kite:
check the radio link, the bridge, or the flight controller itself.

## Getting a diagnostic log

Kite writes a plain-text log you can hand back when something won't connect.

1. Open **Settings → Data → Diagnostics**.
2. Set **Log Level** to **Debug (verbose)** to capture the full connection sequence (the Bluetooth
   diagnostics are recorded even at the default **Warnings** level).
3. Reproduce the failed connection.
4. Click **Log File → Open Folder** and grab the log (on Android, iPhone and iPad **Share log file**, pick
   the day, share it to mail or a messenger).

The log lives in your app-data folder:

| | Location |
|---|---|
| **Windows** | `%APPDATA%\kite-gc\` |
| **Linux** | `~/.local/share/kite-gc/` |
| **macOS** | `~/Library/Application Support/kite-gc/` |
| **Portable** | `data\` (next to the executable) |
| **Android** | App-private storage — no file manager or USB connection can reach it. Use **Settings → Data → Diagnostics → Share log file**: pick the day, share it to mail or a messenger. |
| **iPhone / iPad** | The app's sandbox (`Library/Application Support/kite-gc/`) — the Files app cannot reach it. Use **Settings → Data → Diagnostics → Share log file**: pick the day, share it to mail or a messenger. |

Kite writes **one file per day**, `kite-gc-YYYY-MM-DD.log`, appending each session under a header block
and keeping the last **30 days** (older files are pruned on startup), so a failure you only notice after
restarting Kite isn't lost. **Log File → Open Folder** takes you straight there; on Android, iPhone and
iPad **Share log file** lists the same day files, newest first, so you can pick yesterday's. Unexpected
errors in Kite's interface itself are written to the same log (unless **Log Level** is **Off**).

A log file stops at **50 MB**. Should a day's file ever reach that, it is kept as it is and the log
continues in a second file for that day, `kite-gc-YYYY-MM-DD-2.log` (shown as the date with **(2)** in
the **Share log file** list). That second file starts over each time it reaches 50 MB too, so it always
holds the latest lines. A log that large means something repeats without end: send both files with your
report, the first shows how it began.

!!! tip "Sharing a log"
    The log contains port names and firmware/version strings but no personal data. Attach it to a
    GitHub issue or the relevant chat when reporting a connection problem — it usually pinpoints the
    cause immediately.
