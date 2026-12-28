<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Batch edit for the selected ArduPilot/PX4 waypoints, counterpart of BatchEditPopup: one Apply = one undo
  // step; "---" marks values that differ.
  import { t } from 'svelte-i18n';
  import { get } from 'svelte/store';
  import {
    arduMission, arduSelectedWpIndices, arduVehicleClass, arduUpdateWp, arduClearWpSelection,
    arduBeginUndoGroup, arduEndUndoGroup,
    groupArduMission, groupEndIndex,
    MAV_FRAME_GLOBAL, MAV_FRAME_GLOBAL_RELATIVE_ALT, MAV_FRAME_GLOBAL_TERRAIN_ALT,
    type ArduWaypoint, type MavFrame,
  } from '$lib/stores/missionArdupilot';
  import { arduBatchEdit, closeArduBatchEdit } from '$lib/stores/arduBatchEdit';
  import {
    CMD, cmdHasLocation, cmdStandaloneCoordinate, cmdDefaultCoordParams, modifierCommandsByCategory,
  } from '$lib/helpers/arduCommandCatalog';
  import { autopilotSystem } from '$lib/stores/autopilotContext';
  import type { ArduAction } from '$lib/stores/surveyPattern.svelte';
  import { settings } from '$lib/stores/settings';
  import { isBaseUnit } from '$lib/utils/units';
  import { convertArduAltM, isTerrainFrame } from '$lib/helpers/altConvert';
  import UnitStepper from '$lib/components/UnitStepper.svelte';
  import SurveyArduAction from '$lib/components/mission/SurveyArduAction.svelte';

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
  const locWps = $derived(selWps.filter((x) => cmdHasLocation(x.wp.command)));
  const frames = $derived(new Set(locWps.map((x) => x.wp.frame)));
  const frameMixed = $derived(frames.size > 1);
  const frameCommon = $derived(frames.size === 1 ? ([...frames][0] as MavFrame) : null);

  function frameLabel(frame: MavFrame): string {
    if (frame === MAV_FRAME_GLOBAL) return 'AMSL';
    if (frame === MAV_FRAME_GLOBAL_TERRAIN_ALT) return 'TRN';
    return 'REL';
  }
  function nextFrame(frame: MavFrame): MavFrame {
    if (frame === MAV_FRAME_GLOBAL_RELATIVE_ALT) return MAV_FRAME_GLOBAL;
    // PX4 refuses the terrain frame on upload.
    if (frame === MAV_FRAME_GLOBAL) return firmware === 'px4' ? MAV_FRAME_GLOBAL_RELATIVE_ALT : MAV_FRAME_GLOBAL_TERRAIN_ALT;
    return MAV_FRAME_GLOBAL_RELATIVE_ALT;
  }

  // ── Editable field state (metres; NaN = "mixed/empty") ──────────────
  let altM = $state(NaN);
  let relM = $state(0);
  let pendingAction = $state<ArduAction | null>(null);
  let initAlt = NaN;
  let busy = $state(false);
  let loadedKey = '';

  /** Common raw value across a list, or NaN if they differ / empty. */
  function commonRaw(vals: number[]): number {
    return vals.length > 0 && vals.every((v) => v === vals[0]) ? vals[0] : NaN;
  }

  function load() {
    initAlt = commonRaw(locWps.map((x) => x.wp.alt));
    altM = Number.isNaN(initAlt) ? NaN : initAlt;
    relM = 0;
    pendingAction = null;
  }

  // Load when the popup opens and when the selection changes while it is open; value edits keep the fields.
  $effect(() => {
    const key = $arduBatchEdit ? selWps.map((x) => x.i).join(',') : '';
    if (key && key !== loadedKey) load();
    loadedKey = key;
  });

  // Close if the selection empties (e.g. leaving edit mode clears it).
  $effect(() => {
    if ($arduBatchEdit && selWps.length === 0) closeArduBatchEdit();
  });

  // Close when the autopilot system switches out from under the popup (stale selection on the new stack).
  let lastSystem = get(autopilotSystem); // plain (not $state) → the effect only tracks the store
  $effect(() => {
    const s = $autopilotSystem;
    if (s !== lastSystem) { lastSystem = s; closeArduBatchEdit(); }
  });

  // Click / tap outside closes it, except on the map and the waypoint table: picks there change the
  // selection, and the layer moves or closes the popup with it.
  let popupEl: HTMLDivElement | undefined = $state();
  function onWinPointerDown(e: PointerEvent) {
    if (!$arduBatchEdit) return;
    if (popupEl && e.target instanceof Node && popupEl.contains(e.target)) return;
    if (e.target instanceof Element && e.target.closest('.leaflet-container, .wp-row')) return;
    closeArduBatchEdit();
  }

  // Right of the marker, or left of it where the window ends.
  let popW = $state(0);
  let popH = $state(0);
  const pos = $derived.by(() => {
    const a = $arduBatchEdit;
    if (!a) return { x: 0, y: 0 };
    const x = a.right + 8 + popW > window.innerWidth ? a.left - 8 - popW : a.right + 8;
    return { x: Math.max(0, Math.min(x, window.innerWidth - popW)), y: Math.max(0, Math.min(a.top, window.innerHeight - popH)) };
  });

  // One undo step; an item without a needed ground elevation keeps its number under the new frame, and a
  // terrain item without ground keeps the whole selection where it is.
  async function cycleFrame() {
    if (busy || locWps.length === 0) return;
    busy = true;
    try {
      const target: MavFrame = frameMixed
        ? MAV_FRAME_GLOBAL_RELATIVE_ALT
        : nextFrame(frameCommon ?? MAV_FRAME_GLOBAL_RELATIVE_ALT);
      const wps = get(arduMission);
      const sel = locWps;
      const edits: { i: number; wp: ArduWaypoint }[] = [];
      for (const { i, wp } of sel) {
        const alt = await convertArduAltM(wps, i, target);
        if (alt == null && isTerrainFrame(wp.frame)) return;
        edits.push({ i, wp: { ...wp, frame: target, alt: alt ?? wp.alt } });
      }
      // An item changed while the elevations were read: the converted numbers are stale.
      const now = get(arduMission);
      if (sel.every(({ i, wp }) => now[i] === wp)) {
        arduBeginUndoGroup();
        try {
          for (const e of edits) arduUpdateWp(e.i, e.wp);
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
    arduMission.set(out);
  }

  function apply() {
    if (busy) return;
    busy = true;
    const targets = locWps; // snapshot the selection before mutating
    const selAnchors = new Set(targets.map((x) => x.i));
    let structural = false; // an action append inserts items → selection indices shift
    arduBeginUndoGroup(); // whole batch apply = one undo step
    try {
      // Altitude: relative delta wins if given, else absolute set (frames must be uniform).
      const relDelta = !Number.isNaN(relM) && relM !== 0 ? relM : 0;
      const absChanged = !frameMixed && !Number.isNaN(altM) && altM !== initAlt;
      // Entered in feet: the result to centimetres, so 100 ft stays 100 ft.
      const cm = (m: number) => isBaseUnit('altitude', units) ? m : Math.round(m * 100) / 100;
      for (const { i, wp } of targets) {
        if (relDelta !== 0) arduUpdateWp(i, { ...wp, alt: cm(wp.alt + relDelta) });
        else if (absChanged) arduUpdateWp(i, { ...wp, alt: cm(altM) });
      }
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

<svelte:window
  onkeydown={(e) => { if (e.key === 'Escape') closeArduBatchEdit(); }}
  onpointerdown={onWinPointerDown}
/>

{#if $arduBatchEdit}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="batch-popup ctl-flight" bind:this={popupEl} bind:offsetWidth={popW} bind:offsetHeight={popH} style="left:{pos.x}px; top:{pos.y}px;">
    <div class="bp-header">
      <span class="bp-title">{$t('mission.batchEdit')} · {selWps.length}</span>
      <button class="bp-x" onclick={closeArduBatchEdit} title={$t('video.close')}>✕</button>
    </div>

    {#if locWps.length}
      <div class="bp-row">
        <span class="bp-label">{$t('missionLayer.alt')}</span>
        <UnitStepper
          kind="altitude"
          settings={units}
          bind:value={altM}
          min={0}
          displayStep={1}
          decimals={0}
          allowEmpty
          placeholder="---"
          disabled={frameMixed || busy}
        />
        <button class="bp-toggle" onclick={cycleFrame} disabled={busy} title={$t('batch.frameHint')}>
          {frameMixed ? '---' : frameLabel(frameCommon ?? MAV_FRAME_GLOBAL_RELATIVE_ALT)}
        </button>
      </div>
      {#if frameMixed}
        <div class="bp-warn">{$t('batch.mixedFrameWarn')}</div>
      {/if}
      <div class="bp-row">
        <span class="bp-label">{$t('batch.relAlt')}</span>
        <UnitStepper kind="altitude" settings={units} bind:value={relM} displayStep={1} decimals={0} disabled={busy} />
      </div>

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

    <div class="bp-actions">
      <button class="bp-apply" onclick={apply} disabled={busy}>{$t('batch.apply')}</button>
    </div>
  </div>
{/if}

<style>
  /* Mirrors BatchEditPopup (INAV) — side-panel frame + widget background, like the context menu. */
  .batch-popup {
    position: fixed;
    z-index: 1900;
    width: 290px;
    padding: 8px;
    background: rgba(30, 30, 30, 0.82);
    backdrop-filter: var(--panel-blur, blur(10px));
    -webkit-backdrop-filter: var(--panel-blur, blur(10px));
    border: 1px solid rgba(55, 168, 219, 0.35);
    border-radius: 8px;
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.5);
    color: #e0e0e0;
    font-size: 12px;
  }
  .bp-header {
    display: flex;
    align-items: center;
    margin-bottom: 8px;
    padding-bottom: 6px;
    border-bottom: 1px solid #444;
  }
  .batch-popup :global(.ns-input) {
    width: 70px;
    padding-right: 30px;
  }
  .bp-title {
    flex: 1;
    font-weight: 600;
    color: #37a8db;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    font-size: 11px;
  }
  .bp-x {
    width: 18px;
    height: 18px;
    border: none;
    background: transparent;
    color: #aaa;
    cursor: pointer;
    border-radius: 3px;
  }
  .bp-x:hover {
    background: rgba(255, 255, 255, 0.12);
    color: #fff;
  }
  .bp-row {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 6px;
  }
  .bp-label {
    width: 46px;
    color: #999;
    flex-shrink: 0;
  }
  .bp-toggle {
    box-sizing: border-box;
    height: var(--ctl-h);
    flex-shrink: 0;
    min-width: 46px;
    background: #333;
    color: #cfe8f5;
    border: 1px solid rgba(55, 168, 219, 0.4);
    border-radius: 4px;
    padding: 0 6px;
    font-size: 11px;
    cursor: pointer;
  }
  .bp-toggle:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .bp-warn {
    color: #f1c40f;
    font-size: 10.5px;
    line-height: 1.25;
    margin: -2px 0 6px;
  }
  /* The action picker sits in its own block (label + dropdown + param rows). */
  .bp-action {
    margin-top: 4px;
    padding-top: 6px;
    border-top: 1px dashed #444;
  }
  .bp-actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid #444;
  }
  .bp-apply {
    box-sizing: border-box;
    height: var(--ctl-h);
    background: rgba(55, 168, 219, 0.18);
    color: #cfe8f5;
    border: 1px solid rgba(55, 168, 219, 0.5);
    border-radius: 5px;
    padding: 0 14px;
    font-weight: 600;
    cursor: pointer;
  }
  .bp-apply:hover {
    background: rgba(55, 168, 219, 0.3);
  }
  .bp-apply:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
