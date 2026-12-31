<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  import { createContext, type Snippet } from 'svelte';
  import type { TransferButton } from './MissionTransferSlot.svelte';
  import type { SyncFlags } from '$lib/helpers/missionProvenance';
  import type { MissionStats } from '$lib/helpers/missionLibrary';
  import type { SaveUi } from '$lib/controllers/missionLibrarySave';
  import type { WpDetail } from './WpDetailCard.svelte';
  import type { RowCtl } from './WpRow.svelte';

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

  /** What a protocol panel shows in the frame: the props of `MissionPanelContent`. */
  export interface MissionFrameContent {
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
  }

  export interface MissionFrameHost {
    /** Shows `content`; status line, pattern panel, open dialogs (cancelled) and list anchor of the one before go. */
    attach(content: MissionFrameContent): void;
    detach(content: MissionFrameContent): void;
    shows(content: MissionFrameContent): boolean;
    setStatus(text: string, ok: boolean): void;
    saveUi: SaveUi;
  }

  export const [missionFrameHost, setMissionFrameHost] = createContext<MissionFrameHost>();
</script>

<script lang="ts">
  // The mission panel of both editors (Dev-Docs active/MISSION_EDITOR_UNIFICATION.md, "Components"), mounted once
  // across system switches; the protocol panel in `children` attaches its content. Editing is locked while a transfer runs.
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import { transferLocksEditing } from '$lib/stores/missionTransfer';
  import { missionManagerOpen } from '$lib/stores/missionManager';
  import { safeHomeManagerOpen } from '$lib/stores/safehome';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { modalOpen } from '$lib/actions/modalLayer';
  import ConfirmDialog from '$lib/components/ConfirmDialog.svelte';
  import MissionSaveDialog from '$lib/components/mission/MissionSaveDialog.svelte';
  import MissionManager from '$lib/components/mission/MissionManager.svelte';
  import SafeHomeManager from '$lib/components/mission/SafeHomeManager.svelte';
  import PanelShell from '$lib/components/panel/PanelShell.svelte';
  import Button from '$lib/components/panel/Button.svelte';
  import AutopilotSelect from '$lib/components/mission/AutopilotSelect.svelte';
  import MissionTransferSlot from './MissionTransferSlot.svelte';
  import MissionSyncSummary from './MissionSyncSummary.svelte';
  import WpDetailCard from './WpDetailCard.svelte';

  let { children }: { children: Snippet } = $props();

  let confirmDialog: ReturnType<typeof ConfirmDialog>;
  let missionSaveDialog: ReturnType<typeof MissionSaveDialog>;

  // Raw: a deep proxy would copy the props' values instead of reading through their getters.
  let content = $state.raw<MissionFrameContent | null>(null);
  // Identity checks use this plain copy: a teardown (detach) reads a state as it was before the current change.
  let shown: MissionFrameContent | null = null;

  let statusMessage = $state('');
  // A result that worked is confirmed in green, a refusal or failure in amber.
  let statusOk = $state(false);
  function setStatus(text: string, ok = false) {
    statusOk = ok;
    statusMessage = text;
  }

  // Runs in the content's init, inside a render branch: untracked, so its reads do not become that branch's dependencies.
  setMissionFrameHost({
    attach: (c) => untrack(() => {
      shown = c;
      content = c;
      setStatus('');
      showPatternPanel = false;
      shownPatternKey = c.patternKey ?? '';
      selAnchor = -1;
      confirmDialog?.cancel();
      missionSaveDialog?.cancel();
    }),
    detach: (c) => { if (shown === c) { shown = null; content = null; } },
    shows: (c) => shown === c,
    setStatus,
    saveUi: {
      confirm: (opts) => confirmDialog.show(opts),
      askName: (defaultName) => missionSaveDialog.show({ defaultName }),
    },
  });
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
    if (content?.editing) return;
    untrack(() => {
      if (!showPatternPanel) return;
      showPatternPanel = false;
      import('$lib/stores/surveyPattern.svelte').then(m => m.exitPatternMode());
    });
  });
  let shownPatternKey = '';
  $effect(() => {
    const key = content?.patternKey ?? '';
    if (key === shownPatternKey) return;
    shownPatternKey = key;
    untrack(() => { showPatternPanel = false; });
  });

  // Ctrl+Z undo, Ctrl+Y / Ctrl+Shift+Z redo, Ctrl+A select all: edit mode, not over a dialog, not in a text field
  // (its own undo keeps working).
  function onKeydown(e: KeyboardEvent) {
    const c = content;
    if (!c?.editing || showPatternPanel || modalOpen()) return;
    if (!(e.ctrlKey || e.metaKey)) return;
    const tgt = e.target as HTMLElement | null;
    const tag = tgt?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tgt?.isContentEditable) return;
    const k = e.key.toLowerCase();
    if (k === 'a') { e.preventDefault(); c.selection.all(); return; }
    if ($transferLocksEditing) return;
    if (k === 'z' && !e.shiftKey) { e.preventDefault(); c.onundo(); }
    else if ((k === 'z' && e.shiftKey) || k === 'y') { e.preventDefault(); c.onredo(); }
  }

  // Plain click = single; Ctrl/⌘ = toggle; Shift = range; the number badge toggles. Multi-select is edit mode only.
  let selAnchor = -1;
  function rowClick(e: MouseEvent, i: number) {
    const c = content;
    if (!c) return;
    const { editing, selection } = c;
    if (editing && e.shiftKey && selAnchor >= 0) {
      selection.listPick.pending = true;
      selection.range(selAnchor, i);
    } else if (editing && (e.ctrlKey || e.metaKey)) {
      selection.listPick.pending = true;
      selection.toggle(i);
      selAnchor = i;
    } else if (!editing && c.primary === i) {
      selection.clear();
    } else {
      selection.single(i);
      selAnchor = i;
      // The waypoint's editor opens at its marker and brings it into view itself.
      if (editing) requestMapAccess();
      else c.focusRow(i);
    }
  }
  function badgeClick(e: MouseEvent, i: number) {
    e.stopPropagation();
    const c = content;
    if (!c) return;
    if (c.editing) { c.selection.listPick.pending = true; c.selection.toggle(i); }
    else if (c.primary === i) c.selection.clear();
    else { c.selection.single(i); c.focusRow(i); }
    selAnchor = i;
  }
  const rowCtl: RowCtl = { click: rowClick, badge: badgeClick };
</script>

<svelte:window onkeydown={onKeydown} />

<!-- First: the protocol panel attaches its content in its init, before the blocks below read it. -->
{@render children()}

{#if content}
{@const c = content}
{#snippet toolbar()}
  <div class="miss-toolbar">
    <Button variant="mode" active={c.editing} icon="edit" onclick={c.ontoggleedit} title={$t('mission.toggleEdit')}>
      {c.editing ? $t('mission.editing') : $t('mission.edit')}
    </Button>
    {#if c.editing}
      <Button variant="mode" active={showPatternPanel} icon="map" disabled={$transferLocksEditing && !showPatternPanel}
        title={$transferLocksEditing && !showPatternPanel ? lockText : undefined} onclick={togglePattern}>{$t('survey.pattern')}</Button>
    {:else}
      <Button variant="standard" icon="library" onclick={() => missionManagerOpen.set(true)} title={$t('mission.missionManager')}>
        {$t('mission.manager')}
      </Button>
      {#if c.safehomeButton}
        <Button variant="standard" icon="home" onclick={() => safeHomeManagerOpen.set(true)} title={$t('safehome.title')} />
      {/if}
    {/if}
    <div class="tb-spacer"></div>
    {@render c.toolbarEnd?.()}
    {#if c.editing && c.selectionSize > 0}
      <Button variant="danger" icon="close" disabled={$transferLocksEditing} onclick={c.onremoveselected}
        title={$transferLocksEditing ? lockText : $t('mission.removeWp')} />
    {/if}
    <Button variant="danger" icon="delete" disabled={(c.clearDisabled ?? false) || $transferLocksEditing} onclick={c.onclear}
      title={$transferLocksEditing ? lockText : $t('mission.clearMission')} />
  </div>
{/snippet}

{#snippet body()}
  <div class="miss-dropzone">
    {@render c.notices?.()}
    {@render c.tabs?.()}
    {#if showPatternPanel}
      {#await import('./SurveyPatternPanel.svelte')}
        <div class="wp-empty">{$t('survey.loading')}</div>
      {:then { default: SurveyPatternPanel }}
        <SurveyPatternPanel ongenerate={() => { showPatternPanel = false; }} />
      {:catch error}
        <div class="wp-empty">⚠ {$t('survey.error', { values: { error: error instanceof Error ? error.message : String(error) } })}</div>
      {/await}
    {:else if c.empty}
      <div class="wp-empty">{c.editing ? $t('mission.emptyEdit') : $t('mission.emptyView')}</div>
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
        <tbody>{@render c.rows(rowCtl)}</tbody>
      </table>
      {#if c.editing}<div class="wp-empty wp-hint">{c.hint}</div>{/if}
    {/if}
  </div>
{/snippet}

{#snippet footer()}
  <div class="miss-footer">
    {#if c.detail}<WpDetailCard detail={c.detail} editing={c.editing} />{/if}
    <MissionTransferSlot download={c.transfer.download} upload={c.transfer.upload} clear={c.transfer.clear}
      showRows={!showPatternPanel} stats={showPatternPanel ? null : c.stats} status={statusMessage} {statusOk}>
      {@render c.eepromRow?.()}
      <div class="ctrl-row">
        <Button variant="data" icon="library" full disabled={c.libraryDisabled} onclick={c.onsavelibrary}>{$t('mission.saveToLibrary')}</Button>
      </div>
      <div class="ctrl-row">
        <Button variant="standard" icon="folder" full disabled={$transferLocksEditing} title={$transferLocksEditing ? lockText : undefined}
          onclick={c.onopenfile}>{$t('mission.open')}</Button>
        <Button variant="standard" icon="save" full disabled={c.saveFileDisabled ?? false} title={c.saveFileTitle ?? ''} onclick={c.onsavefile}>{$t('mission.save')}</Button>
      </div>
      {@render c.lockNotes?.()}
    </MissionTransferSlot>
    {#if c.summary}<MissionSyncSummary label={c.summary.label} modified={c.summary.modified} flags={c.summary.flags} />{/if}
  </div>
{/snippet}

{#if c.safehomeView && $safeHomeManagerOpen}
  <SafeHomeManager onBack={() => safeHomeManagerOpen.set(false)} />
{:else if $missionManagerOpen}
  <MissionManager onBack={() => missionManagerOpen.set(false)} />
{:else}
  <div class="mission-panel">
    <PanelShell variant="compact" title={$t('nav.mission')} {toolbar} {body} {footer}>
      {#snippet headerActions()}
        <!-- In the title row: the toolbar row is full while editing. -->
        {#if c.editing && !showPatternPanel}
          <Button variant="standard" icon="undo" disabled={!c.canUndo || $transferLocksEditing} onclick={c.onundo} title={$t('mission.undo')} />
          <Button variant="standard" icon="redo" disabled={!c.canRedo || $transferLocksEditing} onclick={c.onredo} title={$t('mission.redo')} />
        {/if}
        <AutopilotSelect />
      {/snippet}
    </PanelShell>
  </div>
{/if}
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
