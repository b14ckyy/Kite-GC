<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // An FC hardware id shown shortened (first 10 chars, full in the tooltip) with a copy button — so a swapped
  // FC's id can be pasted into the existing vehicle entry.
  import { t } from 'svelte-i18n';
  import { copyToClipboard } from '$lib/helpers/clipboard';
  import { shortFcUid } from '$lib/helpers/fcUid';
  import { iconSvg } from '$lib/components/panel/Button.svelte';

  let { uid }: { uid: string } = $props();

  const short = $derived(shortFcUid(uid));

  let copied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | null = null;

  async function copy() {
    if (!(await copyToClipboard(uid))) return;
    copied = true;
    if (copiedTimer) clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => { copied = false; }, 1500);
  }
</script>

<span class="uid-chip">
  <span class="uid-text" title={uid}>{short}</span>
  <button class="uid-copy" class:copied onclick={copy} title={copied ? $t('fcUid.copied') : $t('fcUid.copy')} aria-label={$t('fcUid.copy')}>
    {@html iconSvg(copied ? 'check' : 'copy')}
  </button>
</span>

<style>
  .uid-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .uid-text {
    font-weight: 400;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  /* Inline button height (as the compact Button), grey and wider instead; the negative margin keeps the row
     as tall as its text neighbours. */
  .uid-copy {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 20px;
    margin: -2px 0;
    padding: 0;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #ccc;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 0.15s, border-color 0.15s, color 0.15s;
  }
  .uid-copy :global(svg) {
    width: 13px;
    height: 13px;
    display: block;
  }
  .uid-copy:hover {
    background: rgba(55, 168, 219, 0.18);
    border-color: rgba(55, 168, 219, 0.5);
    color: #e0e0e0;
  }
  .uid-copy.copied {
    color: #59aa29;
  }
</style>
