<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Without WebGL (low-power mode, mobile, a failed 3D view): the 2D map's top-down model, north up, turned by
  // heading and tilted by the attitude, with a horizon for roll and pitch in the corner.
  import { untrack } from 'svelte';
  import { modelUriForPlatform } from '$lib/helpers/uavModels';
  import { loadUavMesh, type UavMesh } from '$lib/helpers/uavMesh';
  import { renderUavTopDown } from '$lib/helpers/uavTopDown';

  let { platformType, roll, pitch, heading }: { platformType: number; roll: number; pitch: number; heading: number } = $props();

  /** Horizon shift per degree of pitch, in % of the disc. */
  const PITCH_PCT = 1.2;

  let host = $state<HTMLDivElement>();
  let canvas = $state<HTMLCanvasElement>();
  let mesh = $state<UavMesh | null>(null);
  /** CSS px of the square drawing area. */
  let side = $state(0);
  let token = 0;

  $effect(() => {
    const el = host;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => {
      side = Math.floor(Math.min(e.contentRect.width, e.contentRect.height));
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  $effect(() => {
    const uri = modelUriForPlatform(platformType);
    untrack(() => {
      const my = ++token;
      loadUavMesh(uri)
        .then((m) => { if (my === token) mesh = m; })
        .catch((e) => console.warn('[fc-status] model mesh failed to load', e));
    });
  });

  $effect(() => {
    const m = mesh;
    const s = side;
    const r = roll, p = pitch, h = heading;
    if (!m || !canvas || s < 1) return;
    const px = Math.round(s * (window.devicePixelRatio || 1));
    if (canvas.width !== px) { canvas.width = px; canvas.height = px; }
    const ctx = canvas.getContext('2d');
    if (ctx) renderUavTopDown(ctx, m, px, h, p, r);
  });

  // INAV pitch − = nose up: the horizon moves down.
  const shift = $derived(Math.max(-45, Math.min(45, -pitch * PITCH_PCT)));
</script>

<div class="sm2" bind:this={host}>
  <canvas class="sm2-model" bind:this={canvas} style="width: {side}px; height: {side}px"></canvas>
  <div class="sm2-horizon">
    <div class="sm2-ball" style="transform: rotate({-roll}deg)">
      <div class="sm2-sky" style="height: {50 + shift}%"></div>
    </div>
    <div class="sm2-wings"></div>
  </div>
</div>

<style>
  .sm2 {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
  }
  .sm2-horizon {
    position: absolute;
    right: 4%;
    bottom: 4%;
    width: 34%;
    aspect-ratio: 1;
    border-radius: 50%;
    overflow: hidden;
    border: 2px solid #555;
  }
  .sm2-ball {
    position: absolute;
    inset: -25%;
    background: linear-gradient(#8b6914, #3d2b1f);
  }
  .sm2-sky {
    width: 100%;
    background: linear-gradient(#1e5f8c, #4a9fd6);
    border-bottom: 2px solid #fff;
  }
  .sm2-wings {
    position: absolute;
    top: 50%;
    left: 22%;
    right: 22%;
    height: 3px;
    margin-top: -1.5px;
    background: #f0c040;
    border-radius: 2px;
  }
</style>
