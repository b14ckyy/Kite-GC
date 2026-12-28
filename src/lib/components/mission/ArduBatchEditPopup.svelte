<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Batch edit for the selected ArduPilot/PX4 waypoints: one Apply = one undo step; "---" marks values that
  // differ. Altitudes are metres in the store, the user's unit on screen.
  import { t } from 'svelte-i18n';
  import { get } from 'svelte/store';
  import {
    arduMission, arduSelectedWpIndices, arduVehicleClass, arduUpdateWp, arduClearWpSelection,
    arduBeginUndoGroup, arduEndUndoGroup, arduReplaceWps,
    groupArduMission, groupEndIndex,
    MAV_FRAME_GLOBAL_RELATIVE_ALT,
    type ArduWaypoint,
  } from '$lib/stores/missionArdupilot';
  import {
    CMD, cmdHasLocation, cmdIsTakeoff, cmdStandaloneCoordinate, cmdDefaultCoordParams, modifierCommandsByCategory,
  } from '$lib/helpers/arduCommandCatalog';
  import { ARDU_REF_LABEL, arduAltRef, takeoffAltFloor, takeoffMinM, withArduRef, type ArduAltRef } from '$lib/helpers/arduAltRef';
  import { arduHasGround, nextArduRefChecked } from '$lib/helpers/arduAglResolve';
  import { autopilotSystem } from '$lib/stores/autopilotContext';
  import { arduTakeoffAnchor, arduTakeoffFallback } from '$lib/stores/arduTakeoffAnchor';
  import { arduClimbOut } from '$lib/stores/startPoint';
  import { arduPosContext } from '$lib/helpers/arduTakeoffAnchor';
  import { convertArduAltM } from '$lib/helpers/altConvert';
  import { settings } from '$lib/stores/settings';
  import type { ArduAction } from '$lib/stores/surveyPattern.svelte';
  import UnitStepper from '$lib/components/UnitStepper.svelte';
  import SurveyArduAction from '$lib/components/mission/SurveyArduAction.svelte';
  import BatchEditFrame from './BatchEditFrame.svelte';
  import BatchRow from './BatchRow.svelte';

  const firmware = $derived($autopilotSystem === 'px4' ? 'px4' : 'ardupilot');
  const units = $derived($settings.interface);
  // Same modifier set as the single-waypoint editor's "+ Add modifier" (includes Change Speed, servo,
  // relay, camera, delay …) — flattened to ids for the picker dropdown.
  const actionCmds = $derived(
    modifierCommandsByCategory($arduVehicleClass, firmware).flatMap((g) => g.cmds.map((c) => c.id)),
  );

  // ── Selected WPs + the location subset (alt/frame/action apply to located WPs) ──
  const selWps = $derived(
    [...$arduSelectedWpIndices]
      .sort((a, b) => a - b)
      .map((i) => ({ i, wp: $arduMission[i] }))
      .filter((x): x is { i: number; wp: ArduWaypoint } => !!x.wp),
  );
  const selKey = $derived(selWps.map((x) => x.i).join(','));
  const locWps = $derived(selWps.filter((x) => cmdHasLocation(x.wp.command)));
  const frames = $derived(new Set(locWps.map((x) => arduAltRef(x.wp))));
  const frameMixed = $derived(frames.size > 1);
  const frameCommon = $derived(frames.size === 1 ? [...frames][0] : null);
  // Negative is a waypoint below home; a take-off keeps a height above 0 (`takeoffMinM`).
  const takeoffMin = $derived(takeoffMinM(units));
  const hasTakeoff = $derived(locWps.some((x) => cmdIsTakeoff(x.wp.command)));

  // ── Editable field state (metres; NaN = "mixed/empty") ──────────────
  let altM = $state(NaN);
  let relM = $state(0);
  let pendingAction = $state<ArduAction | null>(null);
  let initAlt = NaN;
  let busy = $state(false);
  let aglLocked = $state(false);

  /** Common raw value across a list, or NaN if they differ / empty. */
  function commonRaw(vals: number[]): number {
    return vals.length > 0 && vals.every((v) => v === vals[0]) ? vals[0] : NaN;
  }

  // An entry in feet is rounded to cm, so the stored mission gets no 49.9872 m.
  const cm = (m: number) => Math.round(m * 100) / 100;

  function load() {
    aglLocked = false;
    initAlt = commonRaw(locWps.map((x) => x.wp.alt));
    altM = Number.isNaN(initAlt) ? NaN : initAlt;
    relM = 0;
    pendingAction = null;
  }

  // Converts every selected location WP to one reference, one undo step; a mixed selection goes to REL first.
  // Without a ground reference the number is kept; an AGL item without ground keeps AGL, TRN included.
  async function cycleFrame() {
    if (busy || locWps.length === 0) return;
    busy = true;
    try {
      const wps = get(arduMission);
      const ctx = arduPosContext(get(autopilotSystem), wps, get(arduTakeoffAnchor), get(arduTakeoffFallback), get(arduClimbOut));
      const sel = locWps;
      // A take-off in the selection keeps the cycle to REL / AMSL; AGL only where every item has terrain data.
      for (const { i, wp } of sel) {
        if (arduAltRef(wp) === 'agl' && !(await arduHasGround(wps, i, ctx))) { aglLocked = true; return; }
      }
      let target: ArduAltRef = frameMixed
        ? 'rel'
        : await nextArduRefChecked(wps, sel.map((x) => x.i), frameCommon ?? 'rel', firmware, ctx);
      const plan = async (to: ArduAltRef) => {
        const out: { i: number; wp: ArduWaypoint }[] = [];
        for (const { i, wp } of sel) {
          const conv = await convertArduAltM(wps, i, to, ctx);
          if (conv == null && arduAltRef(wp) === 'agl') return null;
          out.push({ i, wp: withArduRef(wp, to, takeoffAltFloor(wp, conv ?? wp.alt, units)) });
        }
        return out;
      };
      let edits = await plan(target);
      // Only the start's ground is missing: AMSL needs the items' ground alone.
      if (!edits && target === 'rel' && sel.every((x) => arduAltRef(x.wp) === 'agl')) { target = 'amsl'; edits = await plan(target); }
      if (!edits) { aglLocked = true; return; }
      // An item changed while the elevations were read: the converted numbers are stale.
      const now = get(arduMission);
      if (sel.every(({ i, wp }) => now[i] === wp)) {
        arduBeginUndoGroup();
        try {
          for (const { i, wp } of edits) arduUpdateWp(i, wp);
        } finally {
          arduEndUndoGroup();
        }
      }
    } finally {
      busy = false;
    }
    load();
  }

  /** Build a DO_ action item for `anchor` — standalone-coordinate actions (e.g. ROI) take the anchor's
   *  position; others keep their catalog coordinate defaults. Mirrors the layer's add-modifier insert. */
  function buildActionWp(a: ArduAction, anchor: ArduWaypoint): ArduWaypoint {
    const standalone = cmdStandaloneCoordinate(a.command);
    const coord = cmdDefaultCoordParams(a.command);
    return {
      command: a.command, frame: MAV_FRAME_GLOBAL_RELATIVE_ALT,
      param1: a.param1, param2: a.param2, param3: a.param3, param4: a.param4,
      lat: standalone ? anchor.lat : (coord.x ?? 0),
      lon: standalone ? anchor.lon : (coord.y ?? 0),
      alt: coord.z ?? 0, autocontinue: true,
    };
  }

  /** Insert the action into each selected location WP's group (descending so insert indices stay valid).
   *  A JUMP_TAG leads its waypoint (the FC resumes at the next nav WP after the tag), every other
   *  modifier trails it — matching the single-editor's add-modifier placement. */
  function appendAction(a: ArduAction, selAnchors: Set<number>) {
    const wps = get(arduMission);
    const groups = groupArduMission(wps);
    const leading = a.command === CMD.JUMP_TAG;
    const inserts: { at: number; mod: ArduWaypoint }[] = [];
    for (const g of groups) {
      if (g.anchor && selAnchors.has(g.anchorIdx)) {
        inserts.push({ at: leading ? g.anchorIdx : groupEndIndex(g), mod: buildActionWp(a, g.anchor) });
      }
    }
    inserts.sort((x, y) => y.at - x.at);
    const out = [...wps];
    for (const { at, mod } of inserts) out.splice(at, 0, mod);
    arduReplaceWps(out);
  }

  function apply() {
    if (busy) return;
    const targets = locWps; // snapshot the selection before mutating
    // Altitude: relative delta wins if given, else absolute set (frames must be uniform).
    const relDelta = !Number.isNaN(relM) && relM !== 0 ? cm(relM) : 0;
    const absAlt = cm(altM);
    const absChanged = !frameMixed && !Number.isNaN(altM) && altM !== initAlt;
    const altEdits = targets.flatMap(({ i, wp }) => {
      if (relDelta !== 0) {
        return [{ i, wp: { ...wp, alt: takeoffAltFloor(wp, wp.alt + relDelta, units) } }];
      }
      if (absChanged && wp.alt !== absAlt) return [{ i, wp: { ...wp, alt: takeoffAltFloor(wp, absAlt, units) } }];
      return [];
    });
    // Nothing to change: no undo step, redo kept.
    if (altEdits.length === 0 && !pendingAction) { load(); return; }
    busy = true;
    const selAnchors = new Set(targets.map((x) => x.i));
    let structural = false; // an action append inserts items → selection indices shift
    arduBeginUndoGroup(); // whole batch apply = one undo step
    try {
      for (const { i, wp } of altEdits) arduUpdateWp(i, wp);
      // Action append (after the alt edits → indices unchanged; append shifts indices last).
      if (pendingAction) { appendAction(pendingAction, selAnchors); structural = true; }
    } finally {
      arduEndUndoGroup();
      busy = false;
    }
    // An action append shifts every later index, so the stored selection is stale → drop it (which
    // closes the popup). Value-only edits keep the selection so the popup stays open for further tweaks.
    if (structural) arduClearWpSelection();
    else load(); // refresh diff state + reset relative change
  }
</script>

<BatchEditFrame owner="ardu" {selKey} count={selWps.length} {busy} onload={load} onapply={apply}>
  {#if locWps.length}
    <BatchRow
      label={$t('missionLayer.alt')}
      ref={{
        text: ARDU_REF_LABEL[frameCommon ?? 'rel'], mixed: frameMixed, title: $t('batch.frameHint'),
        disabled: busy, onclick: cycleFrame,
      }}
      warn={aglLocked ? $t('missionLayer.aglLocked') : frameMixed ? $t('batch.mixedFrameWarn') : ''}
    >
      <UnitStepper
        kind="altitude"
        settings={units}
        bind:value={altM}
        min={hasTakeoff ? takeoffMin : undefined}
        displayStep={1}
        decimals={0}
        allowEmpty
        placeholder="---"
        disabled={frameMixed || busy}
      />
    </BatchRow>
    <BatchRow label={$t('batch.relAlt')}>
      <UnitStepper kind="altitude" settings={units} bind:value={relM} displayStep={1} decimals={0} disabled={busy} />
    </BatchRow>

    <div class="bp-action">
      <SurveyArduAction
        label={$t('batch.addAction')}
        value={pendingAction}
        {firmware}
        commands={actionCmds}
        onchange={(v) => (pendingAction = v)}
      />
    </div>
  {/if}
</BatchEditFrame>

<style>
  /* The action picker sits in its own block (label + dropdown + param rows). */
  .bp-action {
    margin-top: 4px;
    padding-top: 6px;
    border-top: 1px dashed #444;
  }
</style>
