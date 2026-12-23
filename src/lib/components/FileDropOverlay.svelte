<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Drop zones while a file is dragged over the window. Outside the zoomed `.ui-scale`: the rects are viewport px.
  // Never takes pointer events: the drop is hit-tested against the elements under it.
  import { t } from 'svelte-i18n';
  import { iconSvg } from '$lib/components/panel/Button.svelte';
  import type { DropZones } from '$lib/helpers/fileDrop';
  import type { DropSpot, ZoneRect } from '$lib/controllers/fileDrop.svelte';

  let { zones, panelRect = null, hover = null }: {
    zones: DropZones;
    panelRect?: ZoneRect | null;
    hover?: DropSpot | null;
  } = $props();

  const REST_INSET = 4;
  const panel = $derived(zones.panel && panelRect ? { ...zones.panel, rect: panelRect } : null);

  // The panel's box is cut out of the window-wide zone (even-odd: outer ring, then the hole, in the zone's own px).
  const restClip = $derived.by(() => {
    if (!panel) return 'none';
    const l = panel.rect.left - REST_INSET, t = panel.rect.top - REST_INSET;
    const r = panel.rect.right - REST_INSET, b = panel.rect.bottom - REST_INSET;
    return `polygon(evenodd, 0 0, 100% 0, 100% 100%, 0 100%, 0 0, ${l}px ${t}px, ${r}px ${t}px, ${r}px ${b}px, ${l}px ${b}px, ${l}px ${t}px)`;
  });
  // The rest label sits in the free part right of the panel.
  const restLabelLeft = $derived(panel ? `calc((${panel.rect.right}px + 100vw) / 2)` : '50%');

  function zoneClass(spot: DropSpot): string {
    return hover === spot ? 'on' : hover ? 'dim' : '';
  }
</script>

<div class="fdo">
  {#if zones.rest}
    <div class="fdo-zone {zoneClass('rest')}" style:inset="{REST_INSET}px" style:clip-path={restClip}></div>
    <div class="fdo-label {zoneClass('rest')}" style:left={restLabelLeft} style:top="50%">
      <span class="fdo-icon">{@html iconSvg(zones.rest.icon)}</span>
      {$t(zones.rest.key)}
    </div>
  {/if}
  {#if panel}
    <div
      class="fdo-zone {zoneClass('panel')}"
      style:left="{panel.rect.left}px"
      style:top="{panel.rect.top}px"
      style:width="{panel.rect.right - panel.rect.left}px"
      style:height="{panel.rect.bottom - panel.rect.top}px"
    ></div>
    <div
      class="fdo-label {zoneClass('panel')}"
      style:left="{(panel.rect.left + panel.rect.right) / 2}px"
      style:top="{(panel.rect.top + panel.rect.bottom) / 2}px"
    >
      <span class="fdo-icon">{@html iconSvg(panel.label.icon)}</span>
      {$t(panel.label.key)}
    </div>
  {/if}
</div>

<style>
  .fdo {
    position: fixed;
    inset: 0;
    z-index: 10000;
    pointer-events: none;
  }
  .fdo-zone {
    position: fixed;
    box-sizing: border-box;
    background: rgba(55, 168, 219, 0.1);
    border: 2px dashed rgba(55, 168, 219, 0.6);
    border-radius: 8px;
    transition: background 0.12s ease, border-color 0.12s ease, opacity 0.12s ease;
  }
  .fdo-zone.on {
    background: rgba(55, 168, 219, 0.22);
    border-color: #37a8db;
  }
  .fdo-zone.dim {
    opacity: 0.45;
  }
  .fdo-label {
    position: fixed;
    transform: translate(-50%, -50%);
    display: flex;
    align-items: center;
    gap: calc(8px * var(--ui-scale, 1));
    padding: calc(8px * var(--ui-scale, 1)) calc(14px * var(--ui-scale, 1));
    font-family: 'Segoe UI', Tahoma, sans-serif;
    font-size: calc(14px * var(--ui-scale, 1));
    font-weight: 600;
    white-space: nowrap;
    color: #e0e0e0;
    background: rgba(46, 46, 46, 0.85);
    border: 1px solid rgba(55, 168, 219, 0.5);
    border-radius: 8px;
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.4);
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
    transition: opacity 0.12s ease, color 0.12s ease, border-color 0.12s ease;
  }
  .fdo-label.on {
    color: #37a8db;
    border-color: #37a8db;
  }
  .fdo-label.dim {
    opacity: 0.55;
  }
  .fdo-icon {
    display: inline-flex;
  }
  .fdo-icon :global(svg) {
    width: 1.3em;
    height: 1.3em;
  }
</style>
