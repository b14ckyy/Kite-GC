<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Floating video window — the desktop's in-app video sink, modelled on the phone's docked window
  // (Dev-Docs active/PHONE_VIDEO.md §10). Only the BOTTOM-LEFT handle moves it: right mouse and a second
  // finger belong to the map (3D tilt, pinch). Geometry comes from +page (`floatFrameRect`); the swapped-in
  // map composes between the glass frame (z 60) and the corner handles (z 62), so both stay usable.
  import { t } from 'svelte-i18n';
  import {
    videoStream,
    videoState,
    bindVideoEl,
    setMapLocation,
    toggleFloating,
    reportMjpegError,
    reportImgSize,
    fpsProbe,
    FLOAT_MARGIN_PX,
    FLOAT_SNAP_BOTTOM_PX,
    FLOAT_BTN_PX,
    FLOAT_BTN_GAP_PX,
  } from '$lib/stores/video';
  import { canvasSink, mjpegSink } from '$lib/controllers/mjpegSink';
  import { detachVideo } from '$lib/controllers/detachedVideo';
  import { isMobile } from '$lib/platform';
  import { nativeSurface, activeNativeSurfaces, openNativeSurfaces, MAX_SURFACES } from '$lib/controllers/nativeVideo';
  import { doubleTap, mouseDoubleClick } from '$lib/helpers/doubleTap';
  import { startFloatMove, startFloatResize } from '$lib/helpers/floatWindowGestures';
  import VideoReconnectOverlay from '$lib/components/video/VideoReconnectOverlay.svelte';

  let {
    left,
    top,
    width,
    height,
    /** Logical viewport (the zoomed chrome layer's box) — drag clamping + the parked button corner. */
    vw,
    vh,
  }: { left: number; top: number; width: number; height: number; vw: number; vh: number } = $props();

  /** A source is active (Start pressed): the window may show, the toggle button exists. While the
   *  picture is in the DETACHED window there is nothing here to show or park (D6), so the frame and
   *  its toggle button are both gone. */
  const active = $derived($videoState.enabled && !$videoState.undocked);
  /** The map sits in this frame (swapped) — +page renders it top-level, the body is omitted. */
  const mapHere = $derived($videoState.mapLocation === 'floating');
  const live = $derived($videoState.status === 'live');
  /** The unplug button: take the picture into its own window (D3). Native decode sink only (D2) — the DOM
   *  paths render into THIS WebView. Each desktop platform serves it its own way (child window / second AppKit
   *  host / second GStreamer pipeline). */
  const canDetach = $derived(!isMobile && live && $videoState.nativeSink);
  /** The hardware layer is positioned and shown for this window (the router's ack). */
  const armed = $derived($activeNativeSurfaces.has('floating'));
  /** …and the hole is actually cut: on mobile only once the frame stands still. */
  const holeOpen = $derived($openNativeSurfaces.has('floating'));

  /** Where the native hole comes to rest: the frame's box without the slide transform. The
   *  transform is on the frame, the hole div only inherits it; the matrix is in the frame's layout
   *  px, the box in viewport px (--ui-scale). */
  function restRect(el: HTMLElement): DOMRect | null {
    const r = el.getBoundingClientRect();
    if (!frameEl) return r;
    const t = getComputedStyle(frameEl).transform;
    if (!t || t === 'none') return r;
    const m = new DOMMatrix(t);
    const s = frameEl.offsetWidth ? frameEl.getBoundingClientRect().width / frameEl.offsetWidth : 1;
    return new DOMRect(r.left - m.e * s, r.top - m.f * s, r.width, r.height);
  }
  /** Narrow deriveds, not raw store reads in the effect below (those would re-run it on every
   *  video-store patch). Detaching must skip the slide-out — see there. */
  const detached = $derived($videoState.undocked);
  const nativeSink = $derived($videoState.nativeSink);
  const open = $derived($videoState.floating && active);

  // Mounted lags `open` by one slide; un-parking waits one animation frame, or the slide-in would not animate.
  let mounted = $state(false);
  let parked = $state(true);
  let frameEl = $state<HTMLDivElement | null>(null);
  $effect(() => {
    if (open) {
      mounted = true;
      // A hidden WebView defers rAF: a late callback would un-park a window that was closed meanwhile.
      const raf = requestAnimationFrame(() => { parked = false; });
      return () => cancelAnimationFrame(raf);
    } else {
      parked = true;
      if (!mounted) return;
      // Detaching moves the picture, it does not put it away: sliding out here would keep this
      // frame's surface published for the length of the animation, and the sink serves two
      // surfaces — the third (the new window's) would be dropped and its hole would stand empty.
      if (detached || !frameEl) { mounted = false; return; }
      // Mobile, native sink: parked stays mounted off screen (the phone dock's pattern) — the hole just leaves
      // and returns. A DOM video (MJPEG, camera) would keep decoding off screen; the desktop keeps unmounting.
      if (isMobile && active && nativeSink) return;
      const el = frameEl;
      const done = () => { el.removeEventListener('transitionend', done); if (parked) mounted = false; };
      el.addEventListener('transitionend', done);
      // Backstop: no transitionend under a display:none ancestor, or when the frame never left its parked position.
      const timer = setTimeout(done, 450);
      return () => { el.removeEventListener('transitionend', done); clearTimeout(timer); };
    }
  });

  // Toggle button: on the frame's bottom-right while the window is out and snapped, otherwise in
  // the bottom-left screen corner (parked window, or a window moved away from the corner). Its
  // left/top transition is the "swipe" between the two.
  const btnAtFrame = $derived(open && $videoState.floatSnapped);
  const btnLeft = $derived(btnAtFrame ? left + width + FLOAT_BTN_GAP_PX : FLOAT_MARGIN_PX);
  const btnTop = $derived(btnAtFrame ? top + height - FLOAT_BTN_PX : vh - FLOAT_SNAP_BOTTOM_PX - FLOAT_BTN_PX);
  // The button stands for what the window shows when it is out: a map that waits in the video tile comes back
  // to the window where the tile then hides (a sink with one output).
  const mapButton = $derived(
    mapHere || (MAX_SURFACES === 1 && $videoState.nativeSink && !$videoState.floating && $videoState.mapLocation === 'widget'),
  );
  const btnLabel = $derived(
    mapButton
      ? ($videoState.floating ? $t('video.dockMapHide') : $t('video.dockMapShow'))
      : ($videoState.floating ? $t('video.dockHide') : $t('video.dockShow')),
  );

  let videoEl = $state<HTMLVideoElement | null>(null);
  $effect(() => {
    bindVideoEl(videoEl, $videoStream);
  });

  // ── Gestures (helpers/floatWindowGestures — +page's mini-frame corners share both) ──
  const frame = () => ({ left, top, width, height, vw, vh });
  function onMovePointerDown(e: PointerEvent) {
    startFloatMove(e, frame());
  }
  function onGripPointerDown(e: PointerEvent) {
    startFloatResize(e, frame());
  }
</script>

{#if active}
  <button
    class="fw-toggle"
    class:open={$videoState.floating}
    style="left:{btnLeft}px; top:{btnTop}px;"
    onclick={() => toggleFloating()}
    title={btnLabel}
    aria-label={btnLabel}
  >
    {#if mapButton}
      <!-- map -->
      <svg viewBox="2 2 20 20" aria-hidden="true">
        <path d="M3 6.5 9 4l6 2.5 6-2.5v13.5L15 20l-6-2.5L3 20z" />
        <path d="M9 4v13.5M15 6.5V20" />
      </svg>
    {:else}
      <!-- camera -->
      <svg viewBox="2 2 20 20" aria-hidden="true">
        <rect x="3" y="7" width="13" height="10" rx="2" />
        <path d="M16 10.5 21 8v8l-5-2.5" />
      </svg>
    {/if}
  </button>
{/if}

{#if mounted}
  <!-- No z-index on the wrapper → no stacking context; layers compose with the top-level map. -->
  <div
    bind:this={frameEl}
    class="float-win"
    class:parked
    style="left:{left}px; top:{top}px; width:{width}px; height:{height}px;"
  >
    <!-- glass bezel (behind) — the video / map sits in its inner box -->
    <!-- The bezel keeps its border and its drop shadow while the hardware layer is armed, so it is
         a clip target too — that outline was what still crossed the widget's picture. -->
    <div
      class="fw-frame"
      class:nv-active={holeOpen}
      data-nv-clip={armed ? 'floating' : undefined}
    ></div>

    <!-- content: the video (omitted when +page renders the map into this frame; double-click → the map jumps
         here). `data-nv-clip="floating"` while it holds the hardware layer: its opaque bezel sits BEHIND the widget
         tile's transparent hole, so the router cuts it with the holes of the surfaces above, never its own. -->
    {#if !mapHere}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="fw-body"
        class:nv-active={holeOpen}
        data-nv-clip={armed ? 'floating' : undefined}
        ondblclick={mouseDoubleClick(() => setMapLocation('floating'))}
        use:doubleTap={() => setMapLocation('floating')}
      >
        {#if live && $videoState.nativeSink}
          <!-- Native decode sink (hole punch): the video is a hardware layer BELOW the WebView;
               this div is the transparent hole it shows through. See controllers/nativeVideo. -->
          <!-- Mobile: the router gets the rest box (no slide transform) and cuts the hole in one step when the frame
               stands still (the phone dock's pattern, NativeSurfaceSpec); the desktop follows a drag. Frame and body stay
               opaque until `holeOpen`; the placeholder only when the sink really serves another surface. -->
          <div class="native-hole" class:armed={holeOpen} use:nativeSurface={isMobile ? { id: 'floating', rest: restRect } : 'floating'}>
            {#if $activeNativeSurfaces.size > 0 && !armed}<span>{$t('video.sinkElsewhere')}</span>{/if}
          </div>
        {:else if live && $videoState.mjpegUrl}
          <!-- Native / MJPEG feed (no MediaStream): drawn by the off-thread reader where the WebView
               allows it, otherwise the plain <img> multipart stream. -->
          {#if $canvasSink}
            <canvas use:mjpegSink class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180}></canvas>
          {:else}
            <!-- svelte-ignore a11y_missing_attribute -->
            <img src={$videoState.mjpegUrl} class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180} onload={reportImgSize} onerror={reportMjpegError} />
          {/if}
        {:else if live}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video bind:this={videoEl} use:fpsProbe autoplay muted playsinline class:mirror={$videoState.mirror} class:rot180={$videoState.rotate180}></video>
        {:else}
          <div class="fw-ph">
            {#if $videoState.status === 'error'}
              ⚠ {$videoState.error}
            {:else}
              {$t('video.starting')}
            {/if}
          </div>
        {/if}
        {#if canDetach}
          <!-- Hover-only, top-left (D3): the corner the detached window's dock button sits in, so
               the same corner takes the picture out and brings it back. -->
          <button
            class="fw-unplug"
            onpointerdown={(e) => e.stopPropagation()}
            onclick={() => detachVideo()}
            title={$t('video.detach')}
            aria-label={$t('video.detach')}
          >
            <!-- broken chain: two links pulling apart, sparks at the break. Filled, not stroked —
                 a stroked chain loses the link's hole, which is what makes it read as a chain. -->
            <svg viewBox="3.3 3.3 17.4 17.4" aria-hidden="true">
              <path d="M15.69 12.83 19.23 9.29A3.2 3.2 0 0 0 14.71 4.77L11.17 8.31 12.44 9.58 15.98 6.04A1.4 1.4 0 0 1 17.96 8.02L14.42 11.56Z" />
              <path d="M8.31 11.17 4.77 14.71A3.2 3.2 0 0 0 9.29 19.23L12.83 15.69 11.56 14.42 8.02 17.96A1.4 1.4 0 0 1 6.04 15.98L9.58 12.44Z" />
              <path d="M7.91 10.67 5.68 9.11 5.19 10.63Z M8.96 8.96 7.69 6.56 6.56 7.69Z M10.67 7.91 10.63 5.19 9.11 5.68Z" />
            </svg>
          </button>
        {/if}
        <VideoReconnectOverlay />
      </div>
    {/if}

    <!-- Corner handles: the light L inside the picture's top-right resizes, the four-way-arrow square bottom-left
         moves. Video mode only — with the map in the frame, +page draws the same corners above the map. -->
    {#if !mapHere}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="fw-grip" onpointerdown={onGripPointerDown} title={$t('video.resizeWindow')}></div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="fw-move" onpointerdown={onMovePointerDown} title={$t('video.moveWindow')}>
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M12 3v18M3 12h18" />
          <path d="M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3" />
        </svg>
      </div>
    {/if}
  </div>
{/if}

<style>
  /* Toggle: above the widget dock (z 100), swipes between the frame's side and the screen corner. */
  .fw-toggle {
    position: absolute;
    z-index: 110;
    box-sizing: border-box;
    width: 38px;
    height: 38px;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    background: rgba(46, 46, 46, 0.9);
    border: 2px solid rgba(55, 168, 219, 0.5);
    border-radius: 6px;
    color: #37a8db;
    cursor: pointer;
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
    transition: left 0.3s ease, top 0.3s ease, background 0.2s, border-color 0.2s;
    pointer-events: auto;
  }
  .fw-toggle.open {
    background: var(--btn-active-bg);
    border-color: #37a8db;
  }
  /* The drawing fills 75 % of the button, as on the map's corner controls: the viewBoxes are cropped
     to it (app.html, --map-btn-icon). */
  .fw-toggle svg {
    flex: none;
    width: var(--map-btn-icon, 28.5px);
    height: var(--map-btn-icon, 28.5px);
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
  }

  .float-win {
    position: absolute;
    /* No z-index on purpose (see script header). */
    pointer-events: none; /* layers opt back in individually */
    transform: translateX(0);
    transition: transform 0.3s ease;
    will-change: transform; /* its own layer at rest too — no promotion when the slide starts */
  }
  /* Parked: past the screen's left edge. */
  .float-win.parked {
    transform: translateX(-100vw);
  }
  /* Glass bezel — the video widget's card: 1 px border + 3 px padding = the 4 px FLOAT_BEZEL_PX
     inner offset the body and the swapped-in map use. */
  .fw-frame {
    position: absolute;
    inset: 0;
    z-index: 60;
    pointer-events: none;
    box-sizing: border-box;
    background: rgba(30, 30, 30, 0.75);
    backdrop-filter: var(--glass-blur, blur(6px));
    -webkit-backdrop-filter: var(--glass-blur, blur(6px));
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 8px;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.4);
  }
  .fw-body {
    position: absolute;
    inset: 4px;
    z-index: 61;
    pointer-events: auto;
    box-sizing: border-box;
    background: #000;
    overflow: hidden;
    border-radius: 5px;
    border: 1px solid rgba(255, 255, 255, 0.12);
    touch-action: none; /* nothing to scroll or pan on the picture */
  }
  /* Native-sink hole: the glass stops painting (the native layer shows through transparent DOM); the bezel is an
     opaque ring OUTSIDE the body — a box-shadow on the body, since its overflow:hidden would clip a child's shadow
     (same trick as VideoWidget). */
  .fw-frame.nv-active {
    background: transparent;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }
  .fw-body.nv-active {
    background: transparent;
    box-shadow: 0 0 0 4px rgba(30, 30, 30, 0.9);
    /* The body's 1 px border is translucent white — over the clipped (transparent) backdrop it read
       as a hairline gap around the picture. Opaque here: white 0.12 over the ring's grey. */
    border-color: #393939;
  }
  .native-hole {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #888;
    font-size: 12px;
    text-align: center;
    background: #000;
    /* Matches the body's rounding — the surface router reads this radius and cuts the
       hole with rounded corners, so the map behind caps the native layer's square edges. */
    border-radius: 5px;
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
  }
  .fw-body video,
  .fw-body img,
  .fw-body canvas {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    /* Own compositing layer — see VideoWidget: keeps the 60 fps MJPEG <img> from dirtying shared
       layer tiles every frame on WebKitGTK. */
    will-change: transform;
  }
  .fw-body video.mirror,
  .fw-body img.mirror,
  .fw-body canvas.mirror {
    transform: scaleX(-1);
  }
  .fw-body video.rot180,
  .fw-body img.rot180,
  .fw-body canvas.rot180 {
    transform: rotate(180deg);
  }
  .fw-body video.mirror.rot180,
  .fw-body img.mirror.rot180,
  .fw-body canvas.mirror.rot180 {
    transform: scaleY(-1);
  }
  /* Unplug: invisible until the pointer is over the frame, then a small overlay button in the
     picture's top-left corner. */
  .fw-unplug {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 2;
    box-sizing: border-box;
    width: 32px;
    height: 32px;
    /* Tight padding, and the glyph's viewBox is cropped to its own bounds — the chain must stay readable at
       this size. */
    padding: 4px;
    background: rgba(46, 46, 46, 0.82);
    border: 1px solid rgba(55, 168, 219, 0.5);
    border-radius: 6px;
    color: #37a8db;
    cursor: pointer;
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.15s ease, background 0.2s;
  }
  .fw-body:hover .fw-unplug {
    opacity: 1;
    pointer-events: auto;
  }
  .fw-unplug:hover {
    background: var(--btn-active-bg);
  }
  .fw-unplug svg {
    width: 100%;
    height: 100%;
    fill: currentColor;
    stroke: none;
  }

  .fw-ph {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #888;
    font-size: 12px;
    text-align: center;
    padding: 0 10px;
  }

  /* Resize corner — a translucent light L INSIDE the picture (the same corner the detached window shows),
     marking the corner without hiding the picture. 7 px = the bezel's 4 px + the 3 px inset; the box is the
     hit area. */
  .fw-grip {
    position: absolute;
    top: 7px;
    right: 7px;
    width: 26px;
    height: 26px;
    z-index: 62;
    pointer-events: auto;
    box-sizing: border-box;
    background: transparent;
    border-top: 4px solid rgba(190, 190, 190, 0.4);
    border-right: 4px solid rgba(190, 190, 190, 0.4);
    border-top-right-radius: 8px;
    cursor: nesw-resize;
    touch-action: none;
  }
  .fw-grip:hover {
    border-color: rgba(190, 190, 190, 0.6);
  }
  /* Move handle — the resize corner's colour and weight as a rounded square in the bottom-left
     corner, a four-way arrow filling it; the only thing that moves the window (see the header). */
  .fw-move {
    position: absolute;
    bottom: 7px;
    left: 7px;
    width: 26px;
    height: 26px;
    z-index: 62;
    pointer-events: auto;
    box-sizing: border-box;
    padding: 1px;
    background: transparent;
    border: 4px solid rgba(190, 190, 190, 0.4);
    border-radius: 8px;
    color: rgba(190, 190, 190, 0.4);
    cursor: grab;
    touch-action: none;
  }
  .fw-move:hover {
    border-color: rgba(190, 190, 190, 0.6);
    color: rgba(190, 190, 190, 0.6);
  }
  .fw-move:active {
    cursor: grabbing;
  }
  .fw-move svg {
    display: block;
    width: 100%;
    height: 100%;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
