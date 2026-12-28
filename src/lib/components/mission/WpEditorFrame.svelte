<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- WpEditorFrame.svelte: the shell of the map's waypoint editor, the protocol editor supplies the fields. Class
     names and nesting are what MissionLayer.svelte's global styles and the docking in missionEditorPopup expect. -->
<script lang="ts" generics="M extends { idx: number }">
  import type { Snippet } from 'svelte';
  import { t } from 'svelte-i18n';
  import { iconSvg } from '$lib/components/panel/Button.svelte';

  type Props = {
    class?: string;
    header: Snippet;
    /** The waypoint's own rows. */
    children: Snippet;
    mods: M[];
    modHeader: Snippet<[M]>;
    modBody: Snippet<[M]>;
    modRemoveTitle: (m: M) => string;
    modClass?: (m: M) => string;
    onModRemove: (m: M) => void;
    /** The options of the add-modifier select, its placeholder first: the select returns to it after a pick. */
    addModOptions: Snippet;
    addModDisabled?: boolean;
    onAddMod: (value: string) => void;
    /** Rows between the add-modifier select and the actions. */
    extra?: Snippet;
    canMoveUp: boolean;
    canMoveDown: boolean;
    onMoveUp: () => void;
    onMoveDown: () => void;
    onRemove: () => void;
  };
  let {
    class: cls = '', header, children, mods, modHeader, modBody, modRemoveTitle, modClass, onModRemove,
    addModOptions, addModDisabled = false, onAddMod, extra, canMoveUp, canMoveDown, onMoveUp, onMoveDown, onRemove,
  }: Props = $props();

  /** The trash can of the panel buttons: an X reads as "close". */
  const REMOVE_ICON_HTML = iconSvg('delete');

  function addMod(e: Event & { currentTarget: HTMLSelectElement }) {
    const value = e.currentTarget.value;
    e.currentTarget.selectedIndex = 0;
    onAddMod(value);
  }
</script>

<div class="wp-editor-popup ctl-flight {cls}">
  <div class="wpe-header">{@render header()}</div>
  {@render children()}
  {#each mods as m (m.idx)}
    <div class="wpe-mod-section {modClass?.(m) ?? ''}">
      <div class="wpe-mod-header">
        {@render modHeader(m)}
        <button class="wpe-mod-remove" title={modRemoveTitle(m)} onclick={() => onModRemove(m)}>{@html REMOVE_ICON_HTML}</button>
      </div>
      {@render modBody(m)}
    </div>
  {/each}
  <div class="wpe-add-mod">
    <select disabled={addModDisabled} onchange={addMod}>{@render addModOptions()}</select>
  </div>
  {@render extra?.()}
  <div class="wpe-actions">
    <button disabled={!canMoveUp} title={$t('missionLayer.moveUp')} onclick={onMoveUp}>▲</button>
    <button disabled={!canMoveDown} title={$t('missionLayer.moveDown')} onclick={onMoveDown}>▼</button>
    <button class="wpe-remove" title={$t('missionLayer.removeWp')} onclick={onRemove}>{@html REMOVE_ICON_HTML}</button>
  </div>
</div>
