# UI framework & theme

Kite has a small set of **shared UI building blocks** and a fixed **dark theme**. Using them is a hard
rule, not a suggestion: it keeps every panel visually consistent, keeps behaviour (sizing, scaling,
accessibility, transitions) correct for free, and avoids a drift of one-off buttons and inputs.

!!! warning "Reuse, don't reinvent"
    Don't hand-roll buttons, switches, numeric inputs or panel frames. If a shared component is missing a
    capability, **extend the shared component** rather than building a local variant.

There's a live **`PanelPlayground`** component that renders the framework pieces together — handy as a
reference while building UI.

## Design principles

The components below make a panel *look* like Kite. These principles make it *behave* like Kite. A
ground station is read at a glance, outdoors, often while something else needs your attention: every
element that is always there costs that attention. Pull requests that touch the interface are reviewed
against this list.

**1. An element appears only when it has something to say.**
Empty, disabled or irrelevant parts are left out instead of greyed out. The Control tool is on the
navigation rail only while a vehicle that takes commands is connected; the Video widget takes no space
while no video runs; the mission toggle of the replay player exists only when a mission is on the map.
Ask of every new element: in which state is it useless, and can it be gone then?

**2. A hint is not an alert.**
Kite has two levels, and they must not blur:

| | Looks like | Used for |
|---|---|---|
| **Hint** | an **amber** mark on something that is already there — a list entry, a button, a tile. No sound, no dialog, nothing to dismiss | a state worth knowing that needs no action now: the aircraft is inside an airspace, the plan differs from the one on the flight controller, one of two GPS receivers has no fix |
| **Alert** | a message that arrives by itself, with a tone | something that needs a reaction now: a collision warning, lost telemetry, a breached zone |

A new feature almost always needs a hint. Add an alert only when the pilot must act within seconds, and
never for something Kite cannot judge: Kite does not know whether you are cleared to be in an airspace,
so it marks the entry and stays quiet.

**3. Show less, by zoom and by state.**
Do not draw everything always. The 2D map shows large airspaces zoomed out and obstacles zoomed in; the
3D map draws what is near the aircraft; a list shows the nearest entries; the replay player folds away
while it plays. When a view gets crowded, the answer is a rule for what is left out, not a smaller font.

**4. One control, one dialog, one list.**
Every button, switch, number field, panel and dialog is one of the shared components on this page. That
includes their sizes: a control takes the height of its neighbours in the same row, so a button beside
standard-height selects is a standard-height button, whatever it looks like elsewhere. If two panels
solve the same task, they solve it the same way.

**5. Things are left out on purpose.**
Kite plans, monitors and logs; it is not a configurator, and it does not grow into one. Widgets show
values and never command the aircraft. One widget per subject, not a variant for every taste. No usage
statistics leave the app. Before adding a setting, check whether a good default makes it unnecessary;
before adding a panel section, check whether the user needs it in flight. "Not now" is a valid answer
to a feature that is correct but makes the interface heavier.

**6. Decide by what the user has to read, and write the reason down.**
Where two representations are possible, the task decides. Obstacles on the 3D map are columns of their
real height, because their size against the terrain is the information; airfields are icons, because
they must be recognised at any distance. Geozones use colour for their type and the line for their
action, so two zones that behave differently never look the same. State such a reason in the pull
request: it is what the next change will be measured against.

**Colour carries meaning,** so use it only for that meaning: the blue accent for what is interactive,
selected or kept in; **amber** for hints, caution and what is kept out; **red** for danger and errors;
**green** for "in order". Text stays out of the way: a label is a word or two, an explanation is a
tooltip, and every string goes through the translation files.

## Buttons — `panel/Button.svelte`

The single button for the whole app. Pick a **variant** by meaning, not by colour:

| Variant | Use for |
|---|---|
| `standard` | default actions |
| `mode` | mode/selection toggles |
| `data` | the primary "connect / go" action |
| `warning` | caution actions (e.g. connecting state) |
| `danger` | destructive / disconnect actions |
| `compact` | tight toolbar contexts |

- Sizes: `sm` / `md` / `inline`. `disabled` supported. Content is a snippet (`{#snippet}` / children).
- **Heights are a rule, not a choice:** general controls (buttons, selects, text inputs, steppers) are
  **28 px** (`md`); everything that steers the flight or sets flight parameters is **32 px** — put the
  class `ctl-flight` on the container and the kit's controls follow (`--ctl-h`); buttons inside a text
  row use `variant="compact"`; `sm` (24 px) is for dense rows only. A fold-out head (`panel/Foldout.svelte`)
  is 2 px higher than the buttons around it.
- **Icons** come from a named registry in `Button.svelte` (`icon="export"`, …) or an inline SVG string;
  they're monochrome via `currentColor`, so they follow the button's text colour. Add new glyphs to the
  registry rather than embedding ad-hoc SVGs.

```svelte
<Button variant="data" onclick={connect}>{$t('connection.connect')}</Button>
<Button variant="danger" size="sm" icon="trash" onclick={remove} />
```

## Toggles

- **`panel/Toggle.svelte`** — an on/off slide switch for a **boolean / 0–1** setting. `checked` is
  bindable; `onchange` gets the new boolean. Props: `checked`, `disabled`, `id`, `title`.
  ```svelte
  <Toggle bind:checked={settings.showSafehomes} onchange={save} />
  ```
- **`panel/SegmentedToggle.svelte`** — a multi-position switch rendered as **one** element with a sliding
  highlight, for a small **enum / mode** choice. Props: `options: {value,label,icon?}[]`, `value`,
  `onchange(value)`, `size`, `full`, `disabled`. Segments size to their content (long labels like
  "MAVLink" never truncate).
  ```svelte
  <SegmentedToggle
    options={[{value:'msp',label:'MSP'},{value:'mavlink',label:'MAVLink'}]}
    value={protocol} onchange={(v) => protocol = v} />
  ```

**Rule of thumb:** boolean → `Toggle`; a few mutually exclusive options → `SegmentedToggle`; many options
→ a styled `<select>`.

## Numeric input — `NumberStepper.svelte`

**Always** use `NumberStepper` for numbers — never a raw `<input type="number">`. It has +/- buttons,
clamping, sensible rounding and the dark-theme styling. Props: `value` (bindable), `min`, `max`, `step`,
`label`, `disabled`, `placeholder`, `allowEmpty` (empty → `NaN`, for "mixed" in batch edit), `onchange`.

```svelte
<NumberStepper bind:value={radiusM} min={0} max={5000} step={10} label="Radius (m)" />
```

## Panel frame — `panel/PanelShell.svelte`

The reusable frame for app panels. The shell owns the frame, positioning, per-variant sizing, the
scroll/bounding of the content field and the live variant transition — callers only fill the snippet
slots. Variants: `info` · `compact` · `wide-compact` · `advanced` · `fullscreen`. It lives inside the
`.ui-scale` wrapper, so it scales with `--ui-scale` automatically.

Its snippet slots: `headerActions` (buttons on the title line), `toolbar`, `body`, `footer`; the
`detail…` set (`detailActions`, `detailToolbar`, `detail`, `detailFooter`) for the detail pane of the
wider variants; and `params`.

**`panel/Foldout.svelte`** is the collapsible section inside a panel: `title`, a bindable `open`, an
optional `trailing` snippet at the right of its head. Its content is only rendered while it is open.

## Dialogs — `panel/Dialog.svelte`

The shell for modal dialogs with content that can get long. The title stays fixed, the body is the only
part that scrolls (inside a framed field like a panel's, or without frame via `framed={false}` when the
body brings its own framed list), and the `buttons` snippet is a fixed row at the bottom that never
scrolls away. A `<span class="kdlg-spacer">` in the row pushes the buttons before it to the left.
`onclose` is called on Escape and, with `closeOnBackdrop`, on a backdrop click; without `onclose` the
dialog only closes through its buttons. The width is a px number capped at the window, the height at
90 % of it; the safe-area padding comes from the global dialog rule in `src/app.html`, whose class lists
include `.kdlg-backdrop` / `.kdlg-box`. The box takes the focus when it opens unless a field inside
took it. `zIndex` defaults to the layer of `ConfirmDialog`: a dialog that opens a confirm on top of
itself passes a lower one. Declare a dialog outside a `PanelShell`: the shell's blur would trap the
fixed backdrop.

```svelte
<Dialog title={$t('batteryMgr.editTitle')} width={540} onclose={cancel}>
  …form…
  {#snippet buttons()}
    <Button onclick={cancel}>{$t('batteryMgr.cancel')}</Button>
    <span class="kdlg-spacer"></span>
    <Button variant="data" icon="save" onclick={save}>{$t('batteryMgr.save')}</Button>
  {/snippet}
</Dialog>
```

## Safety-gesture controls

For destructive or arming actions, use the deliberate-gesture controls instead of a plain button:

- **`panel/HoldToConfirm.svelte`** — press-and-hold to confirm.
- **`panel/ArmSlider.svelte`** — slide-to-arm.

## Design theme

Kite has its own **dark theme**. The root element is `color-scheme: dark`; the palette:

| Token | Hex | Role |
|---|---|---|
| Accent | `#37a8db` | primary accent / focus / links |
| Body | `#3d3f3e` | app background |
| Panels | `#2e2e2e` | panel / surface background |
| Borders | `#272727` | borders / dividers |
| Muted | `#949494` | secondary text |
| Success | `#59aa29` | ok / active |
| Error | `#d40000` | error / danger |

Plus the warm accent `#f5a623` (orange) used for warnings/highlights and in the brand mark.

- **Font:** `'Segoe UI', Tahoma, sans-serif`.
- **Sizing:** widget content is sized in **`vmin`** (no fixed px) so it scales with the window; the whole
  chrome scales with the global **`--ui-scale`** variable (the `.ui-scale` wrapper).
- **Panels** use glassmorphism where appropriate — `backdrop-filter: blur()` over a semi-transparent
  background. Every blur goes through one of two switches: `var(--glass-blur, blur(6px))` for anything
  that lies on the map (widgets, buttons, chips, the widget column) and `var(--panel-blur, blur(10px))`
  for panel shells and their popups. `html.is-mobile` sets the map switch to `none` (a backdrop blur is
  a framebuffer readback per element and frame — the largest single rendering cost on phones), and
  the low-power mode (`html.kite-low-power`) sets both to `none`.
- Use CSS variables where practical; otherwise the palette hex values above are the source of truth.

## When something's missing

If you need a control the framework doesn't have, extend the shared component (or add a new one under
`components/panel/`) so the whole app benefits — and update this page. Don't fork a private copy.
