# FC Config

The **FC Config** tool shows the connected flight controller at a glance and gives you its full
parameter list to read and change, with one interface for INAV, ArduPilot and PX4.

!!! warning "Changes take effect at once"
    A value you set is active on the flight controller the moment it arrives, in flight too. While
    the vehicle is armed, a banner above the parameter list reminds you of it. Change a parameter in
    flight only when you know what the change does.

Kite does not explain what the individual parameters do. For that, see the documentation of your
firmware: [INAV](https://github.com/iNavFlight/inav/wiki),
[ArduPilot](https://ardupilot.org/ardupilot/) or [PX4](https://docs.px4.io/).

## When the tool is there

**FC Config** is on the navigation rail while a vehicle is connected that Kite can read parameters
from:

| Firmware | Link |
|---|---|
| **INAV** | MSP, also INAV over MAVLink ([MSP/MAV](connecting.md#inav-over-mavlink-mspmav)) |
| **ArduPilot** | MAVLink |
| **PX4** | MAVLink |

It is not there on a telemetry-only link. It is on by default;
the **FC Config** switch in
**[Settings → Data → Telemetry](../reference/settings.md#telemetry)** removes it from the rail.

When the vehicle disconnects, the tool leaves the rail. Loaded values and changes you have not sent
yet are dropped with it.

## Status tab

A live overview of the flight controller:

- **Flight controller**: firmware, board, craft name, vehicle type, FC ID and the link.
- **Arming**: ready, armed, or what keeps the vehicle from arming.
- **Sensors**: the state of each sensor and, where the flight controller reports it, the hardware
  type configured for it.
- **System**, **Battery**, **GPS** and **Storage and logging** (on INAV with the log device and the
  space used on flash or SD card).
- **Flight modes**: the modes with their channel and range; on INAV and ArduPilot the active one is
  marked.
- **Ports**: the serial ports and what each one is used for.
- **Attitude**: a 3D model of the aircraft, seen from behind, that follows roll and pitch, with a
  compass for the heading and the three values below. On a phone or tablet, and where the 3D view cannot
  start, a 2D top view shows the same.

A card or row the firmware does not report is left out.

The live values come from the telemetry Kite receives anyway. Ports, flight modes, sensor types and
storage are read from the flight controller once when the tab opens: **Reload configuration** reads
them again, for example after you changed a port. Over MSP/MAV the Status tab reads the live values
itself, a few seconds apart.

## Parameters tab

### Loading the list

Opening the tab reads nothing from the flight controller; **Load parameters** starts it. On a slow
radio link a full read takes a while. A progress bar with **Cancel** shows while it runs.

- **ArduPilot and PX4** read the whole list in one go. **Reload** reads it again.
- **INAV** shows the list from the [descriptions](#descriptions) right away. After **Load
  parameters**, Kite reads the values of the rows on screen and goes on as you scroll; **Load all**
  reads every value at once. Without descriptions, **Load parameters** reads the whole list from the
  flight controller.

Each row shows the name, the value with its unit, the range and the default, and the first line of
the description. Click a row for the full description, the **Reboot required** and **Read-only**
tags and, for long value lists and bitmasks, what each value or bit means. In a narrow panel (a
phone, a small window) the row shows name and value only; range, default and description are in the
opened row.

### Changing values

Change a value in its row: the row is marked, **Set** sends this one parameter, and the undo button
next to it brings back the value the flight controller holds. **Set All** sends every change in list
order; a change that fails keeps its error and the rest still go out. A line above the list then shows how many
were set and how many failed.

After sending, the row shows the value the flight controller confirmed. When that goes wrong, the
row says why:

- **Rejected**: the flight controller refused the value, and the row shows the value it kept.
- **No answer**: the flight controller did not confirm; it may or may not hold the value. Your change
  stays in the row, and **Set** sends it again.
- Other errors (**Invalid**, **Not supported**, …) keep your change in the row so you can correct it.

A change to a parameter tagged **Reboot required** brings up a banner saying so; Kite does not
restart the flight controller for you.

The firmwares differ in how values are kept and checked:

| | INAV | ArduPilot, PX4 |
|---|---|---|
| **Storing** | A set value is active at once, but held only in the flight controller's working memory: the **Save to EEPROM** button turns amber. Pressing it stores the values; a restart without saving discards it. Saving works only while disarmed. | The flight controller stores every value as it is set; there is no save button. |
| **Range** | The number field stays inside the range the flight controller reports. | The range is a recommendation from the descriptions. A value outside it is marked **Outside the recommended range** and can still be set. |

### Search and filters

**Search parameters** finds a text in the name, the descriptive name and the description.
**Unsent** shows the rows with changes you have not sent yet. **Non-default** shows the
values that differ from their default; the button appears only when defaults are known. On INAV it
filters only the values loaded so far, and a banner offers **Load all**.

### When parameter access is locked

The panel sends nothing of its own to the flight controller:

- while Kite is still setting up the connection;
- while [RC control](rc-control.md) is engaged. A running read or **Set All** stops when it engages.

A banner names the reason, and the buttons that read or write are greyed out. This covers the
Status tab's reads too.

Leaving the Parameters tab stops a running read. A running **Set All** goes on while you switch
between the tabs of the panel; it stops when you close the panel or open another tool, and a line
then says how many changes were not sent. Those stay in their rows. Parking the panel (clicking its
rail icon again) stops nothing. What is loaded and changed stays until the vehicle disconnects.

## Descriptions

Descriptions, units, value names and, on ArduPilot and PX4, ranges come from outside the parameter
list: for INAV from the INAV project's settings file, for ArduPilot from ArduPilot's parameter
repository, and on PX4 the flight controller supplies them itself or names where to fetch them.

Kite fetches them once per firmware version and keeps them; after that the list has them without
internet. INAV fetches them when you open the Parameters tab, ArduPilot and PX4 with the first load.
Without them the list works as well, only without descriptions, and a banner with **Retry** says why
(offline, nothing published for this version).

On INAV and ArduPilot, when there is no set for exactly your firmware version (a version not
published yet, and always for a pre-release), Kite uses the set of a neighbouring version and shows
**Descriptions are from a neighbouring firmware version**. **Refresh** downloads them again, for
example once your version is published; the close button hides the notice for this session.

## Where to go next

- Getting the vehicle connected: **[Connecting](connecting.md)**.
- Why RC control locks the panel: **[RC control](rc-control.md)**.
- The switch for the tool: **[Settings reference](../reference/settings.md#telemetry)**.
