# Airspace Manager

The **Airspace Manager** overlays **aeronautical data** — airspaces, obstacles, airports and model
airfields — on the 2D map and the 3D globe, and lists what's near you. It's the *static* counterpart to
[Radar & ADS-B](radar-and-adsb.md): Radar shows moving aircraft, the Airspace Manager shows the fixed
features of the airspace around you.

The same panel is also where you edit the flight controller's own keep-in / keep-out areas — **geozones**
(INAV) and the **geofence** / **rally points** (ArduPilot / PX4). Those are covered in
**[Safety](safety.md)**; this page is about the **aeronautical overlay** and your own
**[custom map layers](#custom-map-layers)** from KML / KMZ files.

Open it from the **Airspace** tool on the navigation rail. The tool is there while **Airspace
Manager** is switched on under **Settings → Map → Providers** (the default), or while a flight
controller with geozones, a geofence or rally points is connected.

!!! warning "Data from external providers"
    Kite shows this data as the provider delivers it and cannot guarantee that it is accurate, complete
    or current. An airspace can be missing or outdated, an obstacle can be absent or listed lower than
    it really is. Treat the overlay as an aid: check the official sources for your area and keep visual
    watch.

## Setting it up (OpenAIP)

The data comes from **[OpenAIP](https://www.openaip.net/)**, which needs a free account and an API
key. In **[Settings → Map → Providers](../reference/settings.md#providers)**:

1. Set the **Data provider** to **OpenAIP**.
2. Paste your OpenAIP key into **API key**.
3. In the panel's settings view, choose the layers to show on the map (see
   [The layers](#the-layers)).

!!! note "Your key, your licence"
    OpenAIP is free for **non-commercial** use with a user-supplied key — the licence obligation is
    yours. Get a key from your OpenAIP account. Data is © OpenAIP contributors.

### How the data is loaded

Kite downloads the data **per country**: the country you are in and its neighbours within 50 km. Your
position is the aircraft, else the ground station, else the map centre. When you move the 2D map far
away from it, for example to plan a mission elsewhere, the countries around the map centre are loaded
as well.

- **The first load of a country takes a while**, from seconds for a small country to minutes for the
  USA. The **Nearby** view shows the progress.
- **The data stays on the device for 7 days,** then Kite downloads the country again. The older copy
  stays on the maps meanwhile, and without a connection Kite keeps using it.
- **Stored data** in the panel's settings view shows how much space the data takes and **Clear**
  deletes it.
- **When nothing shows,** the Nearby view says why: the API key was rejected, OpenAIP is limiting
  requests, there is no connection, or your position is in no country (open sea).

## The panel

The panel has two views, switched in its header:

- **Nearby** — what is around you, grouped into **Obstacles**, **Airspaces** and **Airfields** and
  sorted by distance.
- **Settings** (gear button) — which layers show on the map, the ranges, the stored data, and the
  editors for the flight controller's own zones.

**Click an entry** of the Nearby list and the map shows it: an airspace is fitted into view and its
outline glows, an obstacle or airfield is centred. A click on the map removes the highlight. While the
map follows the aircraft it does not move away; the airspace is only highlighted.

On the 3D map the free camera flies to the entry. The orbit camera stays on the aircraft and turns
towards it, and returns to its former view when you clear the selection.

**An amber entry** at the top of the list is an airspace your aircraft is inside, sideways and in
height. A limit given above ground is compared with the aircraft's height over the terrain below it,
or over the take-off point where Kite has no terrain data. It is a hint, not an alert: Kite cannot
know whether you are cleared to be there.

**A click on the 2D map** lists every airspace at that point, lowest first. Click one of them to
highlight it.

![The Nearby view](../assets/guides/airspace/airspace_nearby.webp)
/// caption
The Nearby view: features around you grouped into Obstacles, Airspaces and Airfields, each with its
distance. The amber entry is the airspace the aircraft is in.
///

![The Settings view](../assets/guides/airspace/airspace_settings.webp)
/// caption
The Settings view: the FC airspace editors on top, then the **Show on map** group with the 2D / 3D
switch per layer, the two ranges and the stored data.
///

## The layers

Every layer has its own switch for the 2D and the 3D map, in the **Show on map** group of the settings
view.

| Layer | What it shows | 2D | 3D |
|---|---|---|---|
| **Airspaces** | controlled, restricted and danger areas and the like, coloured by type, with floor and ceiling | off | off |
| **Obstacles** | wind turbines, masts, towers, chimneys, cranes, with their height | on | on |
| **Airports** | airports, airfields and heliports | on | on |
| **RC fields** | model flying sites, with permitted altitude and operator where OpenAIP has them | on | on |
| **Geozones** (INAV) | the flight controller's zones, see [Safety](safety.md) | on | on |
| **Geofence**, **Rally points** (ArduPilot / PX4) | the flight controller's fence and rally points, see [Safety](safety.md) | on | on |

The last two rows appear while a flight controller that has them is connected.

**On the 3D map** airspaces are drawn as volumes from floor to ceiling, within about 10 km of the
aircraft; with the free camera, from the point under the camera out past the point you look at, and
further out as you zoom out. The
airspace you are inside is drawn as well, unless it is very large.
Obstacles become columns as high as the obstacle: orange for a published height, yellow for an
estimated one.

![Airspaces over a wide area](../assets/guides/airspace/airspace_map.webp)
/// caption
A wide view on the street map: airspaces drawn as class-coloured zones with their boundaries.
///

![An obstacle and geozones on the 3D map](../assets/guides/airspace/airspace_obstacles.webp)
/// caption
The 3D map: an obstacle as an orange column in the foreground, the flight controller's geozones
behind it.
///

![Airspace volumes in the FPV view](../assets/guides/airspace/airspace_3d.webp)
/// caption
Airspaces as volumes in the FPV view, hidden where terrain is in front of them. The contacts in the
sky are demo traffic.
///

## Ranges & decluttering

- **Obstacle range** (default 5 km) and **Airfield range** (default 15 km) set how far out obstacles
  and airfields are listed and drawn in 3D, from 1 to 25 km.
- **The 2D map shows more as you zoom in.** Zoomed out you see the major airspaces and airports;
  smaller airspaces, airfields and obstacles follow as you zoom in.
- **Very large airspaces are left out when you are zoomed in,** because they would only tint the whole
  map. Prohibited, restricted and danger areas, and every airspace that reaches the ground, are always
  drawn.
- **The Nearby list is not filtered by zoom**: it always has what is closest.

## Custom map layers

Kite shows your own overlays from **KML** and **KMZ** files on the 2D and the 3D map: the boundaries of
a flying site, the corridor of a long-range flight, a survey area, zones from another data source. The
layers are for information only: Kite raises no alert for them, does not list them under **Nearby** and
does not check missions against them.

The layers need the **Airspace Manager** switched on
([Settings → Map → Providers](../reference/settings.md#providers)), but no data provider or API key.
While it is off, neither map draws a layer and the panel has no **Custom Layer** block.

![A flight corridor as a custom layer on the 3D map, with its groups in the panel](../assets/guides/airspace/airspace_custom_layer.webp)

### Adding a layer

The **Custom Layer** block at the end of the panel's settings view has three buttons:

| Button | What it does |
|---|---|
| **Add Layer** | Imports a file as a permanent layer. Kite keeps a copy in its data folder and shows the layer again after a restart. |
| **Open** | Shows a file as the **temporary** layer until you press **Clear** or close Kite. Nothing is stored. There is one temporary layer: while it has content, Kite asks whether to **Replace** it or to **Add** the file to it. |
| **Clear** | Removes the temporary layer. |

A new layer starts with every switch on. The copy is the file as it was when you added it: later
changes to the original do not reach Kite. To update a layer, delete it and add the file again.

**Dragging files onto the window** (desktop): while you drag a KML or KMZ file over Kite, the Airspace
Manager opens on its settings view and the window shows two drop zones.

| Drop | Zone label | Result |
|---|---|---|
| On the Airspace Manager panel | **Import as layer** | Every dropped file is added as a permanent layer. |
| Anywhere else | **Show temporarily** | The first dropped file opens as the temporary layer, with the same question while the layer has content. |

A drag that leaves the window without a drop puts the panels back as they were. A drop that also holds
logs or mission files is handled as those, and the KML / KMZ files in it are not taken as layers.

While the Airspace Manager is switched off, the drop first asks **Airspace Manager is off**:
**Switch on** switches it on and goes on with the drop, **Cancel** drops nothing. Without the panel's
tab in the rail (it is hidden then, unless a flight controller with zones is connected) the drag offers
only **Show temporarily**.

### Several sources in the temporary layer

**Add** puts a file or a flight track next to what the temporary layer already holds, for example to
compare two flights or a flight with a planned corridor:

- Each source is **one group** of the layer, named after its document, with its own 2D / 3D switch.
  The layer is named after its first source and the number of sources added to it, as in
  `Corridor + 2`.
- With the first addition, the groups of the file that was there alone become one group for that
  file, and all groups start switched on. The layer's own 2D / 3D switch stays as it is.
- Folders a file hides are left out of a combined layer. An added flight therefore brings its plain
  track and its mission, not its colour layers.
- The [limits](#limits-and-platform-notes) hold for the layer as a whole. A source that would take it
  over them is refused with a message, and the layer stays as it was. This includes icons: a source
  whose icons would take the layer over their limits is refused too, not shown without them.

### A flight track as a layer

While the Airspace Manager is switched on, the **Track** button of a flight in the
[logbook](logbook.md#exporting) first asks **Where should the track go?**:

| Choice | Result |
|---|---|
| **Save as File** | The track is exported to a file, as without the Airspace Manager. |
| **Map Layer** | The track becomes the temporary layer. The button reads **Replace Map Layer** while the layer has content, which it then replaces. |
| **Add to Map Layer** | The track is added to what the temporary layer holds. Offered only while it has content. |

The layer is the file the [KML export](logbook.md#exporting) writes, at its heights: the plain
**Track** (on), the colour layers **Flight mode**, **Altitude**, **AGL**, **Speed** and **Signal** as
groups (off) and the linked **Mission** (on). A line of a flight track that has no colour of its own gets
one of six colours by its position in the layer, so that the tracks of two flights differ; lines and
points with a colour keep it, and a file that was opened is never recoloured. The map on screen moves to frame the new track, and the 3D map
leaves a follow camera for it.

On the 3D map the track of a running replay is drawn 1 m above these heights, like the aircraft, so
that the model does not sink into the ground. The layer of a flight with sea-level heights therefore
lies 1 m below its own replay track.

### The layer list

Below the buttons every layer has a fold-out row, named after the document in the file (or the file
name when the document has none), with its **2D** and **3D** switch. A permanent layer also has a delete
button; the temporary one is marked *temporary*. Unfolded, a layer shows:

- **Its groups**: the folders at the top of the file, each with the number of shapes in it and its
  own 2D / 3D switch. A file that keeps everything in a single folder is opened up to the level where
  it branches into several folders. A group shows while its own switch and the layer's switch are on;
  shapes outside every group follow the layer switch alone. A folder the file marks as hidden starts
  switched off.
- **What it holds**: the number of points, lines and areas.
- **Left out**: what the file contains that Kite does not show, by kind and count (see
  [What a layer shows](#what-a-layer-shows)).

Kite remembers the switches of a permanent layer and its groups. Those of the temporary layer go with
it.

**Delete** asks first, then removes Kite's copy from its data folder (`layers`, see
[Where your data is stored](../getting-started/installation.md#where-your-data-is-stored)). The original
file stays where it is. A layer whose stored copy can no longer be read is marked *unreadable* and
shows the reason; delete it and add the file again.

### What a layer shows

| In the file | On the map |
|---|---|
| **Points** | the point's icon when the KMZ carries it, otherwise a dot in the icon or line colour |
| **Lines**, also GPS tracks (`gx:Track`) and rings | lines |
| **Polygons**, with holes | areas with outline and fill |
| **Multi-geometries** | each part as its own shape |
| **Styles** (shared styles and style maps included) | line colour and width (1 to 6 px), fill colour, fill and outline on or off. Without a style a shape is drawn in light grey, an area with a faint fill. |
| **Icons** | from inside a KMZ only (PNG, JPEG, GIF, WebP, SVG), sized by the file's icon scale within 16 to 28 px |
| **Names, descriptions, extended data** | as plain text in the click list on the 2D map. HTML is turned into text; a link keeps its text but not its address. |

**A layer never makes Kite go online, nor read other files.** Network links are not fetched, icons
from the web and styles from other files are not loaded. Icons lying next to a KML file are not loaded
either: pack them into a KMZ. Image, screen and photo overlays, 3D models, tours, time stamps, regions
and camera views are ignored. Each of them is counted under **Left out**.

A KMZ shows its main document: `doc.kml`, else the first KML in the archive's top folder, else the first
one anywhere. Further KML documents in it are counted under **Left out**.

**A click on the 2D map** lists the shapes at that point, below the airspaces there, with their name and
layer. A click on a row with a description unfolds it. Shapes on the 3D map do not react to clicks.

**On the 2D map**

- The layers lie under Kite's own overlays.
- Vertical walls, and an outline repeated in the same folder (the floor and the ceiling of a volume),
  are left out, so a volume shows as one area. The 3D map draws them.
- A layer with more than 100 points shows its points from zoom level 9 on. Its lines and areas are
  always drawn.

**On the 3D map**, the height comes from the shape's `altitudeMode`:

| `altitudeMode` | On the 3D map |
|---|---|
| `clampToGround`, `clampToSeaFloor`, `relativeToSeaFloor`, or none given | lies on the terrain |
| `relativeToGround` | at the given height above the ground |
| `absolute` | at the given height above mean sea level |

- **Extruded** shapes (`extrude` set to 1) reach down to the ground: an area becomes a volume, a line a
  curtain.
- **Over uneven terrain** a line or area placed relative to the ground, and the foot of an extruded
  shape, use the ground height at the centre of the shape for all its points. They do not follow the
  relief: on a slope part of the shape can sit lower than given or disappear into the hill. A point
  placed relative to the ground follows the ground right below it.
- **A long segment is a straight line** between its two points and does not follow the earth's curve:
  over 20 km it runs about 8 m lower in the middle, over 50 km about 50 m. Give long lines and curtains
  more points.
- A layer with more than 100 points shows its points within 50 km of the camera.

### Limits and platform notes

A file over one of these limits is refused with the reason (for example *Import failed: too large: more
than 100000 shapes*), and nothing is stored.

| | Limit |
|---|---|
| File | 256 MB |
| KML document (in a KMZ: the unpacked main document) | 64 MB |
| Shapes | 100,000 |
| Coordinates, counted over the whole file | 2,000,000 |
| Folders | 50,000 |
| Style definitions | 50,000 |
| Nesting of elements | 256 levels |

Icons have their own limits: 256 per KMZ, 1 MB each and 16 MB together. An icon over them is only
skipped and counted under **Left out** (*icons over the limit*); its points get a dot. Names are cut
after 200 characters, descriptions (with the extended data) after 4,000.

On Android, iPhone and iPad, **Add Layer** and **Open** use the system's file picker; Kite refuses a
picked file with an extension other than `.kml` or `.kmz`. Dragging files onto the window is a desktop
feature.

## Where to go next

- Moving traffic and collision alerts: **[Radar & ADS-B](radar-and-adsb.md)**.
- Geozones, geofence and rally points: **[Safety](safety.md)**.
- See it all in 3D: **[3D map](map-3d.md)**.
