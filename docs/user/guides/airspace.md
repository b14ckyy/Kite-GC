# Airspace Manager

The **Airspace Manager** overlays **aeronautical data** — airspaces, obstacles, airports and model
airfields — on the 2D map and the 3D globe, and lists what's near you. It's the *static* counterpart to
[Radar & ADS-B](radar-and-adsb.md): Radar shows moving aircraft, the Airspace Manager shows the fixed
features of the airspace around you.

The same panel is also where you edit the flight controller's own keep-in / keep-out areas — **geozones**
(INAV) and the **geofence** / **rally points** (ArduPilot / PX4). Those are covered in
**[Safety](safety.md)**; this page is about the **aeronautical overlay**.

Open it from the **Airspace** tool on the navigation rail.

## Setting it up (OpenAIP)

The aeronautical data comes from **[OpenAIP](https://www.openaip.net/)**, which needs a free account and
an API key. In **Settings → Map → Providers**:

1. **Enable** the airspace feature (this reveals the Airspace tool on the navigation rail).
2. Set the **provider** to **OpenAIP**.
3. Paste your **OpenAIP API key**.

!!! note "Your key, your licence"
    OpenAIP is free for **non-commercial** use with a user-supplied key — the licence obligation is
    yours. Get a key from your OpenAIP account. Data is © OpenAIP contributors.

### How the data is loaded

OpenAIP hands out its data **per country**. Kite works out which country you are in — around the
aircraft, or the ground station, or else the map centre — and every country within **50 km** of
that point, and downloads the whole country once. When you move the 2D map more than about 50 km away
from the aircraft or ground station (zoomed in far enough to show airspaces), the **map centre counts
as a second point**, so a mission planned elsewhere has its airspaces too:

- **The first load of a country takes a while** — about ten requests for Germany, around 45 for the
  USA, a few seconds each. The **Nearby** view shows the progress (country, layer, page). Once a
  country is in, moving around in it costs no further download.
- **Kept on the device for 7 days.** The data is stored in Kite's app data folder and used from there;
  after 7 days Kite downloads the country again. The older copy stays on the maps while that download
  runs, and without a connection Kite keeps using it.
  The panel's settings view (gear button) shows under **Stored data** how much space it takes and for
  how many countries, and **Clear** deletes it; **Settings → Map → Cache → Airspace Data** does the same.
- **When nothing shows**, the Nearby view says why: OpenAIP rejected the API key, OpenAIP is limiting
  requests, there is no connection, or the position is in no country (open sea). A failed country is
  asked again after a few minutes at the earliest.

## The panel

The panel switches between **two views** in its header — there's no split layout, so the map stays as
large as possible (this changed when the FC airspace editors were added):

- **Nearby** (the info view) — a list of the features around you, grouped **Obstacles · Airspaces ·
  Airfields**, distance-sorted and capped to the nearest few per group within range. Each entry shows
  the relevant detail (obstacle height, airspace floor/ceiling, field type). **Click an airspace** and
  the 2D map brings the whole airspace into view and highlights its outline with a glow, so you can
  tell it from the ones it overlaps; a click on the map removes the highlight. **Click an obstacle or
  an airfield** and the map centres on it at a fixed zoom that fits a large airport and still shows a
  small airfield. While the map **follows the aircraft**, it stays there: the airspace is only
  highlighted. The map moves to an entry in the **Free** view mode.
  **On the 3D map** the same entries work: a selected airspace gets a glowing outline, also beyond the
  10 km. The **free camera** flies the airspace, obstacle or airfield into view. The **orbit camera** stays
  on the aircraft, turns towards the entry, looks down at it when the aircraft is above and zooms to
  fit; a click on the bare globe clears the selection and brings the camera back to where it was, unless
  you moved it yourself in between. The follow, FPV and fleet cameras stay as they are.
  Every airspace carries the **colour of its type** as a bar on the left, the same as on the map and in
  the map's click list. **An amber entry** at the top of the list is an airspace the connected aircraft
  is in, sideways and in height (a limit over ground is compared with the height over the terrain
  below the aircraft, or over the take-off point where no terrain data is at hand). It is a hint, not
  an alert: Kite cannot know whether you are cleared to be there.
- **On the 2D map**, a click lists every airspace stacked at that point, lowest first. The entries of
  that list are clickable in the same way: the airspace is fitted into view and highlighted.
- **Settings** (the compact view) — the per-layer visibility and ranges (in a **Show on map** group),
  plus the FC airspace editors at the top.

![The Nearby view](../assets/guides/airspace/airspace_nearby.png)
/// caption
The Nearby view: features around you grouped into Obstacles, Airspaces and Airfields — click one to
bring it into view on the map.
///

![The Settings view](../assets/guides/airspace/airspace_settings.png)
/// caption
The Settings view: the FC airspace editors on top and the per-layer 2D / 3D visibility + ranges in the
"Show on map" group.
///

## The layers

Four aeronautical layers, each with **separate 2D and 3D visibility** toggles (so you can show airspaces
on the flat map but only obstacles in 3D, for example):

- **Airspaces** — controlled/restricted/danger zones and the like, drawn as **class-coloured polygons**
  with their floor/ceiling altitudes. In 2D **all** of them show (subject to zoom, below); in **3D** the
  nearby ones are drawn as floor-to-ceiling volumes with an outline along floor and ceiling: those with
  a boundary within about **10 km**, and the one you are inside (up to about 80 km in size). With the
  follow, orbit or FPV camera that is 10 km around the **aircraft**, so turning the view changes
  nothing. With the free camera it is around the point you look at, and the range grows as you move
  the camera away (up to about 60 km) — an overview shows more, a close look stays readable.
- **Obstacles** — wind turbines, masts, towers, chimneys and cranes, with a type icon and height. In
  **3D** each becomes a **vertical column** from the ground to its top, orange for a published height;
  obstacles without one get a yellow *estimated* column. Critical for low flying.
- **Airports** — typed markers (international / airport / airfield / heliport), as ground markers in 3D.
- **RC fields** — model / RC flying sites.

![Airspaces over a wide area](../assets/guides/airspace/airspace_map.png)
/// caption
A wide view: airspaces drawn as class-coloured zones with their boundaries.
///

## Ranges & decluttering

- **Render / list ranges** — set how far out **obstacles** and **airfields** are drawn on the 3D map
  and listed (1–25 km) in the Settings view, so you only see what's near your operating area.
- **Zoom-based density** — like the OpenAIP map, features appear by importance as you zoom: zoomed out you
  see only the big things (major airspaces, international airports); smaller fields, sectors and obstacles
  fill in as you zoom in. The Nearby list is **not** zoom-filtered — it always browses the closest
  features.
- **Airspaces with a low floor show in the overview** — one that starts above the ground with a floor of
  up to about 1000 m (for example Class E from 1000 ft) is drawn from a wide zoom on, like the major
  airspaces.
- **Large airspaces step aside as you zoom in** — an airspace that starts above the ground and is more
  than twice as large as the visible map is wide is not drawn on the 2D map and not listed on a map click: it
  would only tint the whole view. The Nearby list still has it. Airspaces that reach the ground and
  prohibited, restricted and danger areas are always drawn by the zoom rule.

![Zoomed in, obstacles appear](../assets/guides/airspace/airspace_obstacles.png)
/// caption
Zoomed in over an operating area: obstacles (and other close-range features) now appear alongside the
airspaces.
///

From the loaded countries Kite takes the **airspaces within 200 km** and the **obstacles, airports and
RC fields within 50 km** of your position — and of the map centre, when that is the second point — and
picks them again as you move, from memory, without a new download.

## The FC airspace editors (cross-reference)

The same panel hosts the editors for the airspace your **flight controller** enforces:

- **Geozones** (INAV) — keep-in / keep-out zones with per-zone altitude bands and breach actions.
- **Geofence** and **Rally points** (ArduPilot / PX4).

These are full editors (draw on the map, upload to the FC) and are documented in **[Safety](safety.md)**.

## Where to go next

- Moving traffic and collision alerts: **[Radar & ADS-B](radar-and-adsb.md)**.
- The FC's own zones and fences: **[Safety](safety.md)**.
- See it all in 3D: **[3D map](map-3d.md)**.
