<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The app's error message, a toast at the lower edge that closes itself after 30 s. Lives in the
  // panels layer (+page.svelte), so an open panel does not cover it.
  import { t } from 'svelte-i18n';

  let { message, onclose }: { message: string; onclose: () => void } = $props();

  const STAY_MS = 30_000;

  let hovered = $state(false);
  let visible = $state(!document.hidden);
  $effect(() => {
    const onVisibility = () => (visible = !document.hidden);
    document.addEventListener('visibilitychange', onVisibility);
    return () => document.removeEventListener('visibilitychange', onVisibility);
  });

  // Counts only while it can be read: not under the pointer, not while the app is hidden. Restarts on a
  // changed text; the same text set again is no state change and keeps the running timer.
  $effect(() => {
    if (!message || hovered || !visible) return;
    const timer = setTimeout(onclose, STAY_MS);
    return () => clearTimeout(timer);
  });
</script>

{#if message}
  <div class="error-toast" role="alert" onpointerenter={() => (hovered = true)} onpointerleave={() => (hovered = false)}>
    <span class="et-text">{message}</span>
    <button class="et-close" onclick={onclose} title={$t('window.close')} aria-label={$t('window.close')}>✕</button>
  </div>
{/if}

<style>
  .error-toast {
    position: absolute;
    bottom: 32px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 300;
    box-sizing: border-box;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    width: max-content;
    max-width: min(380px, calc(100% - 24px));
    padding: 8px 8px 8px 12px;
    background: #d40000;
    border-radius: 6px;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.45);
    color: #fff;
    font-size: 12px;
    line-height: 1.4;
  }
  /* An import lists one failed file per line. */
  .et-text {
    flex: 1;
    min-width: 0;
    max-height: calc(40vh / var(--ui-scale, 1));
    overflow-y: auto;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
  .et-close {
    flex: none;
    width: 24px;
    height: 24px;
    margin: -3px 0;
    padding: 0;
    background: none;
    border: none;
    border-radius: 4px;
    color: #fff;
    font-size: 14px;
    line-height: 1;
    cursor: pointer;
  }
  .et-close:hover { background: rgba(255, 255, 255, 0.18); }

  /* Phone: in the bottom band between the chip row and the map-control column, above the bar's lift. */
  :global(html.is-phone) .error-toast {
    left: calc(var(--phone-bottom-w, 0px) + var(--phone-debug-w, 0px) + 8px);
    right: calc(var(--phone-panel-w, 0px) - var(--phone-shift, 0px) + 54px);
    bottom: calc(8px + var(--safe-bottom, 0px) + var(--phone-bar-lift, 0px));
    transform: none;
    margin-inline: auto;
    max-width: min(
      380px,
      calc(100% - var(--phone-bottom-w, 0px) - var(--phone-debug-w, 0px) - var(--phone-panel-w, 0px) + var(--phone-shift, 0px) - 62px)
    );
    transition: right 0.3s ease;
  }
</style>
