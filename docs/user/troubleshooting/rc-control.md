# RC control isn't reaching the aircraft

Your device shows up and the channels move in the **RC control** panel, but the aircraft doesn't respond
— or a servo only **twitches** when you move an axis instead of holding the commanded position. Find
the heading that matches what you see; the general checks come first, then the firmware-specific
ones. For how RC control works in the first place, see the **[RC control guide](../guides/rc-control.md)**.

!!! warning
    GCS stick control is a safety-critical feature. Test on the bench with props off, and keep a way to
    recover (a physical transmitter, or the FC's failsafe).

## Nothing moves at all

**Cause:** control is not engaged, or the channels have no mapping.

**Fix:**

- **Long-press "Take control".** Streaming never starts automatically: it begins only on the
  long-press engage and runs until you press **Release control** or the deadman stops it (controller
  unplugged, link dropped, app frozen or closed). It keeps running while Kite is in the background or
  minimised.
- **Set the mapping.** A channel with no axis/button assigned sends nothing. Check the per-channel
  mapping in the panel.
- **Watch the engage state text** in the panel: it tells you whether your sticks are actually being
  sent (see the firmware-specific entries below).

## Windows: the gamepad is listed, but its inputs never move

**What you see:** an Xbox-class pad shows up in the **Device** list, but its axes and buttons never move.

**Cause:** Windows never delivers a reading for some pads through its game-controller interface.

**What Kite already does:** it detects that and reads the same pad through Windows' classic **XInput**
interface instead, automatically, with nothing to set. Depending on the pad this happens 1.5 seconds
after it appears or with the first stick movement or button press after that, for example with an Xbox
controller connected over Bluetooth. Pads that already work are not affected.

**Fix:**

- **Sticks feel inverted after an update?** The pad may now be read through the other interface:
  re-learn the mapping in the RC panel (**Learn**).
- **Still nothing?** Set **Settings → Data → Diagnostics → Log Level** to **Debug (verbose)**, plug the pad in,
  open the RC panel and move the sticks. The log then records which game controllers Kite finds, which
  one it streams from and the first reading it gets; attach it when
  **[reporting the problem](reporting-issues.md)**.

## ArduPilot: a servo twitches but doesn't hold

**Cause:** the classic sign of **a physical RC receiver competing with the GCS override**, for example
an mLRS (or ELRS) module feeding **CRSF into a second UART** while Kite sends `RC_CHANNELS_OVERRIDE`
over the MAVLink link. ArduPilot applies the override **only while it keeps arriving and while it's
allowed to**; the moment it doesn't, the physical RC (sticks centred) reasserts. Kite is sending
correctly (continuous stream, standard GCS system ID 255); the fix is on the ArduPilot side.

**Fix:** check, in order:

1. **`RCx_OPTION = 46` ("RC Override Enable").** If you assigned this to a switch, it can **disable**
   MAVLink overrides depending on its position. This is the most common cause. Remove it (set the option
   back to `0`) or make sure the switch is in the enable position.
2. **`RC_OPTIONS`**: the **"Ignore MAVLink Overrides"** bit must **not** be set.
3. **`SYSID_MYGCS` (newer firmware: `MAV_GCS_SYSID`) = `255`.** ArduPilot only accepts overrides from its
   configured GCS system ID; Kite uses **255** (the GCS standard, and ArduPilot's default). If you changed
   it, set it back or match it. On newer firmware also check `MAV_OPTIONS`.
4. **`RC_OVERRIDE_TIME`**: the default **3 s** is fine. As a test, set it to **`-1`** (never time out). If
   the servo now **holds**, the override was arriving intermittently (the link can't carry the RC rate on
   top of telemetry): **lower the RC rate** in the panel until it's steady, then restore
   `RC_OVERRIDE_TIME`.
5. **Isolation test:** temporarily **unplug the physical receiver** (the CRSF/RC UART). If Kite then
   controls cleanly, the receiver was the competitor and one of the settings above is the real fix.

## INAV: only AUX works, sticks do nothing

**Cause:** Kite sends your CH1–16 sticks only while INAV's **`MSP RC OVERRIDE`** mode is **active**,
with a normal receiver and with the receiver set to MSP alike. INAV also keeps an **override
bitmask** of which channels MSP may override.

**Fix:**

- The panel shows *"Override inactive — AUX (CH17+) only …"* vs *"MSP RC OVERRIDE active — controlling
  CH1–16"*. Map an **AUX switch to `MSP RC OVERRIDE`** (or drive it from the GCS) and turn it on.
- If some of your mapped channels aren't included in the override bitmask, use the panel's **Set
  override bitmask** button (applied at runtime).

With the receiver set to **MSP**, the mode has to be set up and switched on in the same way; only the
override bitmask is not checked there.

## PX4: joystick input is ignored

**Cause:** **`COM_RC_IN_MODE`** does not allow a MAVLink/joystick source ("RC only").

**Fix:** the desktop RC panel's banner shows the current value, and when it blocks joystick input
**Allow joystick (set 2)** sets it from Kite. Alternatively, set the parameter in PX4 / QGroundControl.

## Still stuck

Grab the in-app diagnostics log (**Settings → Data → Diagnostics**) with the RC panel open and engaged, and
include your autopilot, firmware version and receiver setup when
**[reporting the problem](reporting-issues.md)**.
