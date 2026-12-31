<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // The vehicle model in a globe-less Cesium scene (no imagery, no network) as a chase view: nose always away from
  // the camera, only roll and pitch move it. Rendered on change only; `onfail(reason)` hands over to the 2D view.
  import { onDestroy, onMount, untrack } from 'svelte';
  import * as Cesium from 'cesium';
  import { modelUriForPlatform } from '$lib/helpers/uavModels';
  import { modelKeyLightShader, uavOrientation } from '$lib/helpers/uavPose3d';

  let { platformType, roll, pitch, onfail }: {
    platformType: number;
    roll: number;
    pitch: number;
    onfail: (reason: string) => void;
  } = $props();

  const ANCHOR = Cesium.Cartesian3.fromDegrees(0, 0, 0);
  /** Camera distance (m): the ~1 m radius models fill most of a square view at the 60° field of view. */
  const RANGE = 2.0;
  /** Behind and slightly above the tail (the camera looks north at a north-pointing model). */
  const CAMERA_PITCH = Cesium.Math.toRadians(-12);
  /** Frames to keep rendering while a model loads (requestRenderMode draws nothing on its own). */
  const LOAD_FRAMES = 600;

  let host: HTMLDivElement;
  let widget: Cesium.CesiumWidget | null = null;
  let model: Cesium.Model | null = null;
  let loadToken = 0;
  let raf = 0;
  const shader = modelKeyLightShader();

  function matrix(r: number, p: number): Cesium.Matrix4 {
    const q = uavOrientation(ANCHOR, 0, p, r);
    return Cesium.Matrix4.fromTranslationQuaternionRotationScale(ANCHOR, q, new Cesium.Cartesian3(1, 1, 1));
  }

  function alive(): boolean {
    return widget !== null && !widget.isDestroyed();
  }

  function renderUntilReady(m: Cesium.Model, frames: number): void {
    cancelAnimationFrame(raf);
    if (!alive() || frames <= 0) return;
    widget!.scene.requestRender();
    if (!m.ready) raf = requestAnimationFrame(() => renderUntilReady(m, frames - 1));
  }

  async function load(uri: string): Promise<void> {
    const token = ++loadToken;
    try {
      const m = await Cesium.Model.fromGltfAsync({ url: uri, modelMatrix: matrix(roll, pitch), customShader: shader });
      if (token !== loadToken || !alive()) {
        m.destroy();
        return;
      }
      if (model) widget!.scene.primitives.remove(model);
      widget!.scene.primitives.add(m);
      model = m;
      renderUntilReady(m, LOAD_FRAMES);
    } catch (e) {
      if (token === loadToken) onfail(`model ${uri} did not load: ${String(e)}`);
    }
  }

  onMount(() => {
    const { width, height } = host.getBoundingClientRect();
    if (width < 1 || height < 1) {
      onfail(`container has no size (${width}×${height})`);
      return;
    }
    try {
      widget = new Cesium.CesiumWidget(host, {
        globe: false,
        skyBox: false,
        skyAtmosphere: false,
        baseLayer: false,
        creditContainer: document.createElement('div'),
        requestRenderMode: true,
        maximumRenderTimeChange: Infinity,
        scene3DOnly: true,
        // Same as the 3D map: no MSAA (driver trouble), FXAA instead.
        msaaSamples: 1,
        useBrowserRecommendedResolution: false,
        // The error goes to `renderError` (→ 2D view) instead of Cesium's own panel.
        showRenderLoopErrors: false,
      });
    } catch (e) {
      widget = null;
      onfail(`CesiumWidget construction failed: ${String(e)}`);
      return;
    }
    const scene = widget.scene;
    scene.backgroundColor = Cesium.Color.fromCssColorString('#262626');
    scene.postProcessStages.fxaa.enabled = true;
    scene.screenSpaceCameraController.enableInputs = false;
    scene.camera.lookAt(ANCHOR, new Cesium.HeadingPitchRange(0, CAMERA_PITCH, RANGE));
    scene.renderError.addEventListener((_s: Cesium.Scene, err: unknown) => onfail(`render error: ${String(err)}`));
  });

  $effect(() => {
    const uri = modelUriForPlatform(platformType);
    untrack(() => {
      if (alive()) void load(uri);
    });
  });

  $effect(() => {
    const m = matrix(roll, pitch);
    untrack(() => {
      if (!model || !alive()) return;
      model.modelMatrix = m;
      widget!.scene.requestRender();
    });
  });

  onDestroy(() => {
    loadToken++;
    cancelAnimationFrame(raf);
    if (alive()) widget!.destroy();
    widget = null;
    model = null;
  });
</script>

<div class="sm3" bind:this={host}></div>

<style>
  .sm3 {
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: 4px;
  }
  .sm3 :global(.cesium-widget),
  .sm3 :global(canvas) {
    width: 100%;
    height: 100%;
  }
</style>
