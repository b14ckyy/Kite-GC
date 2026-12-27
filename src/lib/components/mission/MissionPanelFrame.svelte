<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  import type { TransferButton } from './MissionTransferSlot.svelte';

  /** The list side of an editor's waypoint selection. */
  export interface ListSelection {
    /** Raised before a list pick extends a multi-selection: the map layer pans to it. */
    listPick: { pending: boolean };
    single(i: number): void;
    toggle(i: number): void;
    range(a: number, b: number): void;
    clear(): void;
    all(): void;
  }

  export interface TransferButtons {
    download: TransferButton;
    upload: TransferButton;
    clear: TransferButton;
  }
</script>

<script lang="ts">
  // The mission panel of both editors (Dev-Docs active/MISSION_EDITOR_UNIFICATION.md, "Components"). The
  // protocol panel supplies data, handlers, its rows and notices. Editing is locked while a transfer runs.
  import { untrack, type Snippet } from 'svelte';
  import { t } from 'svelte-i18n';
  import { transferRunning } from '$lib/stores/missionTransfer';
  import { missionManagerOpen } from '$lib/stores/missionManager';
  import { safeHomeManagerOpen } from '$lib/stores/safehome';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { modalOpen } from '$lib/actions/modalLayer';
  import type { SyncFlags } from '$lib/helpers/missionProvenance';
  import type { MissionStats } from '$lib/helpers/missionLibrary';
  import type { SaveUi } from '$lib/controllers/missionLibrarySave';
  import ConfirmDialog, { type DialogOptions } from '$lib/components/ConfirmDialog.svelte';
  import MissionSaveDialog from '$lib/components/mission/MissionSaveDialog.svelte';
  import MissionManager from '$lib/components/mission/MissionManager.svelte';
  import SafeHomeManager from '$lib/components/mission/SafeHomeManager.svelte';
  import PanelShell from '$lib/components/panel/PanelShell.svelte';
  import Button from '$lib/components/panel/Button.svelte';
  import AutopilotSelect from '$lib/components/mission/AutopilotSelect.svelte';
  import MissionTransferSlot from './MissionTransferSlot.svelte';
  import MissionSyncSummary from './MissionSyncSummary.svelte';
  import WpDetailCard, { type WpDetail } from './WpDetailCard.svelte';
  import { RowDrag, type RowCtl } from './WpRow.svelte';

  let {
    editing, ontoggleedit,
    canUndo, canRedo, onundo, onredo,
    selection, primary, selectionSize, onremoveselected, focusRow, onreorder,
    onclear, clearDisabled = false,
    empty, hint, patternKey = '',
    safehomeButton = false, safehomeView = false,
    detail, transfer, libraryDisabled, onsavelibrary, onopenfile, onsavefile, saveFileDisabled = false, saveFileTitle = '',
    stats, summary,
    toolbarEnd, notices, tabs, rows, eepromRow, lockNotes,
  }: {
    editing: boolean;
    ontoggleedit: () => void;
    canUndo: boolean;
    canRedo: boolean;
    onundo: () => void;
    onredo: () => void;
    selection: ListSelection;
    /** The selected item, -1 for none or several. */
    primary: number;
    selectionSize: number;
    onremoveselected: () => void;
    /** Brings a row's item into view on the map. */
    focusRow: (i: number) => void;
    /** A group's head row dropped in front of (`after`: behind) another's. */
    onreorder: (from: number, to: number, after: boolean) => void;
    onclear: () => void;
    clearDisabled?: boolean;
    empty: boolean;
    /** The edit-mode line under the list. */
    hint: string;
    /** A change closes the pattern panel without leaving its mode (a switch inside the editor family). */
    patternKey?: string;
    safehomeButton?: boolean;
    /** The editor has the safehome view (INAV). */
    safehomeView?: boolean;
    detail: WpDetail | null;
    transfer: TransferButtons;
    libraryDisabled: boolean;
    onsavelibrary: () => void;
    onopenfile: () => void;
    onsavefile: () => void;
    saveFileDisabled?: boolean;
    saveFileTitle?: string;
    stats: MissionStats | null;
    summary: { label: string; modified: boolean; flags: SyncFlags } | null;
    toolbarEnd?: Snippet;
    notices?: Snippet;
    /** Above the list, below the notices. */
    tabs?: Snippet;
    rows: Snippet<[RowCtl]>;
    eepromRow?: Snippet;
    /** Under the file row. */
    lockNotes?: Snippet;
  } = $props();

  let confirmDialog: ReturnType<typeof ConfirmDialog>;
  let missionSaveDialog: ReturnType<typeof MissionSaveDialog>;

  export function confirm(opts: DialogOptions): Promise<string | null> {
    return confirmDialog.show(opts);
  }
  export const saveUi: SaveUi = {
    confirm: (opts) => confirmDialog.show(opts),
    askName: (defaultName) => missionSaveDialog.show({ defaultName }),
  };

  let statusMessage = $state('');
  // A result that worked is confirmed in green, a refusal or failure in amber.
  let statusOk = $state(false);
  export function setStatus(text: string, ok = false) {
    statusOk = ok;
    statusMessage = text;
  }
  // The status line is transient: what persists is shown by the badges.
  $effect(() => {
    if (!statusMessage) return;
    const id = setTimeout(() => { statusMessage = ''; }, 10000);
    return () => clearTimeout(id);
  });

  const lockText = $derived($t('mission.transferLocked'));

  let showPatternPanel = $state(false);
  function togglePattern() {
    if (showPatternPanel) {
      import('$lib/stores/surveyPattern.svelte').then(m => { m.exitPatternMode(); showPatternPanel = false; });
    } else {
      import('$lib/stores/surveyPattern.svelte').then(m => { m.enterPatternMode('rectangle'); showPatternPanel = true; requestMapAccess(); });
    }
  }
  $effect(() => {
    if (editing) return;
    untrack(() => {
      if (!showPatternPanel) return;
      showPatternPanel = false;
      import('$lib/stores/surveyPattern.svelte').then(m => m.exitPatternMode());
    });
  });
  let shownPatternKey = untrack(() => patternKey);
  $effect(() => {
    if (patternKey === shownPatternKey) return;
    shownPatternKey = patternKey;
    untrack(() => { showPatternPanel = false; });
  });

  // Ctrl+Z undo, Ctrl+Y / Ctrl+Shift+Z redo, Ctrl+A select all: edit mode, not over a dialog, not in a text field
  // (its own undo keeps working).
  function onKeydown(e: KeyboardEvent) {
    if (!editing || showPatternPanel || modalOpen()) return;
    if (!(e.ctrlKey || e.metaKey)) return;
    const tgt = e.target as HTMLElement | null;
    const tag = tgt?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tgt?.isContentEditable) return;
    const k = e.key.toLowerCase();
    if (k === 'a') { e.preventDefault(); selection.all(); return; }
    if ($transferRunning) return;
    if (k === 'z' && !e.shiftKey) { e.preventDefault(); onundo(); }
    else if ((k === 'z' && e.shiftKey) || k === 'y') { e.preventDefault(); onredo(); }
  }

  // Plain click = single; Ctrl/⌘ = toggle; Shift = range; the number badge toggles. Multi-select is edit mode only.
  let selAnchor = -1;
  function rowClick(e: MouseEvent, i: number) {
    if (editing && e.shiftKey && selAnchor >= 0) {
      selection.listPick.pending = true;
      selection.range(selAnchor, i);
    } else if (editing && (e.ctrlKey || e.metaKey)) {
      selection.listPick.pending = true;
      selection.toggle(i);
      selAnchor = i;
    } else if (!editing && primary === i) {
      selection.clear();
    } else {
      selection.single(i);
      selAnchor = i;
      // The waypoint's editor opens at its marker and brings it into view itself.
      if (editing) requestMapAccess();
      else focusRow(i);
    }
  }
  function badgeClick(e: MouseEvent, i: number) {
    e.stopPropagation();
    if (editing) { selection.listPick.pending = true; selection.toggle(i); }
    else if (primary === i) selection.clear();
    else { selection.single(i); focusRow(i); }
    selAnchor = i;
  }
  const rowCtl: RowCtl = {
    click: rowClick,
    badge: badgeClick,
    drag: new RowDrag(() => editing && !$transferRunning, (from, to, after) => onreorder(from, to, after)),
  };
</script>

<svelte:window onkeydown={onKeydown} />

{#snippet toolbar()}
  <div class="miss-toolbar">
    <Button variant="mode" active={editing} icon="edit" onclick={ontoggleedit} title={$t('mission.toggleEdit')}>
      {editing ? $t('mission.editing') : $t('mission.edit')}
    </Button>
    {#if editing}
      <Button variant="mode" active={showPatternPanel} icon="map" disabled={$transferRunning && !showPatternPanel}
        title={$transferRunning && !showPatternPanel ? lockText : undefined} onclick={togglePattern}>{$t('survey.pattern')}</Button>
    {:else}
      <Button variant="standard" icon="library" onclick={() => missionManagerOpen.set(true)} title={$t('mission.missionManager')}>
        {$t('mission.manager')}
      </Button>
      {#if safehomeButton}
        <Button variant="standard" icon="home" onclick={() => safeHomeManagerOpen.set(true)} title={$t('safehome.title')} />
      {/if}
    {/if}
    <div class="tb-spacer"></div>
    {@render toolbarEnd?.()}
    {#if editing && selectionSize > 0}
      <Button variant="danger" icon="close" disabled={$transferRunning} onclick={onremoveselected}
        title={$transferRunning ? lockText : $t('mission.removeWp')} />
    {/if}
    <Button variant="danger" icon="delete" disabled={clearDisabled || $transferRunning} onclick={onclear}
      title={$transferRunning ? lockText : $t('mission.clearMission')} />
  </div>
{/snippet}

{#snippet body()}
  <div class="miss-dropzone">
    {@render notices?.()}
    {@render tabs?.()}
    {#if showPatternPanel}
      {#await import('./SurveyPatternPanel.svelte')}
        <div class="wp-empty">{$t('survey.loading')}</div>
      {:then { default: SurveyPatternPanel }}
        <SurveyPatternPanel ongenerate={() => { showPatternPanel = false; }} />
      {:catch error}
        <div class="wp-empty">⚠ {$t('survey.error', { values: { error: error instanceof Error ? error.message : String(error) } })}</div>
      {/await}
    {:else if empty}
      <div class="wp-empty">{editing ? $t('mission.emptyEdit') : $t('mission.emptyView')}</div>
    {:else}
      <table class="wp-table">
        <thead>
          <tr>
            <th class="col-num">{$t('mission.colNumber')}</th>
            <th class="col-type">{$t('mission.colType')}</th>
            <th class="col-alt">{$t('mission.colAlt')}</th>
            <th class="col-param">{$t('mission.colParam')}</th>
          </tr>
        </thead>
        <tbody>{@render rows(rowCtl)}</tbody>
      </table>
      {#if editing}<div class="wp-empty wp-hint">{hint}</div>{/if}
    {/if}
  </div>
{/snippet}

{#snippet footer()}
  <div class="miss-footer">
    {#if detail}<WpDetailCard {detail} {editing} />{/if}
    <MissionTransferSlot download={transfer.download} upload={transfer.upload} clear={transfer.clear}
      showRows={!showPatternPanel} stats={showPatternPanel ? null : stats} status={statusMessage} {statusOk}>
      {@render eepromRow?.()}
      <div class="ctrl-row">
        <Button variant="data" icon="library" full disabled={libraryDisabled} onclick={onsavelibrary}>{$t('mission.saveToLibrary')}</Button>
      </div>
      <div class="ctrl-row">
        <Button variant="standard" icon="folder" full disabled={$transferRunning} title={$transferRunning ? lockText : undefined}
          onclick={onopenfile}>{$t('mission.open')}</Button>
        <Button variant="standard" icon="save" full disabled={saveFileDisabled} title={saveFileTitle} onclick={onsavefile}>{$t('mission.save')}</Button>
      </div>
      {@render lockNotes?.()}
    </MissionTransferSlot>
    {#if summary}<MissionSyncSummary label={summary.label} modified={summary.modified} flags={summary.flags} />{/if}
  </div>
{/snippet}

{#if safehomeView && $safeHomeManagerOpen}
  <SafeHomeManager onBack={() => safeHomeManagerOpen.set(false)} />
{:else if $missionManagerOpen}
  <MissionManager onBack={() => missionManagerOpen.set(false)} />
{:else}
  <div class="mission-panel">
    <PanelShell variant="compact" title={$t('nav.mission')} {toolbar} {body} {footer}>
      {#snippet headerActions()}
        <!-- In the title row: the toolbar row is full while editing. -->
        {#if editing && !showPatternPanel}
          <Button variant="standard" icon="undo" disabled={!canUndo || $transferRunning} onclick={onundo} title={$t('mission.undo')} />
          <Button variant="standard" icon="redo" disabled={!canRedo || $transferRunning} onclick={onredo} title={$t('mission.redo')} />
        {/if}
        <AutopilotSelect />
      {/snippet}
    </PanelShell>
  </div>
{/if}

<ConfirmDialog bind:this={confirmDialog} />
<MissionSaveDialog bind:this={missionSaveDialog} />

<style>
  .miss-toolbar { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; width: 100%; }
  .tb-spacer { flex: 1; }
  .miss-dropzone { position: relative; min-height: 100%; }
  .wp-empty { padding: 16px; text-align: center; color: #888; font-size: 13px; }
  .wp-hint { padding: 8px 6px 2px; font-size: 11px; text-align: left; line-height: 1.4; }
  .wp-table { width: 100%; border-collapse: collapse; font-size: 12px; }
  .wp-table thead { position: sticky; top: 0; z-index: 1; }
  .wp-table th { background: #1e1e1e; color: #888; font-weight: 600; font-size: 11px; text-transform: uppercase; padding: 4px 5px; text-align: left; border-bottom: 1px solid #444; }
  .col-num { width: 30px; text-align: center; }
  .col-type { width: 40px; }
  .col-alt { width: 72px; }
  .miss-footer { width: 100%; display: flex; flex-direction: column; gap: 4px; }
  .ctrl-row { display: flex; gap: 4px; }
</style>
