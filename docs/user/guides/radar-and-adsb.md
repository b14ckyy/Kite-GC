# Radar & ADS-B

Kite's **Radar** tracks *other* aircraft around you, manned traffic and fellow pilots, separately from
your own connected UAV. It collects contacts from independent sources, lists them, draws them on the 2D
and 3D map, and can raise **collision alerts** when manned traffic closes on your aircraft.

The radar runs on connections of its own and never shares the flight controller's serial port, so it
cannot disturb your telemetry. It transmits nothing: it *receives* the position reports that aircraft,
or a ground service, already broadcast. The name is borrowed from the hobby (INAV-Radar / MWP).

The **Radar** tool is on the navigation rail while **Radar Tracking** is switched on (the default).

!!! warning "Data from external providers"
    Kite shows this data as the source delivers it and cannot guarantee that it is accurate, complete or
    current. An aircraft without a transponder, or one the source does not report, never appears; a
    position can be seconds old. Treat the radar as an aid and keep visual watch.

## Turning it on

In **[Settings → Data → Telemetry](../reference/settings.md#telemetry)**:

1. **Radar Tracking** on (the default). Off hides the Radar tool altogether.
2. Switch on the **systems** you use: **ADS-B** (on by default) and / or **FormationFlight** (off by
   default).
3. Open the **Radar** tool and set up the sources of each system in its tab: see [ADS-B](#ads-b) and
   [FormationFlight](#formationflight).

## The panel

- **Left**: a tab per enabled system with its **source configuration**, plus a **Map** tab for the
  display on the map.
- **Right**: the **tracked-vehicle list**, all systems, grouped.

The arrow at the right end of the header folds the panel down to the list and opens it again.

![The Radar panel](../assets/guides/radar/radar_panel.webp)
/// caption
The Radar panel: the source configuration for the selected system on the left, all tracked vehicles
(grouped by system) on the right.
///

## ADS-B

ADS-B is the position broadcast most manned aircraft transmit. Kite collects it from three kinds of
source at once and merges them into **one list**: the same aircraft seen by two sources appears once
(matched by its ICAO address).

| Source | What you need | Offline | Use it when |
|---|---|---|---|
| **Online services** | internet, no hardware | no | you have mobile data in the field |
| **Local receiver** | an ADS-B receiver that sends MAVLink `ADSB_VEHICLE` (message #246), e.g. ADSBee, PicoADSB | yes | you fly without internet |
| **From your UAV** | an aircraft with its own ADS-B receiver on **INAV 8.0+**, connected over MSP | yes | the receiver is on board |

**Online services.** They come from two places, both listed under **Online sources**:

- **From the [online provider catalog](custom-maps.md#online-provider-catalog)**, the list Kite
  downloads from its documentation site. Each service is a row **name · catalog** with a **Terms** link
  and its switch. **adsb.fi** is one of them and is on unless you switched it off; any other service
  starts switched off. The rows appear once Kite has the list, so a fresh installation needs internet
  at its first start (or a `providers.json` next to the program). A service the list marks as offline
  stays greyed out with **Offline** and the list's note, one this Kite cannot read with **Not supported
  by this Kite version**; neither can be switched on. Each service sets its own terms of use: see its
  **Terms**.
- **Your own**: **Add source** adds another service that answers in the same format: a name, a URL
  template with the placeholders `{lat}`, `{lon}` and `{dist}` (nautical miles), and an optional API
  key.

Online sources are fetched **around the area you are looking at**, the 2D map centre or the 3D camera
focus, so panning the map moves the query. **Web download radius** and **Online poll interval** under
**Online service** apply to all of them.

**Local receiver.** **Add receiver** under **Local sources**, then choose how it is connected: see
[Connecting a local device](#connecting-a-local-device). MAVLink v1 and v2 are both accepted; Kite
detects the version itself.

**From your UAV.** The **UAV Source** switch downloads the traffic list of the aircraft's own receiver
over the flight link. It appears only while a flight controller that supports it is connected over
MSP; ArduPilot and PX4 do not offer this, and neither does INAV over MAVLink
([MSP/MAV](connecting.md#inav-over-mavlink-mspmav)).

### Managing the sources

The ADS-B tab holds, top to bottom: **Alerts** (see [Collision alerts](#collision-alerts)), **Online
service**, **Online sources** and **Local sources**.

- **Every source has its own switch**, so you can mute one without deleting it.
- **To edit a source, switch it off.** An enabled row is one line (name · count · switch); a disabled
  row shows its fields (URL and API key, or the connection) and a delete button. New rows start
  disabled, so you can fill them in first. Catalog services have the switch only.
- **The badge** next to the switch is the live contact count of that source (green), or a red ✕ when
  it failed.
- **A failing source is retried less and less often**, down to once a minute, and returns to your poll
  interval as soon as a request succeeds. The other sources keep their rate.
- **A provider's rate limit** (HTTP 429): when the provider says how long to wait, Kite sends that
  source nothing until then. A daily quota can mean hours; the ✕ then reads *Rate limit reached*.

!!! tip "Online ADS-B needs internet"
    In the field without a connection, a **local receiver** or the **UAV source** keep working.

**No ADS-B source active.** While ADS-B is on but none of its sources is switched on, the ADS-B group
of the [tracked-vehicle list](#the-tracked-vehicle-list) shows this line instead of **No contacts.**
Two buttons lead to the sources:

- **Show sources** — while the panel is folded down to the list: opens it again on the ADS-B tab.
- **Open settings** — while Kite has no catalog services at all: opens Settings → Map, where
  **[the catalog download](custom-maps.md#fetching-the-list)** is switched on.

## FormationFlight

**FormationFlight** (the open-source ESP32 mesh radar, formerly INAV-Radar) lets a group of pilots see
each other. Each aircraft carries an ESP32 module that broadcasts its position over its radio and
relays the peers it hears.

1. Connect a **receiver module** to Kite: in the **FormationFlight** tab, choose the connection as
   described under [Connecting a local device](#connecting-a-local-device).
2. Set a **Node name**.

Kite presents itself to the module as an INAV flight controller at your **GCS position**, so the
module shares your location with the formation and relays the other peers back to you. Peers appear
as **letters (A–F)** with position, heading, speed and **link quality** (0–4). A peer that goes silent
is marked **lost** and kept at its last position for a while.

FormationFlight contacts are for awareness only: they **never raise collision alerts** (those are
ADS-B only).

For the module firmware and hardware, see the
[FormationFlight project](https://github.com/FormationFlight/FormationFlight).

## Connecting a local device

An ADS-B receiver and the FormationFlight module each connect in one of three ways, chosen in the
first field of their row:

| Connection | You enter | Notes |
|---|---|---|
| **Serial** | **port** and **baud rate** | not on iPhone and iPad, which have no serial ports |
| **TCP** | the device's **IP address** and **port**; Kite connects to it | a host name does not work, it has to be the address |
| **UDP** | the **port**; the IP address is optional | Kite listens on that port and the device (or its bridge) must send there. New rows start on **14551** (ADS-B) and **14552** (FormationFlight), clear of 14550 where a UDP flight link normally listens |

TCP and UDP carry the same bytes as a serial cable, so any serial-to-network bridge works that passes
them through unchanged.

Kite keeps the connections apart:

- **A serial port** that another radar source or the flight connection uses is shown as *in use* and
  cannot be picked. In the connection bar, a port held by a running radar source is greyed out with
  *used by radar*.
- **Two UDP links cannot listen on the same port.** If a radar source uses a port that another source
  or the flight connection is set to, the row shows a warning, and the one that comes second gets no
  data until the port is free.

## The tracked-vehicle list

The right side lists every contact, grouped **ADS-B → FormationFlight**, one row each. ADS-B rows show
altitude, ground speed, a vertical trend and an aircraft-type abbreviation; FormationFlight rows the
relative altitude and link quality.

- **Distance and bearing** are measured from your **connected UAV** when it has a GPS fix, otherwise
  from your **GCS location**.
- Contacts **fade with age** and drop off after their time-out.
- **Select a row** to highlight the contact on the map, and the other way round. A second click on the
  selected row centres the map on it while the map is in free mode. The selection stays, so you can
  keep following the contact; click its marker on the map to clear it.

## On the map

Contacts are drawn on the 2D and 3D map, turned to their heading, with the callsign as a label (the
full readout on hover or when selected).

**Colour means altitude relative to you**, not distance. The scale is centred on your level: the UAV's
altitude with a fix, else the ground at your GCS.

- **violet**: at your level (highest danger)
- **red → yellow → green → white**: further and further above you
- **blue**: below you

The **Map** tab has a legend of the scale. In **3D**, contacts near your level also get a drop-line to
the ground and a footprint circle.

![The contact models by ADS-B category](../assets/guides/radar/adsb_models.png)
/// caption
In 3D each contact is drawn as a model chosen by its ADS-B emitter category; contacts without a heading
become a flat ring, FormationFlight peers the generic UAV arrow. The model's own colour never shows —
the altitude scale replaces it.
///

The **Map** tab controls what is drawn; the list keeps every contact:

| Control | What it does |
|---|---|
| **Show all** | draws everything; **Radius** and **Max altitude** have no effect then |
| **Radius** | contacts beyond it are drawn dimmed and smaller, never hidden |
| **Max altitude** | hides ADS-B contacts above it from the map, e.g. airliners at cruise level; a contact no more than 2 km above you is drawn regardless |
| **ADS-B**, **FormationFlight** | show or hide a system on the map, independent of tracking it |

![Contacts on the map with the altitude colour scale](../assets/guides/radar/radar_map.webp)
/// caption
Traffic on the map: silhouettes coloured by altitude relative to you, with the legend and the 3D
drop-lines for near-level contacts.
///

## Collision alerts

For **ADS-B traffic only**, Kite warns you when a contact threatens your **connected UAV**. Alerts need
a GPS fix on your aircraft; without one they are off. Two stages, each switched in the **Alerts** group
of the ADS-B tab:

| Stage | When | Shown |
|---|---|---|
| **Stage 1 — Caution** | a contact is inside the **Proximity radius** and within the **Vertical separation**, and the distance is decreasing | yellow |
| **Stage 2 — Collision warning** | Kite predicts the closest point of approach from both 3D tracks (course and climb / sink) and, within the **CPA look-ahead**, the contact would pass closer than the **CPA miss radius** sideways and the **CPA miss height** vertically | red, with a suggested evasion |

An alert shows as:

- a **banner** along the top of the map, listing every affected contact (click a row to select it);
- a **tone** (**Alert sound**) and a spoken callout in your UI language (**Alert voice**);
- a **pulsing highlight** on the contact on both maps.

The banner never covers an open panel. Where a panel hides it (a small window, a phone), the panel's
**title bar turns red or amber** instead; park the panel to see the banner.

![A collision alert](../assets/guides/radar/radar_alert.webp)
/// caption
A collision alert: the banner over the map and the pulsing highlight on the conflicting contact.
///

!!! note "The alerts in the screenshots are simulated"
    The collision alerts and the low-flying contacts in the screenshots on this page come from a test
    source set up for the pictures. None of them was a real encounter.

!!! warning "An aid, not separation"
    These alerts help you spot converging traffic. They are **not** an anti-collision system and do
    not command your aircraft. Keep visual watch and follow your local rules.

## Settings

The radar is switched on in **[Settings → Data → Telemetry](../reference/settings.md#telemetry)**;
everything else is set in the Radar panel.

| Setting | Where | Values | Default |
|---|---|---|---|
| **Radar Tracking**, **ADS-B**, **FormationFlight** | Settings → Data → Telemetry | on / off | on, on, off |
| **Web download radius** | ADS-B tab → Online service | 10, 25, 50, 75, 100 km | 25 km |
| **Online poll interval** | ADS-B tab → Online service | 2, 5, 10, 30 s | 5 s |
| **UAV Source** | ADS-B tab | on / off | off |
| Catalog services (one switch each) | ADS-B tab → Online sources | on / off | adsb.fi on, every other off |
| **Stage 1 — Caution**, **Stage 2 — Collision warning**, **Alert sound**, **Alert voice** | ADS-B tab → Alerts | on / off | on |
| **Proximity radius** | ADS-B tab → Alerts | 100 m – 50 km | 5000 m |
| **Vertical separation** | ADS-B tab → Alerts | 50 – 10000 m | 2000 m |
| **CPA miss radius** | ADS-B tab → Alerts | 50 – 20000 m | 1000 m |
| **CPA miss height** | ADS-B tab → Alerts | 25 – 5000 m | 250 m |
| **CPA look-ahead** | ADS-B tab → Alerts | 5 – 180 s | 45 s |
| **Show all** | Map tab | on / off | off |
| **Radius** | Map tab | 10, 25, 50, 75, 100 km | 50 km |
| **Max altitude** | Map tab | 3000, 5000, 8000, 10000, 12000 m | 10000 m |

## Where to go next

- Airspaces, airports and obstacles: **[Airspace Manager](airspace.md)**.
- See contacts in 3D: **[3D map](map-3d.md)**.
