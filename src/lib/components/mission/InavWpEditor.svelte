<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- InavWpEditor.svelte: the INAV fields of the map's waypoint editor, with the waypoint's modifiers and its
     fly-by-home child. Mounted by InavMissionLayer through missionEditorPopup; handlers read the store at event time. -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { t } from 'svelte-i18n';
  import WpEditorFrame from './WpEditorFrame.svelte';
  import WpEditorRow from './WpEditorRow.svelte';
  import WpEditorStepper from './WpEditorStepper.svelte';
  import Toggle from '$lib/components/panel/Toggle.svelte';
  import {
    mission, missionUpdateWp, missionRemoveWp, missionInsertWp, missionMoveGroup, beginUndoGroup, endUndoGroup,
    selectWpSingle, clearWpSelection, moveWaypointToMission, getTotalWpCount, MAX_WAYPOINTS_TOTAL,
    ALT_MODE_AMSL, ALT_MODE_AGL, WpAction, WP_ACTION_KEYS, WP_FLAG_FBH, hasLocation, toDeg, fromDeg, altFromM,
    type Waypoint, type LaunchPoint,
  } from '$lib/stores/mission';
  import {
    isFlyByHome, jumpTargetDisplayNum, jumpTargetFromDisplayNum, inavWpGroups, inavGroupIndexOf, canMoveInavGroup,
  } from '$lib/helpers/missionGeometry';
  import { convertAltCm, nextAltMode, hasTerrain } from '$lib/helpers/altConvert';
  import { parseDegreesField } from '$lib/helpers/coordinateParse';
  import { settings, type InterfaceSettings } from '$lib/stores/settings';
  import { convertAltitude, toAltitudeM, convertSpeed, toSpeedMs } from '$lib/utils/units';

  type Item = { wp: Waypoint; idx: number };
  type Section = Item & { fbh: boolean; num: number };

  type Props = {
    /** The waypoint the popup is keyed by; a new `idx` is a new mount. */
    wp: Waypoint;
    idx: number;
    displayNum: number;
    modifiers: Item[];
    fbhChild: (Item & { num: number }) | null;
    waypoints: Waypoint[];
    units: InterfaceSettings;
    atLimit: boolean;
    /** Other missions of the set the waypoint can move to; empty hides the row. */
    moveTargets: number[];
    startRef: () => LaunchPoint | null;
    /** Before an edit that can move the waypoint: the map, not the editor, moves. */
    onAnchorEdit: () => void;
  };
  let { wp, idx, displayNum, modifiers, fbhChild, waypoints, units, atLimit, moveTargets, startRef, onAnchorEdit }: Props = $props();

  const GEO_TYPES: WpAction[] = [WpAction.Waypoint, WpAction.PosholdUnlim, WpAction.PosholdTime, WpAction.SetPoi, WpAction.Land];
  const FBH_TYPES: WpAction[] = [WpAction.Waypoint, WpAction.PosholdTime, WpAction.Land];
  const UA_BITS = [1, 2, 3, 4];

  const live = (i: number, then: Waypoint): Waypoint => get(mission).waypoints[i] ?? then;

  const sections = $derived<Section[]>([
    ...modifiers.map((m) => ({ ...m, fbh: false, num: 0 })),
    ...(fbhChild ? [{ ...fbhChild, fbh: true }] : []),
  ]);
  const hasSpeed = (w: Waypoint) => w.action === WpAction.Waypoint || w.action === WpAction.Land;
  const hasUa = (w: Waypoint) => hasSpeed(w) || w.action === WpAction.PosholdUnlim || w.action === WpAction.PosholdTime;
  const canFbh = $derived(!fbhChild && hasLocation(wp.action) && wp.action !== WpAction.SetPoi && !isFlyByHome(wp));

  /** Without alt_mode, p3 bit 0 tells AMSL from REL. */
  function altLabel(w: Waypoint): string {
    const m = w.alt_mode ?? ((w.p3 & 1) ? 1 : 0);
    return m === 2 ? 'AGL' : m === 1 ? $t('missionLayer.amsl') : $t('missionLayer.rel');
  }
  const altShown = (w: Waypoint) => convertAltitude(w.altitude / 100, units.altitudeUnit);
  const spdShown = (w: Waypoint) => convertSpeed(w.p1 / 100, units.speedUnit);

  // The toggle says why AGL is missing from its cycle, or why an AGL altitude without ground stays AGL.
  type AltFlag = 'locked' | 'noTerrain' | null;
  async function altFlag(w: Waypoint): Promise<AltFlag> {
    if (await hasTerrain(w)) return null;
    // Without a position (a closing fly-by-home) the ground is home's: AGL leaves as REL with its number.
    return (w.alt_mode ?? 0) === ALT_MODE_AGL && (w.lat !== 0 || w.lon !== 0) ? 'locked' : 'noTerrain';
  }
  let wpFlag = $state<AltFlag>(null);
  let fbhFlag = $state<AltFlag>(null);
  $effect(() => {
    const w = wp;
    let current = true;
    untrack(() => void altFlag(w).then((f) => { if (current) wpFlag = f; }));
    return () => { current = false; };
  });
  $effect(() => {
    const w = fbhChild?.wp;
    let current = true;
    untrack(() => void (w ? altFlag(w) : Promise.resolve(null)).then((f) => { if (current) fbhFlag = f; }));
    return () => { current = false; };
  });

  /** The cycle step of one waypoint; null: an AGL altitude without ground data keeps its reference. */
  async function altModeStep(w: Waypoint): Promise<{ alt_mode: number; altitude: number } | null> {
    const cur = w.alt_mode ?? ((w.p3 & 1) ? 1 : 0);
    const next = await nextAltMode(w, cur);
    const conv = await convertAltCm(w, cur, next);
    if (conv == null && cur === ALT_MODE_AGL && (w.lat !== 0 || w.lon !== 0)) {
      // The ground at the start is missing, not the waypoint's: AMSL needs only the latter.
      const amsl = await convertAltCm(w, cur, ALT_MODE_AMSL);
      return amsl == null ? null : { alt_mode: ALT_MODE_AMSL, altitude: amsl };
    }
    // Between REL and AMSL the number is kept without a ground reference: the operator sets the value.
    return { alt_mode: next, altitude: conv ?? w.altitude };
  }

  async function cycleAlt(i: number, then: Waypoint) {
    const before = live(i, then);
    const step = await altModeStep(before);
    // Changed while the elevations were read: the converted number is stale.
    if (step && live(i, then) === before) missionUpdateWp(i, { ...before, ...step });
  }

  function changeAction(i: number, then: Waypoint, action: WpAction) {
    const updated = { ...live(i, then), action };
    if (action === WpAction.PosholdTime) { updated.p1 = get(settings).defaultPhTimeSec; updated.p2 = 0; }
    else { updated.p1 = 0; updated.p2 = 0; }
    missionUpdateWp(i, updated);
  }

  function commitAlt(i: number, then: Waypoint, v: number) {
    missionUpdateWp(i, { ...live(i, then), altitude: altFromM(toAltitudeM(v, units.altitudeUnit)) });
  }

  // Waypoint / Land p1 is speed (display unit → cm/s); otherwise raw (hold seconds).
  function commitP1(i: number, then: Waypoint, v: number) {
    const w = live(i, then);
    const p1 = hasSpeed(w) ? Math.round(toSpeedMs(v, units.speedUnit) * 100) : v;
    missionUpdateWp(i, { ...w, p1 });
  }

  function toggleUa(i: number, then: Waypoint, bit: number) {
    const w = live(i, then);
    missionUpdateWp(i, { ...w, p3: w.p3 ^ (1 << bit) });
  }

  /** A jump target is a displayed WP number, past the last one allowed (the jump check flags it); a fractional
   *  one is refused and the field shows the old one. */
  function commitModP1(m: Section, v: number): false | void {
    const w = live(m.idx, m.wp);
    if (w.action !== WpAction.Jump) { missionUpdateWp(m.idx, { ...w, p1: v }); return; }
    const p1 = jumpTargetFromDisplayNum(get(mission).waypoints, v);
    if (!p1) return false;
    missionUpdateWp(m.idx, { ...w, p1 });
  }

  let latEl = $state<HTMLInputElement | null>(null);
  let lonEl = $state<HTMLInputElement | null>(null);
  function applyCoordChange() {
    const newLat = parseDegreesField(latEl?.value ?? '', 90);
    const newLon = parseDegreesField(lonEl?.value ?? '', 180);
    if (isNaN(newLat) || isNaN(newLon)) return;
    onAnchorEdit();
    missionUpdateWp(idx, { ...live(idx, wp), lat: fromDeg(newLat), lon: fromDeg(newLon) });
  }

  function addModifier(value: string) {
    if (getTotalWpCount() >= MAX_WAYPOINTS_TOTAL) return;
    const insertIdx = modifiers.length > 0 ? modifiers[modifiers.length - 1].idx + 1 : idx + 1;
    const owner = idx;

    // Fly-by-Home: a real WAYPOINT at the home / launch point with flag 0x48.
    if (value === 'fbh') {
      const lp = startRef();
      const lat = lp ? fromDeg(lp.lat) : 0;
      const lon = lp ? fromDeg(lp.lng) : 0;
      const alt = altFromM(get(settings).defaultWpAltitudeM);
      beginUndoGroup();
      (async () => {
        const m2 = await missionInsertWp(insertIdx, WpAction.Waypoint, lat, lon, alt);
        const cur = m2.waypoints[insertIdx];
        if (cur) await missionUpdateWp(insertIdx, { ...cur, flag: WP_FLAG_FBH });
        endUndoGroup();
        selectWpSingle(owner); // the parent stays selected: its popup holds the new section
      })();
      return;
    }

    const modAction = Number(value) as WpAction;
    if (!modAction) return;
    let p1 = 0, p2 = 0;
    if (modAction === WpAction.SetHead) p1 = -1;
    else if (modAction === WpAction.Jump) { p1 = 1; p2 = 1; }
    missionInsertWp(insertIdx, modAction, 0, 0, 0, p1, p2);
  }

  /** Moved alone a waypoint would leave its modifiers behind; a modifier at the head belongs to no waypoint. */
  async function moveGroup(dir: -1 | 1) {
    const groups = inavWpGroups(get(mission).waypoints);
    const to = inavGroupIndexOf(groups, idx) + dir;
    if (to < 0 || to >= groups.length) return;
    await missionMoveGroup(idx, groups.slice(0, to).reduce((n, g) => n + g.length, 0), dir === 1);
  }

  function removeGroup() {
    beginUndoGroup();
    for (let k = modifiers.length - 1; k >= 0; k--) missionRemoveWp(modifiers[k].idx);
    missionRemoveWp(idx);
    endUndoGroup();
    // The whole set: a stale index would re-highlight the waypoint that shifts into it.
    clearWpSelection();
  }

  let moveTarget = $state('');
  let moving = $state(false);
  $effect(() => { void wp; moving = false; });
  function moveToMission() {
    if (!moveTarget) return;
    moving = true;
    // Emptied first: the button re-enables with the first item moved, a second click must find no target.
    const to = Number(moveTarget);
    moveTarget = '';
    void moveWaypointToMission(idx, to);
  }
</script>

{#snippet header()}
  {$t('missionLayer.wpHeader', { values: { number: displayNum } })} <span class="wpe-type-name">{$t(WP_ACTION_KEYS[wp.action])}</span>
{/snippet}

{#snippet typeRow(w: Waypoint, i: number, types: WpAction[])}
  <WpEditorRow label={$t('missionLayer.type')}>
    <select value={w.action} onchange={(e) => changeAction(i, w, Number(e.currentTarget.value) as WpAction)}>
      {#each types as v}<option value={v}>{$t(WP_ACTION_KEYS[v])}</option>{/each}
    </select>
  </WpEditorRow>
{/snippet}

{#snippet altRow(w: Waypoint, i: number, flag: AltFlag)}
  {@const a = altShown(w)}
  <WpEditorRow label={$t('missionLayer.alt')}>
    <WpEditorStepper value={Math.round(a.value)} step={1} decimals={0} unit={a.unit} oncommit={(v) => commitAlt(i, w, v)} />
    <button
      class="wpe-toggle" class:wpe-toggle-warn={flag === 'locked'} onclick={() => cycleAlt(i, w)}
      title={flag ? $t(flag === 'locked' ? 'missionLayer.aglLocked' : 'missionLayer.aglNoTerrain') : undefined}
    >{altLabel(w)}</button>
  </WpEditorRow>
{/snippet}

{#snippet p1Row(w: Waypoint, i: number)}
  {#if hasSpeed(w)}
    {@const s = spdShown(w)}
    <WpEditorRow label={$t('missionLayer.speed')}>
      <WpEditorStepper value={Math.round(s.value * 10) / 10} step={1} min={0} decimals={1} unit={s.unit} oncommit={(v) => commitP1(i, w, v)} />
    </WpEditorRow>
  {:else if w.action === WpAction.PosholdTime}
    <WpEditorRow label={$t('missionLayer.hold')}>
      <WpEditorStepper value={w.p1} step={1} min={0} decimals={0} unit={$t('missionLayer.sec')} oncommit={(v) => commitP1(i, w, v)} />
    </WpEditorRow>
  {/if}
{/snippet}

{#snippet uaRow(w: Waypoint, i: number)}
  <WpEditorRow label={$t('missionLayer.actions')} class="wpe-ua-row">
    {#each UA_BITS as bit}
      <button class="wpe-ua-btn" class:active={((w.p3 >> bit) & 1) === 1} onclick={() => toggleUa(i, w, bit)}>UA{bit}</button>
    {/each}
  </WpEditorRow>
{/snippet}

{#snippet modHeader(m: Section)}
  {#if m.fbh}
    {$t('mission.flagFbh')} ({$t('missionLayer.wpHeader', { values: { number: m.num } })})
  {:else}
    {$t(WP_ACTION_KEYS[m.wp.action])}
  {/if}
{/snippet}

{#snippet modBody(m: Section)}
  {#if m.fbh}
    {@render typeRow(m.wp, m.idx, FBH_TYPES)}
    {@render altRow(m.wp, m.idx, fbhFlag)}
    {@render p1Row(m.wp, m.idx)}
    {@render uaRow(m.wp, m.idx)}
  {:else if m.wp.action === WpAction.Rth}
    <WpEditorRow label={$t('missionLayer.landField')}>
      <span class="wpe-end"><Toggle checked={!!m.wp.p1} onchange={() => { const w = live(m.idx, m.wp); missionUpdateWp(m.idx, { ...w, p1: w.p1 ? 0 : 1 }); }} /></span>
    </WpEditorRow>
  {:else if m.wp.action === WpAction.Jump}
    <WpEditorRow label={$t('missionLayer.toWp')}>
      <WpEditorStepper value={jumpTargetDisplayNum(waypoints, m.wp.p1)} step={1} min={1} decimals={0} oncommit={(v) => commitModP1(m, v)} />
    </WpEditorRow>
    <WpEditorRow label={$t('mission.repeat')}>
      <WpEditorStepper
        value={m.wp.p2} step={1} min={-1} decimals={0} unit={m.wp.p2 === -1 ? '∞' : ''}
        oncommit={(v) => { missionUpdateWp(m.idx, { ...live(m.idx, m.wp), p2: v }); }}
      />
    </WpEditorRow>
  {:else if m.wp.action === WpAction.SetHead}
    <WpEditorRow label={$t('missionLayer.headingField')}>
      <WpEditorStepper
        value={m.wp.p1} step={1} min={-1} max={359} decimals={0} unit={m.wp.p1 === -1 ? $t('missionLayer.free') : '°'}
        oncommit={(v) => commitModP1(m, v)}
      />
    </WpEditorRow>
  {/if}
{/snippet}

{#snippet addModOptions()}
  <option value="">{atLimit ? $t('missionLayer.maxWpReached') : $t('missionLayer.addModifier')}</option>
  {#if !atLimit}
    <option value={String(WpAction.SetHead)}>{$t('missionLayer.modSetHead')}</option>
    <option value={String(WpAction.Jump)}>{$t('missionLayer.modJump')}</option>
    <option value={String(WpAction.Rth)}>{$t('missionLayer.modRth')}</option>
    <!-- Only on flight-path waypoints, and one per parent. -->
    {#if canFbh}<option value="fbh">{$t('missionLayer.modFbh')}</option>{/if}
  {/if}
{/snippet}

{#snippet extra()}
  {#if moveTargets.length}
    <div class="wpe-row">
      <select bind:value={moveTarget}>
        <option value="">{$t('mission.moveToMission')}</option>
        {#each moveTargets as n}<option value={String(n)}>{$t('mission.missionN', { values: { index: n } })}</option>{/each}
      </select>
      <button class="wpe-toggle" disabled={moving} onclick={moveToMission}>{$t('mission.moveWp')}</button>
    </div>
  {/if}
{/snippet}

<WpEditorFrame
  {header}
  mods={sections}
  {modHeader}
  {modBody}
  modRemoveTitle={(m) => $t(m.fbh ? 'missionLayer.removeWp' : 'missionLayer.removeModifier')}
  modClass={(m) => (m.fbh ? 'wpe-fbh-section' : '')}
  onModRemove={(m) => { missionRemoveWp(m.idx); }}
  {addModOptions}
  addModDisabled={atLimit}
  onAddMod={addModifier}
  {extra}
  canMoveUp={canMoveInavGroup(waypoints, idx, -1)}
  canMoveDown={canMoveInavGroup(waypoints, idx, 1)}
  onMoveUp={() => { void moveGroup(-1); }}
  onMoveDown={() => { void moveGroup(1); }}
  onRemove={removeGroup}
>
  {@render typeRow(wp, idx, GEO_TYPES)}
  {@render altRow(wp, idx, wpFlag)}
  <WpEditorRow label={$t('missionLayer.lat')}>
    <input type="text" class="wpe-coord-input" bind:this={latEl} value={toDeg(wp.lat).toFixed(7)} onchange={applyCoordChange} />
  </WpEditorRow>
  <WpEditorRow label={$t('missionLayer.lon')}>
    <input type="text" class="wpe-coord-input" bind:this={lonEl} value={toDeg(wp.lon).toFixed(7)} onchange={applyCoordChange} />
  </WpEditorRow>
  {@render p1Row(wp, idx)}
  {#if hasUa(wp)}{@render uaRow(wp, idx)}{/if}
</WpEditorFrame>
