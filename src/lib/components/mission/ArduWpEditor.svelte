<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- ArduWpEditor.svelte: the ArduPilot / PX4 fields of the map's waypoint editor, from arduCommandCatalog. Mounted by
     ArduMissionLayer through missionEditorPopup; the handlers read the store at event time, not the props. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { t } from 'svelte-i18n';
  import type { SvelteSet } from 'svelte/reactivity';
  import WpEditorFrame from './WpEditorFrame.svelte';
  import WpEditorRow from './WpEditorRow.svelte';
  import WpEditorStepper from './WpEditorStepper.svelte';
  import { parseDegreesField } from '$lib/helpers/coordinateParse';
  import {
    arduMission, arduSelectWpSingle, arduClearWpSelection, arduUpdateWp, arduRemoveWp, arduReplaceWps,
    groupArduMission, groupEndIndex, moveArduGroup, arduTempEditWp, MAV_FRAME_GLOBAL_RELATIVE_ALT,
    type ArduGroup, type ArduWaypoint,
  } from '$lib/stores/missionArdupilot';
  import {
    CMD, cmdDef, cmdName, cmdRawName, cmdStandaloneCoordinate, cmdIsTakeoff, cmdDefaultParams, cmdDefaultCoordParams,
    locationCommandsByCategory, modifierCommandsByCategory, cmdParams, paramValue, paramDisplay, paramFromDisplay,
    paramDisplayRange, paramUnit, type ParamSpec, type ParamIndex, type VehicleClass, type Firmware,
  } from '$lib/helpers/arduCommandCatalog';
  import { convertAltitude, displayKind, fromDisplayKind, type KindUnits } from '$lib/utils/units';
  import type { AutopilotSystem } from '$lib/stores/autopilotContext';
  import { convertArduAltM } from '$lib/helpers/altConvert';
  import { arduAltRef, arduRefLabel, takeoffAltFloor, withArduRef } from '$lib/helpers/arduAltRef';
  import { arduHasGround, nextArduRefChecked } from '$lib/helpers/arduAglResolve';
  import { locatedAtZero, type ArduPosContext } from '$lib/helpers/arduTakeoffAnchor';

  type Props = {
    /** A group with an anchor; a new `anchorIdx` is a new mount. */
    group: ArduGroup;
    groups: ArduGroup[];
    vehicle: VehicleClass;
    firmware: Firmware;
    system: AutopilotSystem;
    units: KindUnits;
    /** Open "Advanced" sections ('primary' / 'mod-<idx>'), kept by the layer across editors. */
    expandedAdv: SvelteSet<string>;
    posCtx: (wps: ArduWaypoint[]) => ArduPosContext;
    /** Before an edit that can move the anchor: the map, not the editor, moves. */
    onAnchorEdit: () => void;
  };
  let { group, groups, vehicle, firmware, system, units, expandedAdv, posCtx, onAnchorEdit }: Props = $props();

  type Field = { pidx: ParamIndex; spec: ParamSpec; value: number };
  type ArduMod = ArduGroup['modifiers'][number];

  const idx = $derived(group.anchorIdx);
  const wp = $derived(group.anchor!);
  const def = $derived(cmdDef(wp.command));
  const live = () => get(arduMission)[idx];

  const locGroups = $derived(locationCommandsByCategory(vehicle, firmware));
  // An out-of-catalog / non-location command stays selectable, so it round-trips.
  const inCatalog = $derived(locGroups.some((g) => g.cmds.some((c) => c.id === wp.command)));
  const modGroups = $derived(modifierCommandsByCategory(vehicle, firmware));

  /** Leading modifiers that belong to no waypoint stay first: the first movable group has an anchor. */
  const firstMovableGroup = (gs: ArduGroup[]) => gs.findIndex((g) => g.anchor !== null);
  const groupPos = $derived(groups.indexOf(group));

  function paramFields(w: ArduWaypoint): { normal: Field[]; advanced: Field[] } {
    const out = { normal: [] as Field[], advanced: [] as Field[] };
    const params = cmdParams(w.command, firmware, vehicle);
    if (!params) return out;
    for (const pidx of [1, 2, 3, 4, 5, 6, 7] as ParamIndex[]) {
      const spec = params[pidx];
      if (!spec) continue;
      // params 5/6/7 are stored in x/y/z (lat/lon/alt) — read them raw for non-coordinate commands.
      const value = paramValue(spec, pidx <= 4 ? [w.param1, w.param2, w.param3, w.param4][pidx - 1] : [w.lat, w.lon, w.alt][pidx - 5]);
      (spec.advanced ? out.advanced : out.normal).push({ pidx, spec, value });
    }
    return out;
  }

  /** A value outside the enum shows its first entry, as a select without a selected option does. */
  const enumShown = (f: Field) => (f.spec.enumValues!.includes(f.value) ? f.value : f.spec.enumValues![0]);

  // The toggle says why AGL is missing from its cycle, and shows an AGL altitude that cannot be resolved.
  let refFlag = $state<'locked' | 'noTerrain' | null>(null);
  $effect(() => {
    const w = wp;
    const i = idx;
    if (cmdIsTakeoff(w.command)) { refFlag = null; return; }
    let current = true;
    untrack(() => {
      const wps = get(arduMission);
      void arduHasGround(wps, i, posCtx(wps)).then((ok) => {
        if (current) refFlag = ok ? null : arduAltRef(w) === 'agl' ? 'locked' : 'noTerrain';
      });
    });
    return () => { current = false; };
  });

  /** The store drops `arduTempEditWp` when the primary changes, so a view-mode editor is re-opened after it. */
  function reselect(i: number, edit: () => void = () => {}) {
    const temp = get(arduTempEditWp) !== null;
    edit();
    if (i >= 0) arduSelectWpSingle(i); else arduClearWpSelection();
    if (temp) arduTempEditWp.set(i);
  }

  function moveGroup(dir: -1 | 1) {
    const wps = get(arduMission);
    const gs = groupArduMission(wps);
    const gi = gs.findIndex((g) => g.anchorIdx === group.anchorIdx);
    if (gi < 0 || gi + dir < firstMovableGroup(gs) || gi + dir >= gs.length) return;
    const next = moveArduGroup(wps, gi, dir < 0 ? gi - 1 : gi + 2);
    if (next === wps) return;
    const anchor = gs[gi].anchor;
    arduReplaceWps(next);
    reselect(anchor ? next.indexOf(anchor) : -1);
  }

  function removeGroup() {
    const drop = new Set([group.anchorIdx, ...group.modifiers.map((m) => m.idx)]);
    arduReplaceWps(get(arduMission).filter((_, i) => !drop.has(i)));
    // The whole set: a stale index would draw the item that moves up into it as selected.
    arduClearWpSelection();
  }

  function setParam(targetIdx: number, pidx: number, value: number) {
    const cur = get(arduMission)[targetIdx];
    if (!cur) return;
    const patch = { ...cur };
    if (pidx === 1) patch.param1 = value;
    else if (pidx === 2) patch.param2 = value;
    else if (pidx === 3) patch.param3 = value;
    else if (pidx === 4) patch.param4 = value;
    else if (pidx === 5) patch.lat = value; // params 5/6/7 = x/y/z
    else if (pidx === 6) patch.lon = value;
    else patch.alt = value;
    arduUpdateWp(targetIdx, patch);
  }

  function commitParam(targetIdx: number, pidx: ParamIndex, v: number) {
    const target = get(arduMission)[targetIdx];
    const spec = target ? cmdParams(target.command, firmware, vehicle)?.[pidx] : undefined;
    setParam(targetIdx, pidx, spec ? paramFromDisplay(spec, v, units) : v);
  }

  async function changeCommand(e: Event & { currentTarget: HTMLSelectElement }) {
    const sel = e.currentTarget;
    const newCmd = Number(sel.value);
    const wps = get(arduMission);
    const cur = wps[idx]; if (!cur) return;
    let next: ArduWaypoint = { ...cur, command: newCmd, ...cmdDefaultParams(newCmd, firmware, vehicle) };
    // A take-off is never above the ground at the item: it goes to REL, at the same height where the terrain allows.
    const ref = arduAltRef(cur);
    if (cmdIsTakeoff(newCmd) && (ref === 'agl' || ref === 'trn')) {
      const ctx = posCtx(wps);
      const relAlt = await convertArduAltM(wps, idx, 'rel', ctx);
      if (relAlt == null && ref === 'agl') {
        // Without ground at the item it keeps AGL and cannot become a take-off; with it, AMSL needs no start ground.
        const amsl = await convertArduAltM(wps, idx, 'amsl', ctx);
        if (amsl == null) { sel.value = String(cur.command); return; }
        next = withArduRef(next, 'amsl', amsl);
      } else {
        next = withArduRef(next, 'rel', relAlt ?? cur.alt);
      }
      // The select keeps the pick across a render: back to the stored command.
      if (live() !== cur) { sel.value = String(live()?.command ?? cur.command); return; }
    }
    // An ArduPilot take-off stands at the start point, not at its coordinates. A waypoint left at 0/0 would take
    // the map there.
    const toTakeoff = cmdIsTakeoff(newCmd);
    if (system === 'ardupilot' && toTakeoff !== cmdIsTakeoff(cur.command) && (toTakeoff || !locatedAtZero(next))) onAnchorEdit();
    arduUpdateWp(idx, { ...next, alt: takeoffAltFloor(next, next.alt, units) });
  }

  function commitAlt(v: number) {
    const cur = live(); if (!cur) return;
    arduUpdateWp(idx, { ...cur, alt: takeoffAltFloor(cur, fromDisplayKind(v, 'altitude', units), units) });
  }

  // Keeps the height. Without a ground reference the number stays; an AGL item without ground keeps AGL (TRN
  // included: from there the number would leave unconverted), one whose start lacks it goes to AMSL.
  async function cycleRef() {
    const wps = get(arduMission);
    const cur = wps[idx]; if (!cur) return;
    const ctx = posCtx(wps);
    if (arduAltRef(cur) === 'agl' && !(await arduHasGround(wps, idx, ctx))) return;
    let ref = await nextArduRefChecked(wps, [idx], arduAltRef(cur), firmware, ctx);
    let conv = await convertArduAltM(wps, idx, ref, ctx);
    if (conv == null && arduAltRef(cur) === 'agl') {
      // The ground at the start may be the missing one: AMSL needs only the item's.
      ref = 'amsl';
      conv = await convertArduAltM(wps, idx, ref, ctx);
      if (conv == null) return;
    }
    // Changed while the elevations were read: the converted number is stale.
    if (live() !== cur) return;
    arduUpdateWp(idx, withArduRef(cur, ref, takeoffAltFloor(cur, conv ?? cur.alt, units)));
  }

  let latEl = $state<HTMLInputElement | null>(null);
  let lonEl = $state<HTMLInputElement | null>(null);
  function applyCoordChange() {
    const newLat = parseDegreesField(latEl?.value ?? '', 90);
    const newLon = parseDegreesField(lonEl?.value ?? '', 180);
    if (isNaN(newLat) || isNaN(newLon)) return;
    const cur = live(); if (!cur) return;
    onAnchorEdit();
    arduUpdateWp(idx, { ...cur, lat: Math.round(newLat * 1e7), lon: Math.round(newLon * 1e7) });
  }

  function addModifier(value: string) {
    const newCmd = Number(value);
    if (!newCmd) return;
    const cur = live();
    const standalone = cmdStandaloneCoordinate(newCmd);
    const coord = cmdDefaultCoordParams(newCmd); // params 5/6/7 defaults (data-in-x/y/z commands)
    const mod: ArduWaypoint = {
      command: newCmd, frame: MAV_FRAME_GLOBAL_RELATIVE_ALT, ...cmdDefaultParams(newCmd, firmware, vehicle),
      lat: standalone && cur ? cur.lat : (coord.x ?? 0),
      lon: standalone && cur ? cur.lon : (coord.y ?? 0),
      alt: coord.z ?? 0, autocontinue: true,
    };
    // A JUMP_TAG goes before the waypoint (the FC resumes at the next nav item after the tag); every other
    // modifier acts on this waypoint and trails it.
    const leading = newCmd === CMD.JUMP_TAG;
    const at = leading ? group.anchorIdx : groupEndIndex(group);
    const updated = [...get(arduMission)];
    updated.splice(at, 0, mod);
    arduReplaceWps(updated);
    // Inserting before the anchor shifts it down one; keep the editor on the same waypoint.
    reselect(leading ? idx + 1 : idx);
  }

  function removeModifier(m: ArduMod) {
    reselect(m.idx < idx ? idx - 1 : idx, () => arduRemoveWp(m.idx));
  }

  function toggleAdv(e: MouseEvent, key: string) {
    e.preventDefault(); e.stopPropagation();
    if (expandedAdv.has(key)) expandedAdv.delete(key); else expandedAdv.add(key);
  }
</script>

{#snippet header()}
  <span class="wpe-num">{$t('missionLayer.wpHeader', { values: { number: idx + 1 } })}</span>
  <span class="wpe-type-name">{cmdName(wp.command)}</span>
  <span class="wpe-canonical wpe-end">{cmdRawName(wp.command)}</span>
{/snippet}

{#snippet typeRow()}
  <WpEditorRow label={$t('missionLayer.type')}>
    <select class="wpe-row-select" value={wp.command} onchange={changeCommand}>
      {#if !inCatalog}<option value={wp.command}>{cmdName(wp.command)}</option>{/if}
      {#each locGroups as g}
        <optgroup label={g.category}>
          {#each g.cmds as c}<option value={c.id}>{c.friendlyName}</option>{/each}
        </optgroup>
      {/each}
    </select>
  </WpEditorRow>
{/snippet}

{#snippet paramRow(f: Field, targetIdx: number)}
  {#if f.spec.enumStrings && f.spec.enumValues}
    <WpEditorRow label={f.spec.label} tooltip={f.spec.tooltip} unit={f.spec.units}>
      <select class="wpe-row-select" value={enumShown(f)} onchange={(e) => commitParam(targetIdx, f.pidx, Number(e.currentTarget.value))}>
        {#each f.spec.enumValues as v, i}<option value={v}>{f.spec.enumStrings[i]}</option>{/each}
      </select>
    </WpEditorRow>
  {:else}
    {@const range = paramDisplayRange(f.spec, units)}
    <WpEditorRow label={f.spec.label} tooltip={f.spec.tooltip}>
      <!-- The range is rounded inward, the value to the nearest: at a limit the field must not sit outside it. -->
      <WpEditorStepper
        value={Math.min(range.max ?? Infinity, Math.max(range.min ?? -Infinity, paramDisplay(f.spec, f.value, units)))}
        step={f.spec.decimals && f.spec.decimals > 0 ? Math.pow(10, -f.spec.decimals) : 1}
        min={range.min} max={range.max} decimals={f.spec.decimals ?? 0} unit={paramUnit(f.spec, units)}
        oncommit={(v) => commitParam(targetIdx, f.pidx, v)}
      />
    </WpEditorRow>
  {/if}
{/snippet}

{#snippet paramRows(w: ArduWaypoint, targetIdx: number, advKey: string)}
  {@const fields = paramFields(w)}
  {#each fields.normal as f (f.pidx)}{@render paramRow(f, targetIdx)}{/each}
  {#if fields.advanced.length}
    {@const open = expandedAdv.has(advKey)}
    <button type="button" class="wpe-adv-toggle" onclick={(e) => toggleAdv(e, advKey)}>{open ? '▴' : '▾'} {$t('missionLayer.advanced')}</button>
    <div class="wpe-adv-body" hidden={!open}>
      {#each fields.advanced as f (f.pidx)}{@render paramRow(f, targetIdx)}{/each}
    </div>
  {/if}
{/snippet}

{#snippet modHeader(m: ArduMod)}
  {m.idx + 1} {cmdName(m.wp.command)} <span class="wpe-canonical">{cmdRawName(m.wp.command)}</span>{#if cmdDef(m.wp.command)?.appliesTo === 'next'}{' '}<span class="wpe-applies">{$t('missionLayer.appliesNext')}</span>{/if}
{/snippet}

{#snippet modBody(m: ArduMod)}
  {@render paramRows(m.wp, m.idx, `mod-${m.idx}`)}
{/snippet}

{#snippet addModOptions()}
  <option value="" selected disabled>{$t('missionLayer.addModifier')}</option>
  {#each modGroups as g}
    <optgroup label={g.category}>
      {#each g.cmds as c}<option value={c.id}>{c.friendlyName}</option>{/each}
    </optgroup>
  {/each}
{/snippet}

<WpEditorFrame
  class="wp-editor-popup-ardu"
  {header}
  mods={group.modifiers}
  {modHeader}
  {modBody}
  modRemoveTitle={() => $t('missionLayer.removeModifier')}
  onModRemove={removeModifier}
  {addModOptions}
  onAddMod={addModifier}
  canMoveUp={groupPos > firstMovableGroup(groups)}
  canMoveDown={groupPos < groups.length - 1}
  onMoveUp={() => moveGroup(-1)}
  onMoveDown={() => moveGroup(1)}
  onRemove={removeGroup}
>
  {@render typeRow()}
  {#if def?.specifiesCoordinate}
    <WpEditorRow label={$t('missionLayer.alt')}>
      <!-- Negative is a waypoint below home (a launch from a hill); a take-off keeps a height above 0 (PX4 rejects it, Plane ends it at once). -->
      <WpEditorStepper
        value={displayKind(wp.alt, 'altitude', units, 0)} step={1} min={def.isTakeoff ? 1 : undefined} decimals={0}
        unit={convertAltitude(0, units.altitudeUnit).unit} oncommit={commitAlt}
      />
      <button
        class="wpe-toggle" class:wpe-toggle-warn={refFlag === 'locked'} onclick={cycleRef}
        title={refFlag ? $t(refFlag === 'locked' ? 'missionLayer.aglLocked' : 'missionLayer.aglNoTerrain') : undefined}
      >{arduRefLabel(wp)}</button>
    </WpEditorRow>
    <!-- ArduPilot ignores a take-off's coordinates: no fields. PX4 flies to them, 0/0 too. -->
    {#if !def.isTakeoff || system !== 'ardupilot'}
      <WpEditorRow label={$t('missionLayer.lat')}>
        <input type="text" class="wpe-coord-input" bind:this={latEl} value={(wp.lat / 1e7).toFixed(7)} onchange={applyCoordChange} />
      </WpEditorRow>
      <WpEditorRow label={$t('missionLayer.lon')}>
        <input type="text" class="wpe-coord-input" bind:this={lonEl} value={(wp.lon / 1e7).toFixed(7)} onchange={applyCoordChange} />
      </WpEditorRow>
    {/if}
  {/if}
  {@render paramRows(wp, idx, 'primary')}
</WpEditorFrame>
