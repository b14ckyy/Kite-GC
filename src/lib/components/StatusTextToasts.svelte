<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- StatusTextToasts — FC system messages in a frame hanging from the top bar: live lines, and the session
     history when opened (expiry, filter and sound live in the store). Pinned GCS notices sit below the frame. -->
<script lang="ts">
  import { slide } from 'svelte/transition';
  import { flip } from 'svelte/animate';
  import { t } from 'svelte-i18n';
  import { statusTexts, statusHistory, type StatusTextLevel } from '$lib/stores/statusText';

  const ICON: Record<StatusTextLevel, string> = { error: '⚠', warning: '▲', info: 'ⓘ', debug: '⋯' };

  /** A replay player hangs where the idle strip would: only live lines show the frame then. */
  let { replay = false }: { replay?: boolean } = $props();

  let pinned = $derived($statusTexts.filter((m) => m.pinned));
  let live = $derived($statusTexts.filter((m) => !m.pinned));

  let open = $state(false);
  let dock = $state<HTMLDivElement | undefined>(undefined);
  let scroller = $state<HTMLDivElement | undefined>(undefined);
  let lines = $derived(open ? $statusHistory : live);
  let hasFrame = $derived($statusHistory.length > 0 && (!replay || live.length > 0));

  $effect(() => {
    if (!hasFrame) open = false;
  });

  // A closed box cannot scroll but keeps its offset: back to the newest line.
  $effect(() => {
    if (!open && scroller) scroller.scrollTop = 0;
  });

  // Capture phase: the maps stop pointer events before they bubble.
  $effect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (!dock?.contains(e.target as Node)) open = false;
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') open = false;
    };
    window.addEventListener('pointerdown', away, true);
    window.addEventListener('keydown', esc);
    return () => {
      window.removeEventListener('pointerdown', away, true);
      window.removeEventListener('keydown', esc);
    };
  });

  function clock(at: number): string {
    return new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
  }
</script>

{#if hasFrame || pinned.length}
  <div class="msg-dock" bind:this={dock}>
    {#if hasFrame}
      <div class="msg-frame" class:open class:live={!open && live.length > 0} role="log">
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="msg-scroll" bind:this={scroller} onclick={() => (open = true)}>
          <div class="msg-lines">
            {#each lines as msg (msg.id)}
              <div class="msg-line {msg.level}" title={msg.text} animate:flip={{ duration: 160 }} transition:slide|global={{ duration: 160 }}>
                {#if open}<span class="m-time">{clock(msg.at)}</span>{/if}
                <span class="m-icon">{ICON[msg.level]}</span>
                {#if msg.vehicle}
                  <span class="m-vehicle" style:--vc={msg.vehicle.color} title={msg.vehicle.name}>
                    <span class="m-vdot"></span>{msg.vehicle.name}
                  </span>
                {/if}
                <span class="m-text">{msg.text}</span>
                {#if msg.repeats > 1}<span class="m-count">×{msg.repeats}</span>{/if}
              </div>
            {/each}
          </div>
        </div>
        {#if open || !live.length}
          <button type="button" class="msg-lip" aria-expanded={open} onclick={() => (open = !open)}
            aria-label={$t(open ? 'systemMessages.hideHistory' : 'systemMessages.showHistory')}
            title={$t(open ? 'systemMessages.hideHistory' : 'systemMessages.showHistory')}>
            <svg viewBox="0 0 16 8" width="16" height="8" aria-hidden="true"><path d="M2 1.5 8 6.5 14 1.5" /></svg>
          </button>
        {/if}
      </div>
    {/if}
    {#each pinned as msg (msg.id)}
      <div class="msg-line error pinned" transition:slide|global={{ duration: 160 }}>
        <span class="m-icon">{ICON.error}</span>
        <span class="m-text">{msg.text}</span>
      </div>
    {/each}
  </div>
{/if}

<style>
  .msg-dock {
    position: absolute;
    top: calc(53px * var(--ui-scale, 1));
    /* --toast-dock-inset = viewport right edge of an open left-docked panel (0 when none). With 600px free
       beside it the dock centres in that band; with less --dock-shift is 0 and it stays frame-centred, under
       the panel. */
    --dock-shift: clamp(0px, calc((100vw - var(--toast-dock-inset, 0px) - 600px) * 9999), var(--toast-dock-inset, 0px));
    left: calc(var(--dock-shift) + 8px);
    right: 8px;
    margin-inline: auto;
    z-index: 480; /* below the radar conflict banner (500) */
    width: min(460px, calc(100vw - 32px));
    /* The panel edge arrives in steps (mid entry animation, then at its end, 0 on close). */
    transition: left 0.2s ease;
    display: flex;
    flex-direction: column;
    gap: 4px;
    pointer-events: none;
    font-family: 'Segoe UI', Tahoma, sans-serif;
  }

  /* Mobile: the wrapping toolbar's height varies, so track --toolbar-h; .app-toasts is already offset by
     --safe-top, which --toolbar-h includes too — subtract it to not count the status-bar strip twice. */
  :global(html.is-mobile) .msg-dock {
    top: calc(var(--toolbar-h, 53px) * var(--ui-scale, 1) - var(--safe-top, 0px));
  }
  /* Phone: the parent .app-toasts IS the band between the corner buttons (at --safe-top), so the band caps the
     width and --dock-shift, a viewport x, loses the band's left edge (--toast-band-left). */
  :global(html.is-phone) .msg-dock {
    top: 0;
    left: calc(max(var(--dock-shift) - var(--toast-band-left, 0px), 0px) + 8px);
    width: min(460px, calc(100% - 16px));
  }

  .msg-frame {
    pointer-events: auto;
    background: rgba(30, 30, 30, 0.82);
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-top: 0;
    border-radius: 0 0 8px 8px;
    box-shadow: 0 3px 12px rgba(0, 0, 0, 0.5);
  }

  /* column-reverse keeps the newest line in view without script, also while nothing scrolls. */
  .msg-scroll {
    display: flex;
    flex-direction: column-reverse;
    max-height: 65px; /* 3 lines, the cut in the gap above them */
    overflow: hidden;
    cursor: pointer;
    transition: max-height 160ms ease;
  }
  .msg-frame.open .msg-scroll { max-height: 218px; /* 10 lines */ overflow-y: auto; }
  .msg-frame.live, .msg-frame.open { padding-top: 4px; }
  .msg-frame.live { padding-bottom: 4px; }
  .msg-lines {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 0 6px;
  }

  .msg-lip {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 18px;
    padding: 0;
    border: 0;
    background: transparent;
    color: #949494;
    cursor: pointer;
  }
  .msg-lip:hover { color: #37a8db; }
  .msg-lip svg { fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; transition: transform 160ms ease; }
  .msg-frame.open .msg-lip svg { transform: rotate(180deg); }

  .msg-scroll::-webkit-scrollbar { width: 6px; }
  .msg-scroll::-webkit-scrollbar-thumb { background: #555; border-radius: 3px; }

  .msg-line {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 2px 6px;
    border-radius: 3px;
    font-size: 12.5px;
    line-height: 1.35;
    white-space: nowrap;
  }
  .m-icon { font-size: 11px; line-height: 1; flex: 0 0 auto; }
  .msg-line.pinned {
    pointer-events: auto;
    padding: 6px 10px;
    border-radius: 6px;
    box-shadow: 0 3px 12px rgba(0, 0, 0, 0.5);
    font-size: 15px;
    font-weight: 700;
    color: #fff;
    background: rgba(170, 20, 20, 0.92);
    font-variant-numeric: tabular-nums;
  }
  .msg-line.pinned .m-icon { font-size: 14px; color: #fff; }
  .msg-dock > .pinned:first-child { margin-top: 3px; }
  .m-text { overflow: hidden; text-overflow: ellipsis; }
  .m-time { flex: 0 0 auto; font-size: 11px; opacity: 0.55; font-variant-numeric: tabular-nums; }
  /* Fleet: which vehicle spoke — a dot in its map colour + its name, so a failing craft is obvious. */
  .m-vehicle {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: 0 0 auto;
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 0 6px 0 4px;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.08);
    font-size: 11px;
    font-weight: 600;
    color: #e0e0e0;
  }
  .m-vdot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--vc, #888);
    box-shadow: 0 0 3px var(--vc, #888);
    flex: 0 0 auto;
  }
  /* Repeat tally for a message the FC keeps re-sending. Dimmed so it reads as metadata, not content. */
  .m-count { flex: 0 0 auto; margin-left: auto; padding-left: 8px; font-size: 11px; opacity: 0.55; font-variant-numeric: tabular-nums; }

  .msg-line.info    { color: #cfe7f3; }
  .msg-line.info .m-icon { color: #37a8db; }
  .msg-line.debug   { color: #b4b4b4; }
  .msg-line.debug .m-icon { color: #949494; }
  .msg-line.warning { color: #f6e3b0; }
  .msg-line.warning .m-icon { color: #f4c020; }
  .msg-line.error   { color: #f6c9c9; background: rgba(120, 30, 30, 0.45); }
  .msg-line.error .m-icon { color: #ff5252; }
</style>
