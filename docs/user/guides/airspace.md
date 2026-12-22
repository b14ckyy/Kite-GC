# Airspace Manager

The **Airspace Manager** overlays **aeronautical data** — airspaces, obstacles, airports and model
airfields — on the 2D map and the 3D globe, and lists what's near you. It's the *static* counterpart to
[Radar & ADS-B](radar-and-adsb.md): Radar shows moving aircraft, the Airspace Manager shows the fixed
features of the airspace around you.

The same panel is also where you edit the flight controller's own keep-in / keep-out areas — **geozones**
(INAV) and the **geofence** / **rally points** (ArduPilot / PX4). Those are covered in
**[Safety](safety.md)**; this page is about the **aeronautical overlay**.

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
aircraft; with the free camera, around the point you look at, and further out as you zoom out. The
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

## Where to go next

- Moving traffic and collision alerts: **[Radar & ADS-B](radar-and-adsb.md)**.
- Geozones, geofence and rally points: **[Safety](safety.md)**.
- See it all in 3D: **[3D map](map-3d.md)**.
