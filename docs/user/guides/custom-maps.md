# Your own maps

Kite has five maps built in: **OpenStreetMap** and four ESRI maps. Further map imagery comes from
three places:

| | Online provider catalog | Custom online providers | Custom maps from a folder |
|---|---|---|---|
| **Source** | A list of map services Kite downloads from its documentation site | An online tile service, added by its URL template | Tile files in a folder on your computer |
| **Typical use** | More ready-made maps, such as OpenTopoMap, without typing a URL | A map service you have an account or API key for, such as national aerial imagery | Your own tiles of a flying site, without internet |
| **Platforms** | Windows, Linux, macOS, Android, iPhone and iPad | Windows, Linux, macOS, Android, iPhone and iPad | Windows, Linux and macOS |
| **Internet** | Needed; viewed tiles are cached like those of the built-in maps | Needed; viewed tiles are cached like those of the built-in maps | Not needed |
| **Set up in** | Nothing to set up; key and layers in Settings → Map → **Online provider catalog** | Settings → Map → Providers → **Custom Online Provider** | Settings → Map → Providers → **Custom Offline Map Location** |
| **In the map selector** | Group **Online catalog**, after **Custom online maps** | Group **Custom online maps**, after the built-in maps | Group **Custom offline maps**, at the end, marked **▦** |

Each kind replaces the imagery on the 2D map and the 3D globe. You pick it in **Map Provider**
(**[Settings → Interface → Display](../reference/settings.md#display)**) like any built-in map.

!!! note "The maps in the screenshots are examples"
    The online provider and the offline map shown on this page were set up for the screenshots.
    Neither comes with Kite: you add your own, as described below.

## Online provider catalog

Kite downloads a list of additional map services from its documentation site and offers them in
**Map Provider** under **Online catalog**. The same list brings ADS-B services for the
**[radar](radar-and-adsb.md#ads-b)**. OpenTopoMap is one of its maps. The list is fetched on every
platform; its group is **Online provider catalog** in
**[Settings → Map](../reference/settings.md#online-provider-catalog)**.

### Fetching the list

- **On by default.** The switch is **Fetch the provider list online**.
- **When.** At app start and when you switch it on, if Kite has no saved copy or the saved copy is a
  day old; so at most once a day. **Refresh** fetches it right away while the switch is on.
- **Without network** Kite uses the last copy it downloaded. The line under the switch shows where the
  list came from (**Downloaded …**, **Saved copy from …**, or **No list loaded yet**) and the list's
  own date (**list of …**).
- **Switched off**, Kite stops downloading the list. The maps and ADS-B services of the last copy stay
  available.
- **A failed download** shows **The list could not be downloaded: …** with the reason; the saved copy
  stays in use.
- **What is sent:** one request for the list file to the documentation site on GitHub Pages. It
  carries what every download carries (your IP address and a user agent naming Kite and its version),
  nothing about you, your aircraft or your settings. See [Privacy](../privacy.md#automatic).

### Using a catalog map

Settings → Map → **Online provider catalog** lists every map of the list with its region, a **Terms**
link and its state:

| State | Meaning |
|---|---|
| **Available** | You can pick it in **Map Provider**. |
| **Key needed** | The service needs an API key; enter it first (below). |
| **Offline** | The list marks the service as no longer working. It stays listed but cannot be picked; a note may say why, and **Replaced by …** names the map that takes its place. |
| **Not usable** | Kite cannot build a valid tile address from the entry with the key you entered. Check the key. |

In **Map Provider** a map that is not **Available** is greyed out, with its state in brackets.

**API key and layers.** A map that needs a key or has optional layers gets a button with a gear icon
(**Key and layers**) on its row:

- **API key** — the key from your account at that service; **Get a key** opens the service's page for
  it, where the list names one. The key is stored on this device only, is sent to the service with
  every tile request, and is not written to the diagnostics log.
- **Layers** — one switch per optional layer, such as labels drawn over the imagery. The list decides
  which layers start switched on; your switches are kept. They apply on the 2D map and the 3D globe.

**When the selected map cannot be shown** — the list marks it offline, its key is removed, or the list
no longer has it — the map shows the replacement the list names, otherwise **OpenStreetMap**. Your
choice is kept: once the entry is available again, the map returns.

!!! note "Each service has its own terms"
    **Terms** opens the terms of use of the service behind an entry. Whether your use is allowed by
    them, and with a key what your plan allows, is yours to check.

### Services in the catalog

The services the list carries today, with the credit each of them asks for:

| Service | Kind | Coverage | Credit | Terms |
|---|---|---|---|---|
| [OpenTopoMap](https://opentopomap.org) | Map (topographic, contour lines) | World | Map data: © OpenStreetMap contributors, SRTM. Map style: © OpenTopoMap (CC-BY-SA) | [About / terms](https://opentopomap.org/about) |
| [adsb.fi](https://adsb.fi) | ADS-B traffic | World | Air traffic data by [adsb.fi](https://adsb.fi), a community-driven flight tracker | [Open data terms](https://github.com/adsbfi/opendata) |

### A computer without internet

On Windows, Linux and macOS a file named **`providers.json` next to the program** replaces the online
list. Download it from
[`https://b14ckyy.github.io/Kite-GC/catalog/v1/providers.json`](https://b14ckyy.github.io/Kite-GC/catalog/v1/providers.json)
(the list Kite fetches) on a computer with internet, and put it:

| Copy | Folder |
|---|---|
| Windows and Linux | the folder of the Kite executable; for a portable copy the one with the `.portable` file |
| macOS | the folder that holds `Kite Ground Control.app` |

While the file is there, Kite reads only that file and never downloads the list, whatever the switch
says; the line under the switch reads **Local file providers.json next to Kite** and **Refresh** is
greyed out. Remove the file to go back to the online list. A file Kite cannot read is ignored, and the
diagnostics log names the reason.

## Custom online providers

Many map services deliver their tiles under a URL pattern such as
`https://tiles.example.com/{z}/{x}/{y}.png`, often with an API key from your account at that service.
Enter that pattern in Kite and the service becomes one of your maps, on every platform. An API key is
simply part of the URL.

!!! note "The service's terms are yours to keep"
    Kite fetches what you configure. Whether you may use a service this way — in a ground control
    station, with its tiles kept in Kite's tile cache — and how many requests your plan allows is up
    to the service's terms, and keeping them is your responsibility. Kite does not track a request
    quota.

### Adding a provider

1. In **[Settings → Map → Providers](../reference/settings.md#providers)**, press **Manage** in the
   row **Custom Online Provider**.
2. Press **Add provider** and fill in the form (fields below).
3. Press **Test** to load one tile (see [Testing a provider](#testing-a-provider)), then **Save**.
4. **Close** the dialog and pick the map in **Map Provider**, under **Custom online maps**.

| Field | What to enter |
|---|---|
| **Name** | The name in the map selector. Required; two of your providers cannot have the same name (upper and lower case count as the same). |
| **URL template** | The tile address, starting with `http://` or `https://`, with placeholders: see [The URL template](#the-url-template). |
| **Max zoom** | The highest zoom level in the service's URLs (the highest `{z}`), 1 to 22. A new provider starts at 19. |
| **Tile size** | The pixel size of one tile as the service delivers it: **256 px** (the start value), **512 px** or **128 px**. **Test** sets it for you. |
| **Attribution (optional)** | The credit line the service asks for, for example `© Provider name`. Plain text, shown as typed and without links in the credits line at the bottom of the 2D map. The 3D globe shows no credits. |

How Max zoom and Tile size affect the map: [Tile size and max zoom](#tile-size-and-max-zoom).

![The form for a custom online provider](../assets/guides/custom-maps/online_provider_form.webp)
/// caption
The provider form after a successful **Test**: the tile loaded, and the tile size was set to match it.
///

![A custom online map in use](../assets/guides/custom-maps/online_provider_map.webp)
/// caption
The provider selected as the map: its imagery replaces the built-in maps on the 2D map.
///

### The URL template

Kite fills in these placeholders for every tile, written exactly as shown, in lower case:

| Placeholder | Filled with |
|---|---|
| `{z}` `{x}` `{y}` | Zoom level, column and row of the tile — **required**. Rows are counted from the top (the north), the usual XYZ scheme. |
| `{-y}` | The row counted from the bottom (the south), for a service in **TMS** order — use it **instead of** `{y}`. |
| `{s}` | A subdomain: `a`, `b` or `c`, changing from tile to tile. |
| `{r}` | `@2x` on a high-resolution screen, otherwise nothing — 2D map only; the 3D globe always leaves it empty. Optional. |

Two generic examples (`tiles.example.com` and `YOUR_KEY` stand for the service's host and your key):

```text
https://tiles.example.com/v1/{z}/{x}/{y}.png?key=YOUR_KEY
https://{s}.tiles.example.com/YOUR_KEY/{z}/{x}/{-y}{r}.jpg
```

- Take the pattern and the place of the key from the service's own documentation. Kite sends the
  key only as part of the URL; a service that wants its key in a request header cannot be used.
- `{s}` always means `a`, `b` or `c`. For a service with other subdomain names, write one of them
  into the URL instead.
- Use `{r}` only if the service offers `@2x` tiles under that name.

On **Save** or **Test** Kite checks the form and names a problem under the field. Two messages need
more than their own words:

- **The URL needs the zoom, column and row placeholders.** — `{z}`, `{x}` and `{y}` (or `{-y}`) must
  all be in the template.
- **Unknown placeholder {…}. Allowed: {z} {x} {y} {-y} {s} {r}.** — the template holds a `{…}` Kite
  does not fill in, for example `{Z}`, or one the service expects you to replace by hand, such as
  `{apikey}`: put your key there instead.

### Testing a provider

**Test** loads one tile the way the map does: the tile under the **centre of the 2D map**, at zoom 12,
or at the **Max zoom** if that is lower. The message names the tile as `zoom/column/row` and its pixel
size (**OK: tile … loaded, … × … px**), or why it failed: the server answered, but not with an image
(often an error page: wrong key or URL?), or the request failed with the service's HTTP status (for
example `tile HTTP 403 Forbidden`) or a network error.

When the test tile is square and does not match **Tile size**, Test sets the field to the measured
size (**Tile size set to … px to match the test tile.**). Sizes in between count as the nearest of the
three: 300 px as 256 px, 1024 px as 512 px. Like every field, it is stored only with **Save**.

!!! tip "Test where the service has tiles"
    A regional service — national aerial imagery, for example — has no tiles outside its area, and the
    test fails there even with a correct URL and key. Move the 2D map into the service's area first.

### Tile size and max zoom

**Tile size** decides which level Kite loads for a map zoom:

| Tile size | At map zoom 15 Kite loads | Effect |
|---|---|---|
| **256 px** | level 15 | the usual size |
| **512 px** | level 14, shown at 512 pixels | a quarter of the tiles and requests for the same view; labels at the size the service drew them |
| **128 px** | level 16 | four times as many tiles for the same view |

With the wrong setting the map still lines up, but the tiles are drawn at the wrong scale: 512 px
tiles set as 256 px show half-size labels and cost four times the requests. The 3D globe uses the
tile size as well.

**Max zoom** is the highest level in the service's URLs (the highest `{z}`), whatever the tile size:

- **2D map** — zoomed in beyond that level, it **enlarges the tiles of the highest level**, so a
  service that ends at, say, level 16 does not stop the map there: the 2D map zooms to at least
  level 20.
- **3D globe** — it loads tiles up to the max zoom and no further; closer in, it shows no more detail.
- **Set too high**, the tiles of the levels the service does not have fail: the 2D map has nothing to
  show there, the 3D globe keeps the last level that loaded. Kite does not detect a missing level by
  itself.

### Editing and deleting

In the **Custom Online Providers** dialog:

- **Edit** — after **Save** the 2D map and the 3D globe use the changed provider at once; if it is the
  selected map, it stays selected, also after a rename.
- **Delete** turns into **Really delete?**; press it again to delete. When you delete the selected
  provider, the map and **Map Provider** show **OpenStreetMap**; pick another map there. Adding the
  same provider again creates a new entry, which you select again.

### Cache, keys and privacy

- **Tile cache.** Tiles of your providers go into Kite's
  **[Tile Cache](../reference/settings.md#cache)** like those of the built-in maps (unless the cache is
  off): an area you have viewed works offline, and a cached tile is shown without a new request. Each
  tile is stored under its full URL, key included, and stays after you delete the provider or change
  its key or URL, until the cache drops it to stay within its size or you press **Clear**.
- **The key** is stored in plain text, as part of the URL template, in Kite's settings on your device.
  The URL never goes into the diagnostics log: error messages, test results and the dialog's list show
  the service's host name only.
- **Keys restricted to websites.** Kite requests tiles like a standalone program, without a website
  origin or referrer. A key the service only accepts from certain *allowed origins* or *referrers* is
  therefore likely refused, usually with an HTTP error in **Test**. Create the key without such a
  restriction.
- **Who sees the requests.** The service receives the requests for the tiles you view — see
  [Privacy](../privacy.md#third-party-services-the-app-contacts).

## Custom maps from a folder

On Windows, Linux and macOS, Kite can show map tiles from a **folder on your computer**: no internet
needed, on the 2D map and the 3D globe. You can keep several maps side by side and pick one like any
other map. On Android, iPhone and iPad custom maps are not available, and their settings are not shown.

!!! note "Your tiles, your responsibility"
    Kite does not download tiles for a custom map — you put them into the folder yourself. You are
    responsible for having the right to use the tiles you store. The terms of many map providers do
    not allow downloading their tiles in bulk. Kite shows no attribution line for a custom map.

### The map folder

Kite reads all custom maps from one folder, the **custom map location**. By default that is a
`custom_maps` folder in Kite's app data folder:

| Windows (installed) | Linux (installed) | macOS (installed) | Portable |
|---|---|---|---|
| `%APPDATA%\kite-gc\custom_maps\` | `~/.local/share/kite-gc/custom_maps/` | `~/Library/Application Support/kite-gc/custom_maps/` | `<app>/data/custom_maps/` |

Kite creates the default folder if it does not exist. Moving the flight log database (**Database
Folder**) does not move it. To use another folder — another drive, a USB stick, a network share — see
[Choosing a custom map](#choosing-a-custom-map).

#### Layout

Every folder directly inside the location is **one map**; its folder name is the map's name in the
selector. Inside, the tiles follow the usual `Z/X/Y` layout: one folder per zoom level, in it one folder
per tile column (X), in that one image file per tile, named after its row (Y):

```text
custom_maps/
├── Home field/
│   ├── 15/
│   │   ├── 17000/
│   │   │   ├── 11000.png
│   │   │   └── 11001.png
│   │   └── 17001/
│   │       └── 11000.png
│   └── 16/
│       └── …
└── Coast survey/
    └── …
```

- **XYZ order, rows counted from the top** — the scheme OpenStreetMap uses: row 0 is the northern edge
  of the world. A tile set in **TMS** order (rows counted from the bottom) is not converted and lands
  in the wrong place on the map.
- The **zoom-level folders sit directly in the map folder**, with no extra folder in between. Zoom
  levels 0 to 30 are read.
- Folder and file names are **plain numbers**: `12`, not `012`.
- Tile files are **`.png`, `.jpg`, `.jpeg` or `.webp`**, in upper or lower case; one map may mix them.
  Other files are ignored.
- **One tile size per map**: 256 × 256 pixels, the usual size, or 512 × 512 or 128 × 128. Kite detects
  it, see [The map's tile size](#the-maps-tile-size).
- A map does not need every zoom level. It can start and end at any level and leave levels out.

Kite does **not** list as a map:

- a folder whose name starts with a dot (hidden folders),
- a folder whose name contains a colon `:` or a control character,
- a folder without any tile in the layout above (for example, tiles inside an extra subfolder),
- files lying directly in the location.

### Choosing a custom map

1. Put each map into a folder of its own in the location, as laid out above.
2. In **Map Provider** (**[Settings → Interface → Display](../reference/settings.md#display)**), pick
   the map at the end of the list, under **Custom offline maps**: each is marked **▦**, sorted by name.
3. If the map is not where you are looking, press **Show map area** (below).

The location is set in **Custom Offline Map Location**
(**[Settings → Map → Providers](../reference/settings.md#providers)**). Below it Kite shows how many
maps it found (**Scanning…** while it reads).

| Control | What it does |
|---|---|
| **Choose** | Picks another folder; Kite reads it at once and the selector lists its maps. |
| **Use Default** | Goes back to the default folder. |
| **Show map area** | Only while a custom map is selected: moves the map to the area it covers that is **nearest to the centre of the 2D map**. On the 2D map this switches the view mode to **Free**. In 3D it works only with the **Free** camera; in Follow, Orbit and FPV the camera stays with the aircraft. A map without readable tiles gets a message under the row instead. |
| **Rescan** | Reads the location again, see [After adding tiles: Rescan](#after-adding-tiles-rescan). |

Kite remembers the selected map by its **folder name**. When you change the location and the new one
has a map of the same name, Kite shows that one; otherwise the map shows **OpenStreetMap** until the
map is back or you pick another one.

### How a custom map is shown

#### The map's tile size

A custom map has no tile-size setting: Kite measures a tile of the map's **highest zoom level** and
takes the nearest of **128, 256 and 512 px** (100 px counts as 128 px, 300 px as 256 px, 1024 px as
512 px; for a tile that is not square, the longer side decides). If no tile can be read, the map counts
as 256 px. The map is then drawn like an online provider of that
[tile size](#tile-size-and-max-zoom), on the 2D map and the 3D globe; tiles between the three sizes are
stretched or shrunk a little to fit.

**One size per map.** A folder that mixes tile sizes is not supported: tiles of another size land in
the right place, but squeezed or stretched to the detected size, so their labels and details appear
too small or too large. After replacing a map's tiles with ones of another size, press
[Rescan](#after-adding-tiles-rescan) so the size is detected again.

#### Missing tiles and zoom levels

- **Gaps are filled from lower levels.** Where a tile is missing, the 2D map enlarges the nearest
  lower-level tile that exists, however many levels down. A coarse overview with a detailed patch shows
  no holes around the patch.
- **Outside the tiles the map is empty.** No online map fills in around a custom map.
- **At the ends of its zoom range** the 2D map shows the map one level below the lowest one (built
  from the lowest level, scaled down) and enlarges the highest level up to map zoom 20, or two map
  zooms past the one that shows the highest level, if that is higher. A map with the zoom-level
  folders 8 to 13:

| Tile size | Levels 8–13 at full resolution | One level below (built from level 8) | Empty at map zoom | Highest level enlarged from map zoom |
|---|---|---|---|---|
| 256 px | map zoom 8–13 | map zoom 7 | 6 and lower | 14 |
| 512 px | map zoom 9–14 | map zoom 8 | 7 and lower | 15 |
| 128 px | map zoom 7–12 | map zoom 6 | 5 and lower | 13 |

**On the 3D globe** the same tiles show up to the map's highest level, and where a tile is missing the
lower level stays visible. Below the map's lowest level the globe shows none of it; the "one level
below" step is 2D only.

#### Frames on the 2D map

So that a small detailed patch is not lost on a large map, the 2D map frames every **area** the
selected custom map covers with a thin blue line: a dashed rectangle around it from further out, its
exact outline once you zoom in close, a small circle when zoomed far out. The 3D globe shows no frames.

![A custom offline map with its area framed](../assets/guides/custom-maps/custom_map_frames.webp)
/// caption
A custom offline map selected in **Map Provider**: inside the blue outline the map has its detailed
tiles, outside it only the coarse levels.
///

An area is a patch of connected tiles at the most detailed level that covers the ground:

- A full pyramid around one airfield, from a world overview down to the detail level, is **one** area:
  the airfield, not the world.
- Separate patches, such as two flying sites, are **separate areas**, even when they end at different
  zoom levels.
- Kite keeps at most **64 areas**, most detailed first. Further areas get no frame and **Show map
  area** cannot jump to them; the diagnostics log notes it.
- The frames help you find the tiles; they are not an exact map of every tile.

### Practical notes

#### After adding tiles: Rescan

Kite reads the list of maps, their zoom levels and their tile sizes when it needs them, not
continuously. Press **Rescan** after you:

- add a new map folder or new zoom levels, or replace a map's tiles with ones of another size,
- connect the drive that holds the maps — a **USB stick** or **SD card** plugged in after Kite started,
- notice that new or changed tiles do not show up.

Rescan reads the location again, redraws the selected custom map and rebuilds its index file.

#### When the folder or the drive disappears

- While a custom map is shown, tiles already on screen stay and new ones stay empty.
- The next time Kite reads the location (**Rescan**, **Choose** or the next start), a missing location
  shows an error under the row and no custom maps in the selector; if only the selected map's folder is
  gone, the other maps stay. Either way the map shows **OpenStreetMap**. A missing default folder is
  simply created again.
- Your choice is kept: once the folder is back and Kite has read it again (**Rescan** or a restart),
  the custom map returns.

#### Network folders

A location on a network share works, but every tile is a separate file read over the network, so the
map fills in more slowly than from a local disk. Some network shares do not report changes to their
folders; there the frames can stay out of date after you add tiles — press **Rescan**.

#### The index file in the map folder

For the frames, Kite keeps a small index file, **`.kite-coverage.json`**, in each map's folder and
builds it again when the map's folders change. On a large map the first scan can take a moment; the
tiles show meanwhile and the frames follow. You can delete the file at any time.

When the map folder is **read-only** (a write-protected SD card, a read-only network share), the file
goes into a `custom_maps_index` folder in Kite's app data folder instead — for example
`%APPDATA%\kite-gc\custom_maps_index\` on Windows, or `<app>/data/custom_maps_index/` in portable mode.

#### Not part of the tile cache

Custom-map tiles are read from disk every time and never copied into Kite's **Tile Cache**. The cache
size and **Clear** in **[Settings → Map → Cache](../reference/settings.md#cache)** do not affect them,
and a custom map uses no cache space.

## Where to go next

- Every map setting: **[Settings → Map](../reference/settings.md#map)**, and the **Map Provider** under
  **[Interface → Display](../reference/settings.md#display)**.
- The 3D globe and its terrain: **[3D map](map-3d.md)**.
- Shapes from KML / KMZ files over the map: **[Custom map layers](airspace.md#custom-map-layers)**.
- Offline use of the online maps: **[FAQ](../faq.md#can-i-use-the-maps-offline)**.
