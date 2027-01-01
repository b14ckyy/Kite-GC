# Connecting

This page covers every way Kite can link to an aircraft. For the first USB connection, the
**[first-connection walkthrough](../getting-started/first-connection.md)** is the short version.

The connection controls sit on the right of the **top bar** while no aircraft is connected. Once
connected, they give way to the link status and a **Disconnect** button.

![The connection controls in the top bar](../assets/getting-started/connection_bar_main.webp)
/// caption
The connection controls: **protocol**, **transport**, and the transport-specific fields, then **Connect**.
///

!!! note "On a phone"
    The phone layout has no connection bar: tap the **🔗 chain-link** button at the top right of the
    map. The pop-out holds the same controls plus the **Relay** button. A fresh install on a phone or
    tablet starts on **MAVLink** over **UDP** port `14550`, the usual Wi-Fi telemetry setup.

![The connection pop-out on a phone](../assets/guides/connecting/phone_connection_popout.webp)
/// caption
The connection pop-out on a phone, here set to MSP over TCP, with the **Relay** button beside it.
///

## Protocol and transport

Every connection is two independent choices: the **protocol** is the language the link speaks, the
**transport** is how the bytes travel. Any combination works: MSP over Bluetooth, MAVLink over TCP,
passive telemetry over a serial adapter.

| Protocol | Use it for | Direction |
|---|---|---|
| **MSP** | INAV flight controllers (7.0+), e.g. over USB or a Bluetooth module | two-way, Kite polls the FC |
| **MAVLink** | ArduPilot (4.1+) and PX4, e.g. over a SiK radio or a Wi-Fi bridge; **INAV 10.0+** on a MAVLink-only link, see [INAV over MAVLink](#inav-over-mavlink-mspmav) | two-way |
| **Telemetry** | a one-way downlink (SmartPort, CRSF, LTM, MAVLink), see [Passive telemetry](#passive-telemetry-listen-only) | **receive only**, Kite never transmits |

| Transport | Fields | Use it for |
|---|---|---|
| **Serial** | port, baud | a USB cable, a paired Bluetooth SPP (classic) module |
| **TCP** | host, port | a SITL simulator, a companion computer, a Wi-Fi/serial bridge, a MAVLink router |
| **UDP** | host, port | the same, and telemetry that is pushed to Kite (port `14550`) |
| **BLE** | device list (live scan) | BLE-to-serial adapters; a radio with Bluetooth telemetry |

Android offers **Serial** for a USB cable on an OTG adapter. **iPhone and iPad have no Serial
transport**; use BLE, TCP or UDP there.

![The transport dropdown](../assets/guides/connecting/transport_dropdown.webp)
/// caption
The transport dropdown: **Serial**, **TCP**, **UDP**, or **BLE**.
///

## Serial (USB & Bluetooth SPP)

Serial is the default on the desktop and covers both **USB cables** and **Bluetooth SPP** COM ports.

1. **Transport** → **Serial**.
2. **Port**: pick it from the list. The list refreshes by itself, and a freshly plugged-in board is
   selected automatically. Not sure which port is yours? Open the list, unplug the board, open it
   again: the entry that vanished is it. On Android, pick Kite in the dialog Android shows when you plug
   the cable in.
3. **Baud rate**: preset with the protocol, **115200** for MSP and **57600** for MAVLink. Change it
   only if your FC or link uses another rate. Available: 9600, 19200, 38400, 57600, 115200, 230400,
   460800, 921600.
4. **Connect**.

!!! tip "Port already in use"
    A serial port can be open in **one** application at a time. If INAV Configurator, Mission Planner
    or another GCS holds the same port, close that connection first.

!!! note "RadioMaster AX12"
    On the AX12 transmitter Kite talks to the built-in ELRS module directly, without a cable or a Wi-Fi
    bridge. Choose **Serial** and the port **`/dev/ttyS1` — Internal UART (ELRS module)**; this sets
    the baud rate to **460800**, the rate the module runs at. If yours is set differently, change it
    afterwards. Kite always uses the phone layout on this device.

### Bluetooth SPP ports

A paired Bluetooth SPP device shows up as a normal COM port (Windows) or `rfcomm`/`tty` device (Linux).
On Windows Kite recognises these ports:

- **Only the outgoing port is listed.** The incoming (local-server) port a pairing also creates is
  hidden, so there is no guessing which of the two to use.
- **You can name it.** A port shown as just `COM7 — Bluetooth` can be renamed with the ✎ button next
  to it; the name is remembered per port (`COM7 — My Wing`).

!!! warning "First connection over Bluetooth fails with a timeout?"
    The very first open of a Bluetooth SPP link can fail with a Windows *“semaphore timeout”* (error
    121) while the radio brings the channel up. Kite retries the open automatically. If it still fails,
    see **[Troubleshooting → Connection](../troubleshooting/connection.md)**.

## TCP and UDP (network links)

1. **Transport** → **TCP** or **UDP**.
2. **Host**: the IP address to reach, e.g. the bridge's LAN address. Left empty (shown as a faded
   `localhost`), Kite connects to this device itself (`127.0.0.1`), which is what a local simulator
   needs. **TCP**
   needs an IP address (or `localhost`); **UDP** also takes a host name.
3. **Port**: Kite fills in the usual one and changes it with the protocol and transport.
4. **Connect**.

| Protocol | Transport | Default port | Typical use |
|---|---|---|---|
| **MAVLink** | **UDP** | `14550` | the standard MAVLink GCS port |
| **MAVLink** | **TCP** | `5760` | ArduPilot SITL |
| **MSP** | **TCP** | `5761` | INAV SITL |
| **MSP** | **UDP** | `14550` | no standard MSP port exists, only a starting point |

- **A port you type yourself** (a second SITL on `5762`, say) stays when you change protocol or
  transport, and across restarts. Type the standard port again and it follows the selectors once more.
  **Telemetry** has no port of its own and leaves the port alone.
- With **Default Protocol** pinned under
  **[Settings → Interface → UI](../reference/settings.md#ui)**, the port follows that protocol at
  startup.
- **Match the protocol** to the other end: **MAVLink** for an ArduPilot/PX4 simulator or router, **MSP**
  for an MSP-over-TCP bridge.

**On UDP, Kite listens on the port it targets**, so a vehicle or bridge that pushes its telemetry
there reaches it. Kite answers every sender it has heard in the last ten seconds, so several SITL
instances or bridges sharing one port all get its messages.

If **another program already listens on that port** (Mission Planner on `14550`, for example), Kite
listens on the port **plus 10000** instead (`24550`), or on a random free port if that one is taken
too; the port stays the same on every reconnect, so a relay that streams to Kite finds it again.
Telemetry sent to the original port still lands in the other program: if the handshake fails, the
error names the busy port. Close the other program's UDP connection, or point the vehicle (or the
other program's MAVLink forward) at a port Kite can own.

![The host and port fields for a network link](../assets/guides/connecting/network_fields.webp)
/// caption
With TCP or UDP selected, the port fields become a **host** and a **port**.
///

### Recent connections

With TCP or UDP selected, a button with a clock symbol sits next to the transport dropdown. It opens a list of the
last five hosts and ports that connected successfully, newest first. Pick one to fill in host and port, then press
**Connect**. TCP and UDP each keep their own list; the protocol makes no difference, so an address that served
MAVLink yesterday is offered for MSP as well. The short tag in front of an entry is a reminder of what answered
there at the last connection: INAV, ARDU, PX4, MAV for another MAVLink autopilot, or TLM for passive
telemetry. Picking the entry does not change the protocol.

## BLE (Bluetooth Low Energy)

For BLE-to-serial adapters, the same kind INAV Configurator supports.

1. **Transport** → **BLE**. Kite starts scanning at once.
2. Pick your device from the live list: name, matched profile and signal strength, e.g.
   `SpeedyBee — SpeedyBee Type 2, -67 dBm`. Some adapters show up only after a moment.
3. **Connect**.

Recognised profiles: **CC2541-based**, **Nordic NRF (NUS)**, **SpeedyBee Type 1** and **SpeedyBee
Type 2**. A device with a name but no known profile is listed as **Unknown** and can still be tried:
the profile is matched during the connection. Known profiles come first, then by signal strength.

With the **Telemetry** protocol a BLE device needs none of these profiles: Kite takes every
notification the device sends. That is how a radio whose Bluetooth is set to telemetry (a FrSky radio
on ETHOS, for example) is connected.

![The BLE device list during a scan](../assets/guides/connecting/ble_device_list.webp)
/// caption
The live BLE scan: each device shows its name, matched profile, and signal strength.
///

## After you connect

- The top bar shows arming readiness, sensor health, battery and link quality; the widgets start
  updating, and the aircraft appears on the map once it has a GPS fix. **≡ Raw** opens the
  [raw telemetry](telemetry-and-display.md#raw-telemetry) (not on the phone).
- **INAV** links, including INAV over MAVLink (**MSP/MAV**), download the safe-home / autoland
  configuration and, on INAV 8.0+, the geozones. **ArduPilot / PX4** links download the geofence and
  rally points.

## Reconnecting

Kite remembers the last **protocol, transport, port / host, baud and BLE device**, so reconnecting is
usually one click on **Connect**. If you always fly the same link, pin **Default Protocol** under
**[Settings → Interface → UI](../reference/settings.md#ui)**; it then wins on every launch. **Last
used** keeps the behaviour above.

### Disconnecting during a recorded flight

While the aircraft is armed and a flight is being recorded, **Disconnect** opens **Disconnect while
recording?** with the flight's duration so far. Use it to change the port or switch to another link
mid-flight:

| Choice | What happens |
|---|---|
| **Stay Connected** | nothing, the link stays |
| **Discard** | asks once more, then deletes the recording |
| **Save Incomplete** | stores the flight as it is in the logbook |
| **Continue on Reconnect** | keeps the recording open; **Recording paused — connect to the aircraft to continue the recovered flight.** stays on screen. Is the aircraft still armed when you connect again, the flight goes on in the same recording; otherwise it ends there with the usual end-of-flight summary |

### When the link goes quiet or breaks

A link that goes quiet is **not** dropped; Kite keeps it and picks up as soon as data arrives again.

| What happens | What Kite does |
|---|---|
| MSP or MAVLink: no data for **3 seconds** | status bar shows **Reconnecting…** (amber dot), the link stays open |
| passive SmartPort, CRSF, LTM or MAVLink: no data from the flight controller for **5 seconds** | the same, even while the receiver keeps sending its own link data |
| a link that had delivered data is silent for **5 seconds** | a red **Telemetry lost** line with a running timer is pinned below the [system messages](telemetry-and-display.md#system-messages), whatever **System Messages** is set to, with an alarm tone every minute; on the phone the dot of the **🔗** button turns amber. It stays until data returns or you disconnect |
| a **TCP or Bluetooth connection breaks** (bridge or module restarted, out of range for a while) | Kite connects to the same address or device again in the background, every few seconds, and carries on |
| the **transport is lost**: USB cable unplugged, Bluetooth switched off, no network left to reach the address, or a TCP connection that breaks before any data arrived | the connection ends. If a flight was being recorded, **Device connection lost** asks what to do with it: **Discard**, **Save Incomplete** or **Continue on Reconnect** |

## INAV over MAVLink (MSP/MAV)

Some radio links carry only MAVLink: ELRS or mLRS in MAVLink mode, SiK radios, a MAVLink Wi-Fi bridge.
From **INAV 10.0** the flight controller carries MSP inside the MAVLink stream, and Kite uses it
automatically.

1. Connect with the **MAVLink** protocol, as for ArduPilot.
2. Kite recognises INAV during the handshake and checks for the MSP tunnel: up to two seconds, on a
   slow link up to ten. When it answers, the connection status shows **MSP/MAV**, and UAV Info shows
   the INAV version, board, craft name and the badge **MSP over MAVLink**.

| Over MSP/MAV | |
|---|---|
| **Works as over MSP** | mission upload and download (including EEPROM and multi-mission), safe homes, geozones, craft name, flight statistics. Telemetry itself still comes over MAVLink |
| **Not available** | RC control from Kite, ADS-B from the flight controller's own receiver, and the INAV details that need MSP polling (mode boxes, arming-blocked reasons, sensor status); their badges in UAV Info show *Not available over MSP/MAV* |

What the INAV side needs: firmware **10.0 or newer**, a serial port with the **MAVLink telemetry**
function, `mavlink_version` left at 2 (the default), and a board with more than 512 KB of flash (F722
and F411 boards have no MAVLink). Nothing needs to be enabled in the CLI.

**On a slow link** (a radio with a small uplink, such as ELRS in MAVLink mode) Kite gives the tunnel
more time: connecting takes noticeably longer, and so do mission and safe-home transfers. After saving
geozones on such a link, Kite reports the flight controller's restart as done once the restart request
was acknowledged; it does not watch the restart itself.

!!! note "INAV before 10.0 over MAVLink"
    An older INAV has no MSP tunnel, so Kite only gets what INAV's MAVLink emulation delivers. That
    works on a **best-effort** basis and is **not officially supported**. For INAV before 10.0 the
    supported link is **MSP**.

!!! note "Large replies on INAV 10.0.0-RC1"
    RC1 has a firmware bug that drops parts of long tunnel replies on a hardware UART (small ones such
    as mission waypoints are fine): an affected request times out after a few seconds. It is fixed in
    the INAV `maintenance-10.x` branch.

## Passive telemetry (listen-only)

With the **Telemetry** protocol Kite monitors a one-way downlink **without ever transmitting**: a
SmartPort or CRSF line off your receiver, a ground-side TX module, or a one-way MAVLink downlink.
Use it when you have no full control link, or do not want one. Kite detects the format by itself:

- **FrSky SmartPort**
- **TBS Crossfire (CRSF)**
- **LTM** (Light Telemetry)
- **MAVLink**: decoded without a heartbeat or any data request from Kite. With several vehicles on
  the link, Kite follows the flight controller whose heartbeat arrives first

There is no handshake: Kite decodes as soon as frames arrive, and the connection status shows the
detected format once it locks. On **Serial**, set the **baud rate to match the telemetry source**
(SmartPort and CRSF have their own rates); it is not detected. **RC control** is unavailable, its tool
is hidden. **Flight recording works**: arming and disarming come from the telemetry, so the flights
land in your **[logbook](logbook.md)** like any other.

**ArduPilot passthrough.** An ArduPilot flight controller can send its telemetry as passthrough packets
inside SmartPort or CRSF. Kite decodes the ArduPilot flight mode, armed state, EKF status, status
messages and current waypoint; the status box then shows **MAVLink** next to the carrier protocol.

**Altitude reference.** What the received altitude is measured from depends on the format:

| Format | Altitude |
|---|---|
| **SmartPort**, **MAVLink** | above sea level |
| **CRSF** with the 3-byte barometer frame (INAV with `crsf_use_legacy_baro_packet` off, ArduPilot) | above sea level, from the GPS frame |
| **CRSF** otherwise, and **LTM** | relative to the arming point. The 4-byte barometer frame (PX4, ELRS receivers with a barometer) gives only the vertical speed |

For the relative case, Kite takes the terrain height under the aircraft as the reference when it arms
on the ground with a GPS fix. If the vehicle stands still at the arm and its altitude is within 20 m of
the terrain height (PX4 over CRSF, INAV without a barometer), Kite takes the altitude as above sea level
after all. Without a reference (connected after the arm, or armed in the air) **Live AGL** shows N/A
and the 3D map uses the altitude as received. A recorded flight keeps the reference it was flown with.

!!! note "A FrSky radio in trainer mode"
    A FrSky radio whose Bluetooth is set to **trainer** sends stick data, not telemetry. Kite
    recognises that on a BLE link, closes the link and, on the desktop with RC control enabled, offers
    the radio as an input for **[RC control](rc-control.md#a-frsky-radio-over-bluetooth)**. For
    telemetry, switch the radio's Bluetooth to telemetry.

## Platform notes

!!! note "Android: the link keeps running in the background"
    While Kite is connected, Android shows a notification with the aircraft, battery, flight mode and
    distance to home (Android 13+ asks for permission on the first connect; refusing only hides the
    notification). Minimising Kite or switching apps keeps telemetry, the flight recording and the
    track running. **Switching the screen off is not covered**: the link may drop, and on your return
    Kite either offers the recording prompt (continue / discard / save) or reconnects once.

## Where to go next

- **Trouble connecting?** A wrong baud rate, a port held by another app, a Bluetooth first-open
  timeout or a missing USB-serial driver are the usual causes:
  **[Troubleshooting → Connection](../troubleshooting/connection.md)**.
- Pass your live telemetry on to a tracker, a phone or another GCS with the **⇅ Relay** button (not a
  connection, a separate output): **[Relay & forwarding](relay-and-forwarding.md)**.
- What the instruments show: **[Telemetry & display](telemetry-and-display.md)**.
