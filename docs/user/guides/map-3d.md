# 3D map

Beside the flat 2D map, Kite has a **3D globe**: real-world **terrain** with your map imagery draped
over it, and the **same data as in 2D** — the flight track, the mission, the aircraft and every
overlay — at its true altitude, with several camera modes up to a first-person cockpit view.

Switch with the **2D / 3D** button in the map's corner controls; both maps keep showing the same place
(see [Switching between 2D and 3D](#switching-between-2d-and-3d)). Real terrain needs a free
**Cesium Ion token** (below).

!!! warning "3D needs an internet connection"
    The terrain is streamed live from Cesium and is **not** cached for offline use. In the field
    without a connection, the 2D map (whose tiles *are* cached) is the offline-capable view. See the
    [offline notes](../faq.md#can-i-use-the-maps-offline). A
    [custom map](custom-maps.md#custom-maps-from-a-folder) supplies the 3D imagery from disk, but the
    terrain still needs the connection.

## Terrain, imagery and buildings

- **Terrain** comes from **Cesium World Terrain** and needs a **free Cesium Ion token**. Kite asks for
  it the first time you open 3D; paste it there or later under
  **[Settings → Map → Providers](../reference/settings.md#providers)**. Without a token the 3D view
  works, but without real-world terrain relief. The same goes for a token that Cesium Ion rejects:
  Kite then asks for a valid one, unless you chose **Don't remind me** before.
- **Imagery** is the map you chose in **Map Provider** for the 2D map — also one of your
  **[custom online providers](custom-maps.md#custom-online-providers)** or, on the desktop, a
  **[custom map](custom-maps.md#custom-maps-from-a-folder)** read from disk.
- **3D Buildings (OSM)** shows the OpenStreetMap buildings, streamed from Cesium Ion, as blocks on the
  globe. It needs the token as well; see [Settings](#settings).

![The 3D view with the flight track and terrain](../assets/guides/map-3d/track_3d.webp)
/// caption
The 3D globe in the follow view: real terrain, the aircraft with its flown track and the mission overlay.
///

![3D buildings on the globe](../assets/guides/map-3d/buildings_3d.webp)
/// caption
**3D Buildings (OSM)** switched on: a power plant as blocks, geozones in the background.
///

## What the globe shows

### The flight track

The track is drawn at its true altitude, with a dark outline and a translucent **ground shadow** on the
terrain below it. Its colour:

- **Live** — the growing trail is always coloured by **flight mode**.
- **Replay** — the track-colour dropdown in the player colours it by **flight mode**, **altitude**,
  **AGL** (height above the terrain), **speed** or **signal**.

A replayed flight is drawn on the same heights the [track export](logbook.md#exporting) writes: the
shape is the flight controller's altitude estimate, the GPS altitude sets the level, and a start
close to the terrain height of the launch point stands on the ground. A flight that carried only
heights relative to the arming point stands on that terrain height as well. Where the terrain data of
the place has to be downloaded first, the logbook and the 2D map show the flight right away; in 3D
the track appears, or moves to its place, once the data is there.

The live aircraft and its trail are drawn the same way from what has arrived so far: the altitude
estimate, on the GPS altitude averaged over the past minute. While the aircraft stands disarmed within
12 m of the terrain height, it is drawn standing on the ground, and the flight that follows keeps that
correction. An aircraft that Kite first sees in the air keeps its GPS level, and so does a passive
link whose heights turn out to be sea level only at arming.

The 3D view draws the aircraft and its track (live and replay) 1 m higher than these heights, so a
model standing on the ground does not sink into the terrain. Widgets, Terrain Analysis and exports show the heights as
they are.

Loading a flight frames its whole track, seen from the south and looking 30° down (in the **Free**
camera mode; a follow mode goes to the aircraft).

The **Altitude Curtain (3D)**, a vertical wall from the track down to the ground, is a
[setting](#settings), off by default.

### The mission

A loaded mission looks as in 2D — the same route lines and waypoint icons — plus a **drop-line** from
each waypoint to the ground, so you can read its height over the terrain. In replay, the **MISSION**
toggle in the player shows or hides it.

### The aircraft

The aircraft is a **3D model** for its type, turned to its real **attitude** (pitch, roll, yaw). Live it
follows the telemetry; in replay it flies along the recorded track.

![The five aircraft models: fixed-wing, multirotor, tricopter, VTOL and the generic arrow](../assets/guides/map-3d/uav_models.png)
/// caption
Kite picks the model from the vehicle type the flight controller reports — multirotor, tricopter,
fixed-wing, and VTOL for ArduPilot QuadPlanes and PX4 VTOL airframes; an unknown type (passive
telemetry, for instance) gets the generic arrow. Red marks the
left side, green the right, the yellow spike the nose; the same model draws the 2D map icon.
///

### Other overlays

| Overlay | In 3D | More |
|---|---|---|
| **Radar contacts** | 3D models coloured by relative altitude, with drop-lines and ground footprints for near-level traffic | [Radar & ADS-B](radar-and-adsb.md) |
| **Geozones, geofence, rally points** | zones as volumes between their altitude limits | [Safety](safety.md) |
| **Safe home & autoland** | the guard rings, and the autoland approach as a real descent profile | [Safety](safety.md) |
| **Airspace & obstacles** | volumes and markers from the Airspace Manager | [Airspace Manager](airspace.md) |
| **Custom map layers** | your KML / KMZ shapes at the heights the file gives | [Custom map layers](airspace.md#custom-map-layers) |

## Switching between 2D and 3D

On the desktop the two maps are one view. Switching to 3D tilts the map you are looking at into the
third dimension, with the terrain and everything on it rising out of the flat map; switching back lays
it flat again. In the **Free** camera both show the same place at the same scale, and the 3D view
keeps the heading and tilt you left it with. In a camera mode that follows the aircraft, the camera
moves from the flat map to its place at the aircraft, and each map keeps its own zoom.

On phones and tablets, while **[Power Saving](../reference/settings.md#display)** is active, and when
the operating system is set to reduce motion, the switch is instant instead.

## Camera modes

The **camera** button in the corner cycles through four modes; its icon shows the current one. The
camera moves from one mode's view into the next, and every mode keeps the view you left it with until
Kite is closed. Without an aircraft on the map (connected with a position, or a replay) the button is
disabled and the camera stays **Free**; the same goes for the follow button of the 2D map.

| Mode | What you get | Controls |
|---|---|---|
| **Free** | Fully manual view, for looking around a site or a mission | Drag to rotate; right-drag or scroll to pan, tilt and zoom. **Double-click an object** (an aircraft, a radar contact) to track it; a click elsewhere or a double-click on empty ground lets go and flies back to where the camera was. The **camera** button lets go without the flight back. |
| **Orbit** | Locked onto the aircraft | Orbit around it freely |
| **Follow** | A chase view behind the aircraft, turning with its heading | Scroll for the distance, drag vertically for the pitch |
| **FPV** | A cockpit view at the aircraft, looking along the flight direction, with a **HUD**: attitude (artificial horizon), heading, speed, altitude and a **flight-path marker** | Scroll or pinch for the field of view |

![The FPV cockpit view with its HUD](../assets/guides/map-3d/fpv.webp)
/// caption
FPV mode: an onboard view along the flight path with an attitude/heading/speed HUD and flight-path marker.
///

![The FPV view on a phone](../assets/getting-started/phone_fpv.webp)
/// caption
The FPV view on a phone, with geozones drawn as walls.
///

## Settings

In **[Settings → Map → 3D View](../reference/settings.md#3d-view)**:

| Setting | What it does | Default |
|---|---|---|
| **Altitude Curtain (3D)** | The vertical wall under the track | Off |
| **3D Buildings (OSM)** | OpenStreetMap buildings on the globe; greyed out without a Cesium Ion token | Off |
| **Real Daytime and Lighting (3D)** | Lights the globe with the real sun position (day / night, shadows). With a low winter sun the globe looks dim at midday too; switch it off for an evenly lit map | On |
| **Log Replay Time (3D)** | In replay, takes that lighting from the log's time of day, so a dusk flight looks like dusk | On |
| **3D Detail** | How detailed the 3D map is drawn. **Low**: half the display's pixel density (on a desktop monitor also coarser map tiles), to give a weak integrated GPU room and save battery. **Medium**: native pixel density, map tiles one level coarser than the 2D map. **High**: the same map tiles as the 2D map, at about three times the graphics memory of Medium. See the [Settings reference](../reference/settings.md#3d-view) | Medium (desktop) · Low (phone / tablet) |

**Power Saving** in **[Settings → Interface → Display](../reference/settings.md#display)** — **Off**,
**On** or **Auto** (on while running on battery) — helps on laptops and tablets. While active:

- the 3D view renders 20 instead of 60 frames per second, and the moving aircraft on the 2D map is
  drawn at the same rate;
- the speed and battery widgets jump straight to the current value instead of animating their bars;
- the frosted-glass blur behind panels and widgets is off.

The readings stay the same. On phones and tablets the glass blur of the widgets, buttons and chips
over the map is always off (only the panels keep it), because it was the biggest rendering cost there.

## Where to go next

- Colour the track and read the modes: **[Telemetry & display](telemetry-and-display.md)**.
- Preview a route's terrain clearance: **[Missions](missions.md)** and **[Safety](safety.md)**.
