# Relay & forwarding

The **Telemetry Relay** takes the live telemetry coming into Kite, **re-encodes** it into another
protocol and sends it out over a **second** link: to an antenna tracker, a phone app, a second ground
station, or simply to convert one protocol into another.

It works with any input. Whether the aircraft is connected over MSP (INAV), MAVLink (ArduPilot / PX4)
or passive Telemetry, the relay can output any of its protocols.

- **Live only**: it forwards the active connection, not a log replay.
- **One-way**: it sends telemetry out and never sends commands back to the aircraft.
- **Re-encoded, not passed through**: that is what lets it convert between protocols. Fields Kite does
  not model are dropped.

## Opening the panel

Click **⇅ Relay** at the right of the connection bar; on a phone it is in the connection pop-out. The
button is there whether or not an aircraft is connected. The panel has two parts:

- **LINK**: your primary connection, with its protocol and the live RX / TX rate, so you can see data
  is coming in.
- **Relays**: one row per relay. **+ Relay** adds one, ✕ removes it.

![The Telemetry Relay panel](../assets/guides/relay/relay_panel.webp)
/// caption
The Relay panel under the connection bar: the LINK diagnostics on top and a configured relay row below
(protocol, output, status).
///

## Setting up a relay

A relay row works like a small connection bar:

1. **Enable** (the checkbox): off pauses the relay and keeps its settings.
2. **Protocol**: what to send the telemetry as: **LTM**, **MAVLink**, **CRSF** or **SmartPort**.
3. **Output**: where to send it.

| Output | What Kite does | Example |
|---|---|---|
| **Serial** | writes to a second COM port at the baud you set | an LTM antenna tracker; an HC-05 or other Bluetooth SPP adapter |
| **BLE** | writes to a Bluetooth Low Energy device | |
| **TCP** | opens a **listen port**; the consumer connects to Kite's IP | *mwptools*, or a MAVLink GCS that prefers TCP |
| **UDP** | sends to the **host / IP and port** you enter (a broadcast address works too) | QGroundControl or Mission Planner on a tablet |

Relays are saved and **start by themselves** with your primary connection whenever their output is
available; there is no Start button. Several relays can run at once, e.g. LTM to a tracker and MAVLink
to a tablet.

The **status dot** shows how a relay is doing:

| Status | Meaning |
|---|---|
| **idle** | no aircraft connected |
| **active** (green) | sending, with the output rate |
| **waiting** (amber) | not sending yet, e.g. a TCP relay without a client |
| **device missing** | the output port or device is not available; the line under the row says why |
| **error** | the output reports errors |

!!! tip "The output must be a separate link"
    A relay cannot use the device of your primary connection: you cannot relay back out the serial port
    the aircraft is on. Pick another COM port, a BLE device or a network target. A UDP relay aimed at a
    port Kite itself listens on for telemetry (on this computer, or at the broadcast address
    `255.255.255.255`) is refused with a message.

## Usage examples

### Feed an antenna tracker (LTM over serial)

An LTM antenna tracker (e.g. U360GTS) wants LTM on a serial link:

1. **+ Relay** → protocol **LTM**.
2. Output **Serial** → the tracker's COM port (a Bluetooth SPP adapter such as an HC-05 is a COM port
   too) and its **baud**.
3. **Enable** it. Once the aircraft is connected, the dot turns **active** and the tracker follows.

### Watch on a phone / tablet (MAVLink over UDP)

To see the aircraft in QGroundControl or Mission Planner on another device on the same network:

1. **+ Relay** → protocol **MAVLink**.
2. Output **UDP** → the device's **IP** and a port (the MAVLink default is **14550**).
3. Set the app to *UDP in* on that port. The aircraft shows up there even when it talks MSP to Kite.

### Let an app connect to Kite (over TCP)

1. **+ Relay** → your protocol → output **TCP** → a **listen port**.
2. In the app, connect to **Kite's IP : that port**.

Listen ports must be unique; Kite moves a duplicate to the next free port.

### Convert between protocols

Input and output protocols are independent: an **ArduPilot (MAVLink)** aircraft → **LTM** out for an
LTM-only tracker, or a passive **CRSF** link in → **MAVLink** out for a MAVLink ground station.

## Limits

- **Rate**: the relay sends a complete frame set paced to the incoming telemetry (typically a few Hz),
  so the output follows your link.
- **Altitude**: LTM carries the altitude above home, as INAV sends it. CRSF uses INAV's layout with
  `crsf_use_legacy_baro_packet` off: the GPS frame carries the altitude above sea level, the
  barometer-altitude frame the altitude above home with the vertical speed (no separate vario frame). A
  receiver set up for the older layout, which put the altitude above home into the GPS frame, shows
  sea level there.
- **Reliable fields**: position, attitude, GPS, battery and basic status. LTM over serial or TCP is the
  most tested path.
- **Flight mode and vehicle type**: on a MAVLink connection the MAVLink output passes on what an ArduPilot
  or PX4 vehicle reports about itself; an INAV vehicle and every passive link are presented the way INAV
  does on its own MAVLink port. LTM, CRSF and SmartPort carry INAV's modes: from another flight stack the
  nearest equivalent is sent (Auto as a waypoint mission, RTL as RTH, Loiter as position hold), a mode
  without one as Acro.

## Where to go next

- Software that just wants the numbers as JSON (a dashboard, a script, a web service) needs no
  flight-controller protocol: see the **[Telemetry API](../reference/telemetry-api.md)**.
- Set up the incoming link first: **[Connecting](connecting.md)**.
- What the telemetry contains: **[Telemetry & display](telemetry-and-display.md)**.
