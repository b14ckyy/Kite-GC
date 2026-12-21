<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Settings → Custom Online Provider: the list of the user's online tile sources and, in its place, the editor
  // of one (UserMapEditor) — a modal, so settings keeps one row. Rows show the host only: path and query may
  // hold an API key.
  import { tick } from 'svelte';
  import { t } from 'svelte-i18n';
  import { settings } from '$lib/stores/settings';
  import { saveUserMap, deleteUserMap } from '$lib/stores/userMaps';
  import type { UserMapSpec } from '$lib/config/mapProviders';
  import { templateHost } from '$lib/helpers/tileTemplate';
  import Button from '$lib/components/panel/Button.svelte';
  import Dialog from '$lib/components/panel/Dialog.svelte';
  import UserMapEditor from '$lib/components/UserMapEditor.svelte';

  let { onClose }: { onClose: () => void } = $props();

  /** null = the list; 'new' = the editor of a new map; otherwise the map being edited. */
  let editing = $state<UserMapSpec | 'new' | null>(null);
  /** Delete takes two clicks: the first arms the row's button. */
  let deleteArmed = $state<string | null>(null);

  let editorRef = $state<{ isDirty: () => boolean; save: () => void } | null>(null);

  function onEscape() {
    // Unsaved input in the editor: Escape does nothing (Cancel discards it on purpose).
    if (editing && editorRef?.isDirty()) return;
    if (editing) closeEditor();
    else onClose();
  }

  function remove(id: string) {
    if (deleteArmed !== id) {
      deleteArmed = id;
      return;
    }
    deleteArmed = null;
    deleteUserMap(id);
    // The pressed button is gone with its row: the box takes the focus.
    void tick().then(() => dlg?.focus());
  }

  let dlg = $state<{ focus: () => void } | null>(null);

  /** Back to the list. The focused editor field is gone with the editor: the box takes the focus. */
  function closeEditor() {
    editing = null;
    void tick().then(() => dlg?.focus());
  }
</script>

<Dialog
  bind:this={dlg}
  title={editing === 'new'
    ? $t('settings.userMaps.titleNew')
    : editing
      ? $t('settings.userMaps.titleEdit')
      : $t('settings.userMaps.title')}
  width={520}
  zIndex={10000}
  onclose={onEscape}
>
  {#if editing}
    {@const editId = editing === 'new' ? null : editing.id}
    <UserMapEditor
      bind:this={editorRef}
      initial={editing === 'new' ? null : editing}
      takenNames={$settings.userMapProviders.filter((m) => m.id !== editId).map((m) => m.name)}
      onSave={(spec) => { saveUserMap(spec); closeEditor(); }}
    />
  {:else if $settings.userMapProviders.length === 0}
    <div class="dialog-empty">{$t('settings.userMaps.empty')}</div>
  {:else}
    <div class="um-list">
      {#each $settings.userMapProviders as m (m.id)}
        <div class="um-row">
          <div class="um-text">
            <span class="um-name">{m.name}</span>
            <span class="um-host">{templateHost(m.url) || '—'}</span>
          </div>
          <Button variant="standard" size="sm" icon="edit" onclick={() => { deleteArmed = null; editing = m; }}>{$t('settings.userMaps.edit')}</Button>
          <Button variant={deleteArmed === m.id ? 'danger' : 'standard'} size="sm" icon="delete" onclick={() => remove(m.id)}>
            {deleteArmed === m.id ? $t('settings.userMaps.deleteConfirm') : $t('settings.userMaps.delete')}
          </Button>
        </div>
      {/each}
    </div>
  {/if}

  {#snippet buttons()}
    {#if editing}
      <Button variant="standard" onclick={closeEditor}>{$t('settings.userMaps.cancel')}</Button>
      <span class="kdlg-spacer"></span>
      <Button variant="data" icon="save" onclick={() => editorRef?.save()}>{$t('settings.userMaps.save')}</Button>
    {:else}
      <Button variant="standard" icon="add" onclick={() => { deleteArmed = null; editing = 'new'; }}>{$t('settings.userMaps.add')}</Button>
      <Button variant="standard" onclick={onClose}>{$t('settings.userMaps.close')}</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .dialog-empty {
    font-size: 12px;
    color: #949494;
    padding: 4px 0;
  }

  /* The dialog's framed field is the list's frame. */
  .um-list {
    display: flex;
    flex-direction: column;
  }
  .um-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 44px;
    padding: 4px 2px;
    border-bottom: 1px solid #272727;
  }
  .um-row:last-child { border-bottom: none; }
  .um-text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .um-name, .um-host { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .um-name { font-size: 13px; color: #e0e0e0; }
  .um-host { font-size: 11px; color: #949494; }
</style>
