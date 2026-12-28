<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- MissionLayer.svelte: mounts the INAV or the ArduPilot / PX4 mission layer for the active system, and holds
     the global stylesheet of both. The order of its rules is part of the cascade. -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { get } from 'svelte/store';
  import { autopilotSystem, type AutopilotSystem } from '$lib/stores/autopilotContext';
  import InavMissionLayer from './InavMissionLayer.svelte';
  import ArduMissionLayer from './ArduMissionLayer.svelte';
  import type L from 'leaflet';

  interface Props { map: L.Map; }
  let { map }: Props = $props();

  let currentSystem = $state<AutopilotSystem>(get(autopilotSystem));
  const unsub = autopilotSystem.subscribe(s => { currentSystem = s; });
  onDestroy(() => unsub());
</script>

{#if currentSystem === 'inav'}
  <InavMissionLayer {map} />
{:else}
  <ArduMissionLayer {map} />
{/if}

<style>
  :global(.mission-wp-icon) { background: none !important; border: none !important; }
  :global(.mission-fbh-icon) { background: none !important; border: none !important; }
  /* The waypoint SVG scale (UI scale × global size × --marker-scale) lives in Map.svelte. */
  /* Active target waypoint, 0.5 Hz. Only `filter` is animated: it never fights Leaflet's positioning
     transform on the marker element. */
  :global(.mission-wp-active) {
    animation: wpActiveGlow 2s ease-in-out infinite;
    will-change: filter;
  }
  @keyframes wpActiveGlow {
    0%, 100% { filter: brightness(1)   drop-shadow(0 0 2px rgba(89,170,41,0.55)); }
    50%      { filter: brightness(1.6) drop-shadow(0 0 9px rgba(89,170,41,0.95)); }
  }
  /* WebKitGTK: the shared 1 Hz blink (stores/pulseBlink.ts) instead of the loop, which costs a full core
     there, off screen too. */
  :global(html.kite-blink-mode .mission-wp-active) {
    animation: none;
    filter: brightness(1) drop-shadow(0 0 2px rgba(89, 170, 41, 0.55));
  }
  :global(html.kite-blink-mode.kite-blink .mission-wp-active) {
    filter: brightness(1.6) drop-shadow(0 0 9px rgba(89, 170, 41, 0.95));
  }
  /* The map (and thus this Leaflet popup) is unzoomed, so scale the editor box to match
     the global UI scale. Origin bottom-centre keeps the popup anchored over the WP (tip
     stays put, box grows upward). --ui-scale is inherited from .ui-root. */
  :global(.wp-editor-popup-container .leaflet-popup-content-wrapper) { background: rgba(30,30,30,0.82); backdrop-filter: var(--glass-blur, blur(6px)); -webkit-backdrop-filter: var(--glass-blur, blur(6px)); color: #ccc; border: 1px solid rgba(55,168,219,0.35); border-radius: 8px; box-shadow: 0 6px 24px rgba(0,0,0,0.5); padding: 0; transform: scale(var(--ui-scale, 1)); transform-origin: bottom center; }
  :global(.wp-editor-popup-container .leaflet-popup-content) { margin: 0; width: auto !important; }
  :global(.wp-editor-popup-container .leaflet-popup-tip) { background: rgba(30,30,30,0.82); backdrop-filter: var(--glass-blur, blur(6px)); -webkit-backdrop-filter: var(--glass-blur, blur(6px)); border: 1px solid rgba(55,168,219,0.35); }
  :global(.wp-editor-popup) { padding: 10px; font-size: 13px; min-width: 190px; }
  /* Docked (helpers/missionEditorPopup.svelte.ts → placeEditor): off its marker, at the right edge of the free
     map area. `!important` against the position Leaflet keeps writing inline. */
  :global(.wp-editor-popup-container.wp-editor-docked) {
    position: absolute !important;
    top: var(--wpe-dock-top, 8px) !important;
    right: var(--wpe-dock-right, 8px) !important;
    left: auto !important;
    bottom: auto !important;
    transform: none !important;
    margin: 0 !important;
    z-index: 1000;
    cursor: auto;
  }
  :global(.wp-editor-docked .leaflet-popup-tip-container) { display: none; }
  /* The wrapper is drawn at the UI scale: it grows from the docked corner, and its height limit is a
     screen value. */
  :global(.wp-editor-docked .leaflet-popup-content-wrapper) {
    transform-origin: top right;
    max-height: calc(var(--wpe-dock-max-height, 80vh) / var(--ui-scale, 1));
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  /* Negative margins cancel the 10px popup padding, so the sticky bars cover the scrolled fields edge to edge. */
  :global(.wp-editor-docked .wpe-header) { position: sticky; top: 0; z-index: 1; margin: -10px -10px 6px; padding: 10px 10px 4px; background: rgb(30, 30, 30); }
  :global(.wp-editor-docked .wpe-actions) { position: sticky; bottom: 0; margin: 6px -10px -10px; padding: 6px 10px 10px; background: rgb(30, 30, 30); }
  :global(.wpe-header) { display: flex; align-items: center; gap: 6px; font-weight: bold; font-size: 14px; color: #37a8db; margin-bottom: 6px; border-bottom: 1px solid #444; padding-bottom: 4px; }
  :global(.wpe-num) { flex-shrink: 0; }
  :global(.wpe-cmd-select) { flex: 1; background: #1e1e1e; color: #ccc; border: 1px solid #555; border-radius: 3px; padding: 2px 4px; font-size: 12px; font-weight: normal; cursor: pointer; color-scheme: dark; }
  :global(.wpe-cmd-select:focus) { border-color: #37a8db; outline: none; }
  :global(.wpe-type-name) { color: #888; font-weight: normal; font-size: 12px; margin-left: 4px; }
  :global(.wpe-row) { display: flex; align-items: center; gap: 6px; margin-bottom: 5px; }
  :global(.wpe-row label) { width: 52px; color: #888; font-size: 12px; flex-shrink: 0; }
  :global(.wpe-row .wpe-end) { margin-left: auto; display: flex; }
  :global(.wpe-row input:not(.ns-input)) { background: #2a2a2a; color: #ccc; border: 1px solid #555; border-radius: 0; padding: 3px 4px; font-size: 13px; width: 52px; text-align: center; appearance: textfield; -moz-appearance: textfield; }
  :global(.wpe-row input:not(.ns-input)::-webkit-inner-spin-button), :global(.wpe-row input:not(.ns-input)::-webkit-outer-spin-button) { -webkit-appearance: none; margin: 0; }
  :global(.wpe-row input:not(.ns-input):focus) { border-color: #37a8db; outline: none; }
  :global(.wpe-coord-input) { width: 110px !important; text-align: right !important; }
  :global(.wpe-row select) { background: #2a2a2a; color: #ccc; border: 1px solid #555; border-radius: 3px; padding: 3px 4px; font-size: 13px; flex: 1; }
  :global(.wpe-toggle) { background: #2a2a2a; color: #ccc; border: 1px solid #555; border-radius: 3px; padding: 3px 8px; font-size: 12px; cursor: pointer; }
  :global(.wpe-toggle:hover) { background: #3a3a3a; }
  /* A ring, not a fill: red and the accent already mean selected and active. */
  :global(.mission-wp-noterrain) { outline: 3px solid #f39c12; outline-offset: 2px; border-radius: 50%; }
  :global(.mission-wp-jumperror) { outline: 3px dashed #d40000; outline-offset: 2px; border-radius: 50%; }
  :global(.wpe-unit) { color: #888; font-size: 12px; white-space: nowrap; }
  :global(.wpe-ua-row) { gap: 4px; }
  :global(.wpe-ua-btn) { padding: 2px 5px; border: 1px solid #555; border-radius: 3px; background: #2a2a2a; color: #777; cursor: pointer; font-size: 10px; font-weight: 600; transition: all 0.15s; }
  :global(.wpe-ua-btn.active) { background: #37a8db; color: #fff; border-color: #37a8db; }
  :global(.wpe-ua-btn:hover:not(.active)) { background: #3a3a3a; color: #ccc; }
  :global(.wpe-mod-section) { margin-top: 6px; padding-top: 5px; border-top: 1px dashed #555; }
  :global(.wpe-mod-header) { display: flex; align-items: center; justify-content: space-between; font-size: 12px; font-weight: 600; color: #e67e22; margin-bottom: 4px; }
  /* The danger look of the panel buttons (panel/Button.svelte), in the size of this popup. */
  :global(.wpe-mod-remove) { background: #2a2a2a; border: 1px solid #c0392b; border-radius: 3px; color: #e74c3c; cursor: pointer; font-size: 12px; padding: 2px 5px; line-height: 1; }
  :global(.wpe-mod-remove:hover) { background: rgba(192, 57, 43, 0.18); border-color: #e74c3c; color: #ff6b5b; }
  :global(.wpe-remove svg), :global(.wpe-mod-remove svg) { width: 1.2em; height: 1.2em; display: block; }
  :global(.wpe-add-mod) { margin-top: 4px; }
  :global(.wpe-add-mod select) { width: 100%; background: #2a2a2a; color: #888; border: 1px dashed #555; border-radius: 3px; padding: 3px 4px; font-size: 12px; cursor: pointer; }
  :global(.wpe-actions) { display: flex; gap: 4px; margin-top: 6px; padding-top: 4px; border-top: 1px solid #444; }
  :global(.wpe-actions button) { padding: 3px 10px; border: 1px solid #555; border-radius: 3px; background: #2a2a2a; color: #ccc; cursor: pointer; font-size: 13px; }
  :global(.wpe-actions button:hover:not(:disabled)) { background: #3a3a3a; }
  :global(.wpe-actions button:disabled) { opacity: 0.3; cursor: not-allowed; }
  :global(.wpe-remove) { margin-left: auto; border-color: #c0392b !important; color: #e74c3c !important; }
  :global(.wpe-remove:hover) { background: #c0392b !important; color: #fff !important; }
  :global(.wp-editor-popup select) { color-scheme: dark; }

  /* One control look for the whole editor: the flight-control height (--ctl-h) and the panels' field
     colours. After the base rules above: it overrides them. */
  :global(.wp-editor-popup select),
  :global(.wp-editor-popup .wpe-toggle),
  :global(.wp-editor-popup .wpe-actions button),
  :global(.wp-editor-popup .wpe-adv-toggle),
  :global(.wp-editor-popup .wpe-row input:not(.ns-input)) {
    box-sizing: border-box;
    height: var(--ctl-h);
    background-color: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
  }
  :global(.wp-editor-popup select) { padding: 0 22px 0 8px; cursor: pointer; }
  :global(.wp-editor-popup select:focus),
  :global(.wp-editor-popup .wpe-row input:not(.ns-input):focus) { border-color: #37a8db; outline: none; }
  :global(.wp-editor-popup .wpe-cmd-select) { flex: 1; min-width: 0; font-weight: normal; }
  :global(.wp-editor-popup .wpe-add-mod select) { width: 100%; color: #b8b8b8; }
  :global(.wp-editor-popup .wpe-row input:not(.ns-input)) { padding: 0 8px; }
  :global(.wp-editor-popup .wpe-coord-input) { flex: 1; min-width: 0; width: auto !important; }
  :global(.wp-editor-popup .wpe-toggle) { min-width: 52px; padding: 0 10px; cursor: pointer; }
  :global(.wp-editor-popup .wpe-toggle.wpe-toggle-warn) { color: #f39c12; border-color: #f39c12; }
  :global(.wp-editor-popup .wpe-actions button) { min-width: 40px; padding: 0 10px; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; }
  :global(.wp-editor-popup .wpe-toggle:hover),
  :global(.wp-editor-popup .wpe-actions button:hover:not(:disabled)),
  :global(.wp-editor-popup .wpe-adv-toggle:hover) { background-color: rgba(55, 168, 219, 0.18); border-color: rgba(55, 168, 219, 0.5); }
  :global(.wp-editor-popup .wpe-adv-toggle) { display: block; width: 100%; margin-top: 6px; padding: 0 8px; text-align: left; color: #9fd4ee; cursor: pointer; }
  :global(.wp-editor-popup .wpe-mod-remove) { box-sizing: border-box; width: var(--ctl-h); height: var(--ctl-h); display: inline-flex; align-items: center; justify-content: center; padding: 0; border-radius: 4px; }
  :global(.wp-editor-popup .wpe-ua-btn) { box-sizing: border-box; min-width: 30px; height: var(--ctl-h); border-radius: 4px; }

  :global(.wp-param-label-wrapper) { background: none !important; border: none !important; overflow: visible !important; width: auto !important; height: auto !important; }
  :global(.wp-param-label) { background: rgba(30,30,30,0.88); color: #ccc; padding: 3px 8px; border-radius: 4px; font-size: 12px; line-height: 1.4; white-space: nowrap; border: 1px solid rgba(55,168,219,0.35); pointer-events: none; transform: scale(var(--ui-scale, 1)); transform-origin: top left; }
  /* After the control look: `.wpe-adv-toggle:hover` takes its colour over `.wp-editor-popup .wpe-adv-toggle`
     by order alone. ArduPilot param labels are longer: a wider no-wrap label column on that popup only. */
  :global(.wp-editor-popup-ardu .wpe-row label) { width: 78px; white-space: nowrap; }
  :global(.wpe-applies) { color: #888; font-size: 10px; font-weight: 400; margin-left: 4px; }
  :global(.wpe-canonical) { color: #7a7a7a; font-size: 10px; font-weight: 400; font-family: 'Consolas', monospace; }
  :global(.wpe-canonical-line) { margin: 1px 0 4px; padding-left: 2px; }
  :global(.wpe-info) { color: #37a8db; font-size: 10px; cursor: help; opacity: 0.8; }
  :global(.wpe-adv-toggle) { display: block; width: 100%; text-align: left; background: none; border: none; border-top: 1px dashed #555; margin-top: 4px; padding: 4px 0 2px; color: #37a8db; font-size: 11px; cursor: pointer; }
  :global(.wpe-adv-toggle:hover) { color: #5cc0ec; }
  :global(.wpe-adv-body) { margin-top: 2px; }
  /* Purple: the colour of the jump line. */
  :global(.mission-jump-badge) {
    display: flex; align-items: center; justify-content: center;
    background: #8e44ad; color: #fff;
    font-size: 11px; font-weight: 700; line-height: 1;
    border: 1px solid rgba(255, 255, 255, 0.85); border-radius: 9px;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.45);
    white-space: nowrap;
  }
</style>
