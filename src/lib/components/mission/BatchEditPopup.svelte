<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Batch edit for the selected INAV waypoints: one Apply = one undo step; "---" marks values that differ.
  import { t } from 'svelte-i18n';
  import {
    mission, selectedWpIndices, missionUpdateWp, WpAction, hasLocation,
    ALT_MODE_REL, ALT_MODE_AMSL, ALT_MODE_AGL, beginUndoGroup, endUndoGroup, type Waypoint,
    missionCount, activeMissionIndex, moveSelectedWpsToMission, fliesOverHome,
  } from '$lib/stores/mission';
  import { convertAltCm, hasTerrain } from '$lib/helpers/altConvert';
  import UnitStepper from '$lib/components/UnitStepper.svelte';
  import NumberStepper from '$lib/components/NumberStepper.svelte';
  import BatchEditFrame from './BatchEditFrame.svelte';
  import BatchRow from './BatchRow.svelte';
  import type { InterfaceSettings } from '$lib/stores/settings';

  let { interfaceSettings }: { interfaceSettings: InterfaceSettings } = $props();

  const UA_ACTIONS = [WpAction.Waypoint, WpAction.PosholdUnlim, WpAction.PosholdTime, WpAction.Land];

  // ── Selected WPs + applicable subsets (live) ───────────────────────
  const selWps = $derived(
    [...$selectedWpIndices]
      .sort((a, b) => a - b)
      .map((i) => ({ i, wp: $mission.waypoints[i] }))
      .filter((x): x is { i: number; wp: Waypoint } => !!x.wp),
  );
  const selKey = $derived(selWps.map((x) => x.i).join(','));
  const altWps = $derived(selWps.filter((x) => hasLocation(x.wp.action)));
  const speedWps = $derived(selWps.filter((x) => x.wp.action === WpAction.Waypoint || x.wp.action === WpAction.Land));
  const holdWps = $derived(selWps.filter((x) => x.wp.action === WpAction.PosholdTime));
  const uaWps = $derived(selWps.filter((x) => UA_ACTIONS.includes(x.wp.action)));

  const wpMode = (wp: Waypoint) => wp.alt_mode ?? ((wp.p3 & 1) ? ALT_MODE_AMSL : ALT_MODE_REL);
  const altModes = $derived(new Set(altWps.map((x) => wpMode(x.wp))));
  const altModeMixed = $derived(altModes.size > 1);
  const altModeCommon = $derived(altModes.size === 1 ? ([...altModes][0] as number) : null);
  const MODE_LABEL = ['REL', 'AMSL', 'AGL'];

  // ── Editable field state (metric base; NaN = "mixed/empty") ────────
  let altM = $state(NaN);
  let relM = $state(0);
  let speedMs = $state(NaN);
  let holdSec = $state(NaN);
  let ua = $state<('keep' | 'on' | 'off')[]>(['keep', 'keep', 'keep', 'keep']);
  let initAltCm = NaN;
  let initSpeedCms = NaN;
  let initHoldS = NaN;
  let busy = $state(false);
  let aglLocked = $state(false);

  /** Common raw value across a list, or NaN if they differ / empty. */
  function commonRaw(vals: number[]): number {
    return vals.length > 0 && vals.every((v) => v === vals[0]) ? vals[0] : NaN;
  }

  function load() {
    aglLocked = false;
    initAltCm = commonRaw(altWps.map((x) => x.wp.altitude));
    altM = Number.isNaN(initAltCm) ? NaN : initAltCm / 100;
    relM = 0;
    initSpeedCms = commonRaw(speedWps.map((x) => x.wp.p1));
    speedMs = Number.isNaN(initSpeedCms) ? NaN : initSpeedCms / 100;
    initHoldS = commonRaw(holdWps.map((x) => x.wp.p1));
    holdSec = initHoldS;
    for (let b = 1; b <= 4; b++) {
      const bits = uaWps.map((x) => (x.wp.p3 >> b) & 1);
      ua[b - 1] = bits.length === 0 ? 'keep' : bits.every((v) => v === 1) ? 'on' : bits.every((v) => v === 0) ? 'off' : 'keep';
    }
  }

  const otherMissions = $derived(Array.from({ length: $missionCount }, (_, k) => k + 1).filter((n) => n !== $activeMissionIndex));
  let moveTarget = $state(0);
  async function moveToMission() {
    if (busy || !moveTarget) return;
    busy = true;
    try {
      await moveSelectedWpsToMission(moveTarget);
    } finally {
      busy = false;
      moveTarget = 0;
    }
  }

  function cycleUa(b: number) {
    ua[b] = ua[b] === 'keep' ? 'on' : ua[b] === 'on' ? 'off' : 'keep';
  }

  // One undo step for the whole selection; nothing is written while one waypoint cannot leave AGL.
  /** The selection in `target`. 'locked': an AGL waypoint has no ground; 'start': only the start's ground is missing. */
  async function altModeEdits(target: number): Promise<{ i: number; wp: Waypoint }[] | 'locked' | 'start'> {
    const edits: { i: number; wp: Waypoint }[] = [];
    for (const { i, wp } of altWps) {
      const from = wpMode(wp);
      const conv = from === target ? wp.altitude : await convertAltCm(wp, from, target);
      // Without a position (a closing fly-by-home) the ground is home's: AGL leaves with its number.
      if (conv == null && from === ALT_MODE_AGL && !fliesOverHome(wp)) {
        return (await hasTerrain(wp)) ? 'start' : 'locked';
      }
      // Between REL and AMSL the number is kept without a ground reference: the operator sets the value.
      edits.push({ i, wp: { ...wp, alt_mode: target, altitude: conv ?? wp.altitude } });
    }
    return edits;
  }

  async function cycleAltMode() {
    if (busy || altWps.length === 0) return;
    busy = true;
    try {
      let target = altModeMixed ? ALT_MODE_REL : ((altModeCommon ?? ALT_MODE_REL) + 1) % 3;
      // AGL only where every selected waypoint has terrain data; else the cycle goes on to REL.
      if (target === ALT_MODE_AGL) {
        for (const { wp } of altWps) {
          if (!(await hasTerrain(wp))) { target = ALT_MODE_REL; break; }
        }
      }
      let edits = await altModeEdits(target);
      // Only the ground at the start is missing: AMSL needs the waypoints' ground alone.
      if (edits === 'start' && target === ALT_MODE_REL && altWps.every((x) => wpMode(x.wp) === ALT_MODE_AGL)) edits = await altModeEdits(ALT_MODE_AMSL);
      if (typeof edits === 'string') { aglLocked = true; return; }
      beginUndoGroup();
      try {
        for (const e of edits) await missionUpdateWp(e.i, e.wp);
      } finally {
        endUndoGroup();
      }
      load();
    } finally {
      busy = false;
    }
  }

  async function apply() {
    if (busy) return;
    busy = true;
    try {
      const updates = new Map<number, { wp: Waypoint; next: Waypoint }>();
      const draft = (i: number, wp: Waypoint) => {
        if (!updates.has(i)) updates.set(i, { wp, next: { ...wp } });
        return (updates.get(i) as { next: Waypoint }).next;
      };

      // Altitude: relative delta wins if given, else absolute set (modes uniform)
      const relCm = !Number.isNaN(relM) && relM !== 0 ? Math.round(relM * 100) : 0;
      const absCm = !altModeMixed && !Number.isNaN(altM) ? Math.round(altM * 100) : NaN;
      const absChanged = !Number.isNaN(absCm) && absCm !== initAltCm;
      for (const { i, wp } of altWps) {
        if (relCm !== 0) draft(i, wp).altitude = wp.altitude + relCm;
        else if (absChanged) draft(i, wp).altitude = absCm;
      }

      // Speed (Waypoint/Land → p1 cm/s)
      const spdCms = !Number.isNaN(speedMs) ? Math.round(speedMs * 100) : NaN;
      if (!Number.isNaN(spdCms) && spdCms !== initSpeedCms) {
        for (const { i, wp } of speedWps) draft(i, wp).p1 = spdCms;
      }

      // Hold time (PosHold-Time → p1 seconds)
      const hold = !Number.isNaN(holdSec) ? Math.max(0, Math.round(holdSec)) : NaN;
      if (!Number.isNaN(hold) && hold !== initHoldS) {
        for (const { i, wp } of holdWps) draft(i, wp).p1 = hold;
      }

      // User actions (p3 bits 1-4, read-modify-write so the alt-mode bit0 is kept)
      for (let b = 1; b <= 4; b++) {
        const st = ua[b - 1];
        if (st === 'keep') continue;
        for (const { i, wp } of uaWps) {
          const u = draft(i, wp);
          u.p3 = st === 'on' ? u.p3 | (1 << b) : u.p3 & ~(1 << b);
        }
      }

      // A uniform UA state loads as on / off, so drafts can equal their waypoint: no step for those.
      const changed = [...updates].filter(([, { wp, next }]) =>
        next.altitude !== wp.altitude || next.p1 !== wp.p1 || next.p3 !== wp.p3);
      if (changed.length > 0) {
        beginUndoGroup(); // whole batch apply = one undo step
        try {
          for (const [i, { next }] of changed) await missionUpdateWp(i, next);
        } finally {
          endUndoGroup();
        }
      }
      load(); // refresh diff state + reset relative change
    } finally {
      busy = false;
    }
  }
</script>

<BatchEditFrame owner="inav" {selKey} count={selWps.length} {busy} onload={load} onapply={apply}>
  {#if altWps.length}
    <BatchRow
      label={$t('missionLayer.alt')}
      ref={{
        text: MODE_LABEL[altModeCommon ?? 0], mixed: altModeMixed, title: $t('batch.altModeHint'),
        disabled: busy, onclick: cycleAltMode,
      }}
      warn={aglLocked ? $t('missionLayer.aglLocked') : altModeMixed ? $t('batch.mixedAltWarn') : ''}
    >
      <UnitStepper
        kind="altitude"
        settings={interfaceSettings}
        bind:value={altM}
        decimals={0}
        allowEmpty
        placeholder="---"
        disabled={altModeMixed || busy}
      />
    </BatchRow>
    <BatchRow label={$t('batch.relAlt')}>
      <UnitStepper kind="altitude" settings={interfaceSettings} bind:value={relM} decimals={0} disabled={busy} />
    </BatchRow>
  {/if}

  {#if speedWps.length}
    <BatchRow label={$t('missionLayer.speed')}>
      <UnitStepper
        kind="speed"
        settings={interfaceSettings}
        bind:value={speedMs}
        min={0}
        decimals={1}
        displayStep={0.1}
        allowEmpty
        placeholder="---"
        disabled={busy}
      />
    </BatchRow>
  {/if}

  {#if holdWps.length}
    <BatchRow label={$t('missionLayer.hold')}>
      <NumberStepper bind:value={holdSec} min={0} step={1} decimals={0} unit={$t('missionLayer.sec')} allowEmpty placeholder="---" disabled={busy} />
    </BatchRow>
  {/if}

  {#if uaWps.length}
    <BatchRow label={$t('missionLayer.actions')}>
      <div class="bp-ua">
        {#each [0, 1, 2, 3] as b}
          <button
            class="bp-ua-btn"
            class:on={ua[b] === 'on'}
            class:off={ua[b] === 'off'}
            onclick={() => cycleUa(b)}
            disabled={busy}
            title="UA{b + 1}"
          >UA{b + 1}{ua[b] === 'keep' ? ' –' : ua[b] === 'on' ? ' ✓' : ' ✕'}</button>
        {/each}
      </div>
    </BatchRow>
  {/if}

  {#if otherMissions.length}
    <div class="bp-move">
      <select class="bp-select" bind:value={moveTarget} disabled={busy}>
        <option value={0}>{$t('mission.moveToMission')}</option>
        {#each otherMissions as n}
          <option value={n}>{$t('mission.missionN', { values: { index: n } })}</option>
        {/each}
      </select>
      <button class="bp-move-btn" onclick={moveToMission} disabled={busy || !moveTarget}>{$t('mission.moveWp')}</button>
    </div>
  {/if}
</BatchEditFrame>

<style>
  .bp-move {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 8px 0 6px;
    padding-top: 8px;
    border-top: 1px solid #444;
  }
  .bp-select {
    box-sizing: border-box;
    height: var(--ctl-h);
    flex: 1;
    background: #333;
    color: #e0e0e0;
    border: 1px solid #555;
    border-radius: 4px;
    padding: 4px 6px;
    font-size: 12px;
    color-scheme: dark;
  }
  .bp-move-btn {
    box-sizing: border-box;
    height: var(--ctl-h);
    flex-shrink: 0;
    min-width: 46px;
    background: #333;
    color: #cfe8f5;
    border: 1px solid rgba(55, 168, 219, 0.4);
    border-radius: 4px;
    padding: 0 6px;
    font-size: 12px;
    cursor: pointer;
  }
  .bp-move-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .bp-ua {
    display: flex;
    gap: 4px;
    flex: 1;
  }
  .bp-ua-btn {
    box-sizing: border-box;
    height: var(--ctl-h);
    flex: 1;
    background: #2a2a2a;
    color: #999;
    border: 1px solid #555;
    border-radius: 4px;
    padding: 3px 2px;
    font-size: 10px;
    cursor: pointer;
    white-space: nowrap;
  }
  .bp-ua-btn.on {
    border-color: #27ae60;
    color: #2ecc71;
  }
  .bp-ua-btn.off {
    border-color: #c0392b;
    color: #e74c3c;
  }
</style>
