<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  /** Live (non-ghost) tiles mounted. The phone grid re-creates the tile across a page edge (new before old) and
   *  the drag ghost is a second instance, so the "tile gone → send the map home" guard fires only when the LAST
   *  real tile goes. */
  let liveTiles = 0;
</script>

<script lang="ts">
  // Video widget (2:1, or square in L/S) — a router sink of the shared feed, ALWAYS crop-to-fill (object-fit: cover;
  // native sink via `data-nv-cover`, WIDGET_OVERHAUL.md D2). Double-click swaps the single map INTO this tile:
  // +page overlays it here, so we publish our on-screen rect and render an empty tile beneath.
  import { t } from 'svelte-i18n';
  import { onMount, onDestroy } from 'svelte';
  import { videoStream, videoState, bindVideoEl, setMapLocation, setWidgetRect, reportMjpegError, reportImgSize, fpsProbe } from '$lib/stores/video';
  import { canvasSink, mjpegSink } from '$lib/controllers/mjpegSink';
  import { nativeSurface, activeNativeSurfaces, MAX_SURFACES } from '$lib/controllers/nativeVideo';
  import { augmentHost } from '$lib/controllers/augmentHost';
  import { doubleTap, mouseDoubleClick } from '$lib/helpers/doubleTap';
  import { isPhone } from '$lib/platform';
  import VideoReconnectOverlay from '$lib/components/video/VideoReconnectOverlay.svelte';

  let {
    width = 300,
    height = 150,
    /** Visual copy only (the phone grid's drag ghost): renders a blank tile, registers no native
     *  surface, binds no stream, publishes no rect — a second live instance fought the real tile
     *  for the map's position and the sink's surface. */
    ghost = false,
  }: { width?: number; height?: number; ghost?: boolean } = $props();

  const mapHere = $derived($videoState.mapLocation === 'widget');

  let cardEl = $state<HTMLDivElement | null>(null);
  let videoEl = $state<HTMLVideoElement | null>(null);
  $effect(() => {
    if (ghost) return;
    bindVideoEl(videoEl, $videoStream);
  });

  // Publish the tile's screen rect so +page can overlay the map on it in `widget` mode.
  function measure() {
    if (!cardEl || ghost) return;
    const r = cardEl.getBoundingClientRect();
    setWidgetRect({ x: r.left, y: r.top, w: r.width, h: r.height });
  }
  // The phone grid MOVES the tile without resizing it (scroll, re-pack transition, drag), so while the map is here
  // track the tile per frame (one rect read; setWidgetRect no-ops when nothing moved) — a mid-motion rect put the
  // map half a tile off.
  $effect(() => {
    if (!mapHere || ghost) return;
    let raf = 0;
    const loop = () => {
      measure();
      raf = requestAnimationFrame(loop);
    };
    loop();
    return () => cancelAnimationFrame(raf);
  });
  // Re-measure when the tile's size changes (dock reflow / UI scale come through the width/height
  // props). MUST NOT read $videoState here — measure() writes it (widgetRect), which would re-trigger
  // this effect and loop. Position-only moves are caught by the ResizeObserver + window resize below.
  $effect(() => {
    void width;
    void height;
    measure();
  });
  onMount(() => {
    if (!ghost) liveTiles++;
    measure();
    let ro: ResizeObserver | undefined;
    if (cardEl && typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver(() => measure());
      ro.observe(cardEl);
    }
    window.addEventListener('resize', measure);
    return () => {
      ro?.disconnect();
      window.removeEventListener('resize', measure);
    };
  });
  onDestroy(() => {
    if (ghost) return; // a visual copy never owned the map or the rect
    liveTiles--;
    if (liveTiles > 0) return; // a successor tile is mounted (page move) — it carries on
    setWidgetRect(null);
    if (mapHere) setMapLocation('main'); // tile gone → don't strand the map
  });

  function swapHere() {
    if ($videoState.status !== 'live' || mapHere) return;
    // Behind the floating window on a one-output sink the docks send the map straight back to the window.
    // Not on a phone: its tile replaces the docked window, and `floating` stays set for the window's return.
    if (!isPhone && MAX_SURFACES === 1 && $videoState.nativeSink && $videoState.floating) return;
    setMapLocation('widget');
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- Deliberately NOT a data-nv-clip target: per-frame clip-path churn on a backdrop-filtered card flickers the
     tile during resizes. While it holds the native video its glass is off and the bezel is ring-only
     (border + box-shadow) — nothing paints behind the hole. -->
<div
  bind:this={cardEl}
  class="widget-card"
  class:nv-armed={$activeNativeSurfaces.has('widget')}
  style="width:{width}px; height:{height}px;"
  ondblclick={mouseDoubleClick(swapHere)}
  use:doubleTap={swapHere}
>
  {#if ghost || mapHere}
    <!-- The map is overlaid here by +page (top-level). Keep an empty sized tile underneath.
         The drag ghost shows the same blank tile — it must not host a surface. -->
    <div class="placeholder map-here"></div>
  {:else if $videoState.status === 'live'}
    <!-- The picture's box: the augmented HUD is drawn into it (controllers/augmentHost). -->
    <div class="picture" use:augmentHost={{ id: 'widget', fit: 'cover' }}>
      {#if $videoState.nativeSink}
        <!-- Native decode sink (hole punch): the video is a hardware layer BELOW the WebView; this
             div is the transparent hole it shows through (the surface router clips the card + map
             behind it). Only one surface at a time can hold the hole — see controllers/nativeVideo. -->
        <div
          class="native-hole"
          class:armed={$activeNativeSurfaces.has('widget')}
          use:nativeSurface={'widget'}
          data-nv-cover
          data-nv-aspect={$videoState.aspect || 16 / 9}
        >
          {#if !$activeNativeSurfaces.has('widget')}<span>{$t('video.sinkElsewhere')}</span>{/if}
        </div>
      {:else if $videoState.mjpegUrl}
        <!-- Native / MJPEG feed (no MediaStream): drawn by the off-thread reader where the WebView
             allows it, otherwise the plain <img> multipart stream. -->
        {#if $canvasSink}
          <canvas use:mjpegSink class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180}></canvas>
        {:else}
          <!-- svelte-ignore a11y_missing_attribute -->
          <img src={$videoState.mjpegUrl} class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180} onload={reportImgSize} onerror={reportMjpegError} />
        {/if}
      {:else}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          bind:this={videoEl}
          use:fpsProbe
          autoplay
          muted
          playsinline
          class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180}
        ></video>
      {/if}
    </div>
  {:else}
    <div class="placeholder">
      {$videoState.status === 'starting' ? $t('video.starting') : $t('video.off')}
    </div>
  {/if}
  <VideoReconnectOverlay />
</div>

<style>
  .widget-card {
    box-sizing: border-box;
    position: relative; /* anchor for the reconnect overlay */
    background: rgba(30, 30, 30, 0.75);
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 8px;
    padding: 3px;
    overflow: hidden;
  }
  .picture {
    position: relative;
    width: 100%;
    height: 100%;
  }
  video,
  img,
  canvas,
  .placeholder {
    width: 100%;
    height: 100%;
    border-radius: 5px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: #000;
    display: block;
    box-sizing: border-box;
  }
  video,
  img,
  canvas {
    object-fit: cover; /* crop to fill the tile, in every size state (D2) */
    /* Own compositing layer: a 60 fps feed then only re-rasters/uploads its own rect instead of
       dirtying the shared content layer's tiles every frame (matters on WebKitGTK/Pi; <video> gets a
       layer anyway, the MJPEG <img> does NOT unless promoted). */
    will-change: transform;
  }
  video.mirror,
  img.mirror,
  canvas.mirror {
    transform: scaleX(-1);
  }
  video.rot180,
  img.rot180,
  canvas.rot180 {
    transform: rotate(180deg);
  }
  video.mirror.rot180,
  img.mirror.rot180,
  canvas.mirror.rot180 {
    transform: scaleY(-1);
  }
  .placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    color: #888;
    font-size: 12px;
  }
  .placeholder.map-here {
    color: #555; /* faint — the map is drawn on top of this tile */
  }
  /* Native-sink hole: transparent while this tile holds the hardware video layer (the frame
     border stays as the bezel), an opaque placeholder while another surface has it. */
  .native-hole {
    width: 100%;
    height: 100%;
    box-sizing: border-box;
    border-radius: 5px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    background: #000;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #888;
    font-size: 12px;
    text-align: center;
  }
  /* A switch between surfaces leaves this one unserved for a few frames — the note is for the lasting state. */
  .native-hole span {
    animation: nv-note-late 0.01s 0.6s both;
  }
  @keyframes nv-note-late {
    from { opacity: 0; }
    to { opacity: 1; }
  }
  .native-hole.armed {
    background: transparent;
    /* Opaque ring in the card's 3 px padding gap — box-shadow paints only OUTSIDE the
       border box, so the hole itself stays transparent. Replaces the card's glass. */
    box-shadow: 0 0 0 3px rgba(30, 30, 30, 0.9);
  }
  /* While this tile holds the native video: no glass — the background would paint behind the
     transparent hole, and clipping it (the old approach) flickered (see markup comment). */
  .widget-card.nv-armed {
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }
</style>
