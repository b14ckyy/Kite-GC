<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2027 Marc Hoffmann (b14ckyy)
-->
<!-- Augmented HUD: a transparent Cesium view through the aircraft camera over the video; its invisible terrain
     still hides what lies behind a hill (Dev-Docs active/VIDEO_AUGMENTED.md). One instance: it moves its root into
     the active host (controllers/augmentHost), and the canvas keeps its WebGL context on the move. -->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { invoke } from '@tauri-apps/api/core';
  import * as Cesium from 'cesium';
  import 'cesium/Build/Cesium/Widgets/widgets.css';
  import FpvHud from '$lib/components/FpvHud.svelte';
  import { telemetry, type TelemetryData } from '$lib/stores/telemetry';
  import { liveTrueMsl, liveGroundShift } from '$lib/stores/liveHeight';
  import { homePosition, type HomePosition } from '$lib/stores/home';
  import { mission, ALT_MODE_AMSL, ALT_MODE_AGL, type Waypoint } from '$lib/stores/mission';
  import { arduMission, MAV_FRAME_GLOBAL, MAV_FRAME_GLOBAL_TERRAIN_ALT, type ArduWaypoint } from '$lib/stores/missionArdupilot';
  import { autopilotSystem, type AutopilotSystem } from '$lib/stores/autopilotSystem';
  import { settings } from '$lib/stores/settings';
  import { videoAugment, augmentAlign, augmentProfile } from '$lib/stores/videoAugment';
  import { watchMapProvider } from '$lib/stores/customMaps';
  import type { MapProvider } from '$lib/config/mapProviders';
  import { cmdHasLocation } from '$lib/helpers/arduCommandCatalog';
  import { buildDisplayNumbers, findMissionEndIndex, isFlightPathWp } from '$lib/helpers/missionGeometry';
  import { isValidGpsCoordinate } from '$lib/helpers/telemetry';
  import { uavOrientation } from '$lib/helpers/uavPose3d';
  import { fillTileTemplate } from '$lib/helpers/tileTemplate';
  import { createPoseSmoother } from '$lib/helpers/poseSmoother';
  import { createPerspectiveMission, type PerspectiveMission, type PerspectiveWaypoint } from '$lib/helpers/perspectiveMission3d';
  import { requestFrame, cancelFrame } from '$lib/helpers/frameLimiter';
  import { activeAugmentHost, type AugmentFit, type AugmentHost } from '$lib/controllers/augmentHost';
  import { loadTileBytes } from '$lib/cache/tileLoader';
  import { flightPathVector } from '$lib/utils/flightPath';
  import { convertSpeed, convertAltitude, speedDigits } from '$lib/utils/units';

  /** Stream aspect (w/h): the layer is fitted into the host box like the picture, with the host's fit. */
  let { aspect = 16 / 9 }: { aspect?: number } = $props();

  const profile = $derived($augmentProfile);
  const alignMode = $derived($augmentAlign);
  const showWaypoints = $derived($videoAugment.waypoints);
  const showHud = $derived($videoAugment.fpvHud);
  const speedUnit = $derived($settings.interface?.speedUnit ?? 'kmh');
  const altUnit = $derived($settings.interface?.altitudeUnit ?? 'm');

  let boxW = $state(0);
  let boxH = $state(0);
  let fit = $state<AugmentFit>('contain');
  let container = $state<HTMLDivElement | null>(null);
  let root = $state<HTMLDivElement | null>(null);
  /** Where the root waits while no host shows the picture: display:none, so Cesium stops drawing. */
  let park = $state<HTMLDivElement | null>(null);
  let layerShown = $state(false);

  const layer = $derived.by(() => {
    if (boxW <= 0 || boxH <= 0) return null;
    const a = aspect > 0 ? aspect : 16 / 9;
    const w = fit === 'cover' ? Math.max(boxW, boxH * a) : Math.min(boxW, boxH * a);
    const h = w / a;
    return { left: (boxW - w) / 2, top: (boxH - h) / 2, w, h };
  });
  const layerStyle = $derived(layer ? `left:${layer.left}px;top:${layer.top}px;width:${layer.w}px;height:${layer.h}px;` : 'inset:0;');

  // The camera's own attitude: the HUD ladder is conformal to the picture, not to the airframe.
  let hud = $state({ heading: 0, pitch: 0, roll: 0, altM: 0, speedMs: 0, speedIsAir: false, fpmGamma: 0, fpmCrab: 0, fpmShown: false });

  let viewer: Cesium.Viewer | null = null;
  let imagery: Cesium.ImageryLayer | null = null;
  let provider: MapProvider | null = null;
  let missionLayer: PerspectiveMission | null = null;
  let homeEntity: Cesium.Entity | null = null;
  let rebuildFrame = 0;
  let lastTelem: TelemetryData | null = null;
  let terrainReady = false;
  let geoidN = 0;
  let geoidAsked = false;
  let shiftDrawn = 0;
  /** Ellipsoid ground height under terrain-relative waypoints; null = no sample. */
  const groundAt = new Map<string, number | null>();
  const groundAsked = new Set<string>();
  const groundKey = (lat: number, lon: number) => `${lat.toFixed(7)},${lon.toFixed(7)}`;

  /** Base imagery as Map3D's createCachedImageryProvider loads it, without its cache, placeholder /
   *  custom-level checks and detail tile width. */
  function imageryProvider(p: MapProvider): Cesium.UrlTemplateImageryProvider {
    const url = p.url.replace('{r}', '');
    const subdomains = url.includes('{s}') ? ['a', 'b', 'c'] : [];
    const px = p.custom?.tileSize ?? p.tileSize ?? 256;
    const ip = new Cesium.UrlTemplateImageryProvider({
      url,
      subdomains: subdomains.length ? subdomains : undefined,
      maximumLevel: p.cesiumMaxZoom ?? p.maxZoom,
      tileWidth: px,
      tileHeight: px,
    });
    (ip as unknown as { requestImage: (x: number, y: number, level: number) => Promise<HTMLImageElement> }).requestImage =
      async (x, y, level) => decodeTile(await loadTileBytes(fillTileTemplate(url, level, x, y, subdomains), p.url));
    ip.errorEvent.addEventListener(() => {});
    return ip;
  }

  function decodeTile(buf: ArrayBuffer): Promise<HTMLImageElement> {
    return new Promise((resolve, reject) => {
      const src = URL.createObjectURL(new Blob([buf]));
      const img = new Image();
      img.onload = () => { URL.revokeObjectURL(src); resolve(img); };
      img.onerror = () => { URL.revokeObjectURL(src); reject(new Error('tile decode failed')); };
      img.src = src;
    });
  }

  function applyImagery() {
    const v = viewer;
    if (!v) return;
    if (imagery) { v.imageryLayers.remove(imagery, true); imagery = null; }
    if (alignMode && provider) imagery = v.imageryLayers.addImageryProvider(imageryProvider(provider));
    v.scene.requestRender();
  }

  // Cesium's fov spans the wider canvas side: horizontal for landscape, vertical for portrait.
  function applyFov(v: Cesium.Viewer) {
    const f = v.camera.frustum;
    if (!(f instanceof Cesium.PerspectiveFrustum) || !layer) return;
    const a = layer.w / layer.h;
    const h = Cesium.Math.toRadians(profile.fov);
    f.fov = a >= 1 ? h : 2 * Math.atan(Math.tan(h / 2) / a);
  }

  const scratchM = new Cesium.Matrix3();
  const scratchMount = new Cesium.Matrix3();
  const scratchR = new Cesium.Matrix3();
  const scratchEnu = new Cesium.Matrix4();
  const scratch4 = new Cesium.Cartesian4();
  const ORIGIN = Cesium.Cartesian3.fromDegrees(0, 0, 0);

  // Body frame of uavOrientation: x = nose, y = left, z = up. Mount = yaw (+ right), pitch (+ up), roll
  // (+ right side down), applied intrinsically in that order.
  function mountMatrix(): Cesium.Matrix3 {
    const rz = Cesium.Matrix3.fromRotationZ(Cesium.Math.toRadians(-profile.yaw));
    const ry = Cesium.Matrix3.fromRotationY(Cesium.Math.toRadians(-profile.pitch));
    const rx = Cesium.Matrix3.fromRotationX(Cesium.Math.toRadians(profile.roll));
    Cesium.Matrix3.multiply(rz, ry, scratchMount);
    return Cesium.Matrix3.multiply(scratchMount, rx, scratchMount);
  }

  function cameraRotation(body3: Cesium.Quaternion): Cesium.Matrix3 {
    const body = Cesium.Matrix3.fromQuaternion(body3, scratchM);
    return Cesium.Matrix3.multiply(body, mountMatrix(), scratchR);
  }

  function updateHud(t: TelemetryData, pos: Cesium.Cartesian3, rot: Cesium.Matrix3) {
    const enu = Cesium.Transforms.eastNorthUpToFixedFrame(pos, undefined, scratchEnu);
    const axis = (col: number) => Cesium.Cartesian3.fromCartesian4(Cesium.Matrix4.getColumn(enu, col, scratch4));
    const e = axis(0), n = axis(1), u = axis(2);
    const nose = Cesium.Matrix3.getColumn(rot, 0, new Cesium.Cartesian3());
    const left = Cesium.Matrix3.getColumn(rot, 1, new Cesium.Cartesian3());
    const up = Cesium.Matrix3.getColumn(rot, 2, new Cesium.Cartesian3());
    const D = Cesium.Cartesian3.dot;
    const deg = Cesium.Math.toDegrees;
    const camHeading = deg(Math.atan2(D(nose, e), D(nose, n)));
    const fv = flightPathVector(t.groundSpeed, t.vario, t.course, camHeading);
    const speedIsAir = t.airspeed > 0;
    hud = {
      heading: t.yaw,
      // FpvHud takes the telemetry sign: + = nose down.
      pitch: -deg(Math.asin(Math.max(-1, Math.min(1, D(nose, u))))),
      roll: deg(Math.atan2(D(left, u), D(up, u))),
      altM: t.altitude,
      speedMs: speedIsAir ? t.airspeed : t.groundSpeed,
      speedIsAir,
      fpmGamma: fv.gamma,
      fpmCrab: fv.crab,
      fpmShown: fv.shown,
    };
  }

  // Camera, HUD and the mission's sizes all follow the displayed (smoothed) pose.
  function showPose(pos: Cesium.Cartesian3, body: Cesium.Quaternion, fix: boolean) {
    const v = viewer, t = lastTelem;
    // Parked (no surface shows the picture): nothing is drawn, so nothing is computed either.
    if (!v || v.isDestroyed() || !t || !hosted) return;
    const rot = cameraRotation(body);
    if (showHud) updateHud(t, pos, rot);
    // Without a fix there is no camera position: nothing placed in the world may stay in the picture.
    v.scene.primitives.show = fix;
    if (fix) {
      const direction = Cesium.Matrix3.getColumn(rot, 0, new Cesium.Cartesian3());
      const up = Cesium.Matrix3.getColumn(rot, 2, new Cesium.Cartesian3());
      v.camera.setView({ destination: pos, orientation: { direction, up } });
      missionLayer?.update(v.camera);
    }
    v.scene.requestRender();
  }

  const smoother = createPoseSmoother((pos, body) => showPose(pos, body, true));

  function pushSample() {
    const v = viewer, t = lastTelem;
    if (!v || v.isDestroyed() || !t) return;
    if (!(t.fixType >= 2 && isValidGpsCoordinate(t.lat, t.lon))) {
      smoother.reset();
      showPose(ORIGIN, uavOrientation(ORIGIN, t.yaw, t.pitch, t.roll), false);
      return;
    }
    let h = (liveTrueMsl(t) ?? t.altMsl) + geoidN;
    // Below the loaded tile mesh the whole view is underground.
    const ground = v.scene.globe.getHeight(Cesium.Cartographic.fromDegrees(t.lon, t.lat));
    if (ground !== undefined) h = Math.max(h, ground + 1);
    const pos = Cesium.Cartesian3.fromDegrees(t.lon, t.lat, h);
    smoother.push(t.lat, t.lon, h, uavOrientation(pos, t.yaw, t.pitch, t.roll));
  }

  // Drawn at once: the render loop would first show the old buffer stretched over a moved or resized layer.
  function applyCamera() {
    const v = viewer;
    if (!v || v.isDestroyed()) return;
    v.resize();
    applyFov(v);
    pushSample();
    smoother.refresh();
    v.scene.requestRender();
    v.render();
  }

  function marker(v: Cesium.Viewer, position: Cesium.Cartesian3, text: string, color: Cesium.Color): Cesium.Entity {
    return v.entities.add({
      position,
      point: { pixelSize: 9, color, outlineColor: Cesium.Color.BLACK, outlineWidth: 2 },
      label: {
        text,
        font: '600 14px "Segoe UI", sans-serif',
        fillColor: Cesium.Color.WHITE,
        outlineColor: Cesium.Color.BLACK,
        outlineWidth: 3,
        style: Cesium.LabelStyle.FILL_AND_OUTLINE,
        verticalOrigin: Cesium.VerticalOrigin.BOTTOM,
        pixelOffset: new Cesium.Cartesian2(0, -10),
      },
    });
  }

  /** `msl`: AMSL or home-relative on the aircraft's level; `agl`: height above the ground, when terrain-relative. */
  type Pt = { lat: number; lon: number; msl: number | null; agl: number | null; num: number };

  // Heights are MSL on the aircraft's level: the home GPS MSL carries the live ground correction like the aircraft.
  function inavPoints(wps: Waypoint[], homeMsl: number | null): Pt[] {
    const out: Pt[] = [];
    const nums = buildDisplayNumbers(wps);
    const end = findMissionEndIndex(wps);
    for (let i = 0; i < wps.length; i++) {
      if (end >= 0 && i > end) break;
      const wp = wps[i];
      if (!isFlightPathWp(wp.action) || (wp.lat === 0 && wp.lon === 0)) continue;
      const mode = wp.alt_mode ?? ((wp.p3 & 1) ? ALT_MODE_AMSL : 0);
      const m = wp.altitude / 100; // cm
      const msl = mode === ALT_MODE_AMSL ? m : homeMsl == null ? null : homeMsl + m;
      out.push({ lat: wp.lat / 1e7, lon: wp.lon / 1e7, msl, agl: mode === ALT_MODE_AGL ? m : null, num: nums.get(i) ?? wp.number });
    }
    return out;
  }

  function arduPoints(wps: ArduWaypoint[], homeMsl: number | null): Pt[] {
    const out: Pt[] = [];
    wps.forEach((wp, i) => {
      if (!cmdHasLocation(wp.command) || (wp.lat === 0 && wp.lon === 0)) return;
      const amsl = wp.frame === MAV_FRAME_GLOBAL && !wp.agl;
      const terrain = wp.agl || wp.frame === MAV_FRAME_GLOBAL_TERRAIN_ALT;
      const msl = amsl ? wp.alt : homeMsl == null ? null : homeMsl + wp.alt;
      out.push({ lat: wp.lat / 1e7, lon: wp.lon / 1e7, msl, agl: terrain ? wp.alt : null, num: i + 1 });
    });
    return out;
  }

  // Cesium terrain is an ellipsoid height already: ground + AGL needs no geoid term. Until it arrives, home-relative.
  function sampleGround(pts: Pt[]) {
    const v = viewer;
    if (!v || !terrainReady) return;
    const todo = pts.filter((p) => {
      const k = groundKey(p.lat, p.lon);
      return p.agl != null && !groundAt.has(k) && !groundAsked.has(k);
    });
    if (!todo.length) return;
    const keys = todo.map((p) => groundKey(p.lat, p.lon));
    keys.forEach((k) => groundAsked.add(k));
    Cesium.sampleTerrainMostDetailed(v.terrainProvider, todo.map((p) => Cesium.Cartographic.fromDegrees(p.lon, p.lat)))
      .then((res) => {
        res.forEach((c, i) => groundAt.set(keys[i], Number.isFinite(c.height) ? c.height : null));
        if (v === viewer && !v.isDestroyed()) scheduleRebuild();
      })
      .catch((e) => {
        console.warn('[VideoAugment] waypoint ground sample failed', e);
      })
      .finally(() => keys.forEach((k) => groundAsked.delete(k)));
  }

  // Store subscriptions, terrain and geoid all ask at mount: one rebuild per frame.
  function scheduleRebuild() {
    if (!rebuildFrame) rebuildFrame = requestFrame(() => { rebuildFrame = 0; rebuildContent(); });
  }

  function rebuildContent() {
    const v = viewer;
    if (!v || v.isDestroyed()) return;
    shiftDrawn = liveGroundShift();
    const home: HomePosition = get(homePosition);
    const homeMsl = home.set ? home.alt + shiftDrawn : null;
    if (homeMsl != null) {
      const pos = Cesium.Cartesian3.fromDegrees(home.lon, home.lat, homeMsl + geoidN);
      if (homeEntity) homeEntity.position = new Cesium.ConstantPositionProperty(pos);
      else homeEntity = marker(v, pos, 'H', Cesium.Color.LIME);
    }
    if (homeEntity) homeEntity.show = homeMsl != null;
    if (!showWaypoints) {
      missionLayer?.set([]);
      v.scene.requestRender();
      return;
    }
    const sys: AutopilotSystem = get(autopilotSystem);
    const pts = sys === 'inav' ? inavPoints(get(mission).waypoints, homeMsl) : arduPoints(get(arduMission), homeMsl);
    sampleGround(pts);
    const drawn: PerspectiveWaypoint[] = [];
    for (const p of pts) {
      const ground = p.agl != null ? groundAt.get(groundKey(p.lat, p.lon)) : undefined;
      const ell = ground != null ? ground + p.agl! : p.msl != null ? p.msl + geoidN : null;
      if (ell != null) drawn.push({ position: Cesium.Cartesian3.fromDegrees(p.lon, p.lat, ell), num: p.num });
    }
    missionLayer?.set(drawn);
    v.scene.requestRender();
  }

  // Map3D's geoid: N = Cesium terrain (ellipsoid) − Copernicus ground (MSL) at the aircraft, once per mount.
  // A failed sample is asked again after a pause: with N = 0 everything sinks into the terrain.
  let geoidRetryAt = 0;
  const geoidFailed = () => { geoidAsked = false; geoidRetryAt = performance.now() + 5000; };
  async function ensureGeoid(lat: number, lon: number) {
    const v = viewer;
    if (!v || geoidAsked || !terrainReady || performance.now() < geoidRetryAt) return;
    geoidAsked = true;
    try {
      const [s] = await Cesium.sampleTerrainMostDetailed(v.terrainProvider, [Cesium.Cartographic.fromDegrees(lon, lat)]);
      const cop = await invoke<number | null>('terrain_elevation', { lat, lon });
      if (v !== viewer || v.isDestroyed()) return;
      if (s?.height == null || cop == null) { console.info('[VideoAugment] geoid: no sample, N = 0'); geoidFailed(); return; }
      geoidN = s.height - cop;
      console.info(`[VideoAugment] geoid N = ${geoidN.toFixed(1)} m`);
      // In the same frame as the camera: N lifts both, and the camera draws at once.
      rebuildContent();
      applyCamera();
    } catch (e) {
      console.warn('[VideoAugment] geoid sample failed', e);
      if (v === viewer) geoidFailed();
    }
  }

  // Runs inside the host surface's action effect: nothing read here may become its dependency.
  let hosted = false;
  function attach(h: AugmentHost | null) {
    untrack(() => {
      hosted = !!h;
      const el = root;
      const parent = h?.el ?? park;
      if (!el || !parent) return;
      if (el.parentElement !== parent) parent.appendChild(el);
      if (h) fit = h.fit;
    });
  }

  onMount(() => {
    const el = root;
    if (!container || !el) return;
    // Before the viewer: it is built at the host's size when a host is registered already.
    const unsubHost = activeAugmentHost.subscribe(attach);
    const token = get(settings).cesiumIonToken || '';
    let terrain: Cesium.Terrain | undefined;
    if (token) {
      Cesium.Ion.defaultAccessToken = token;
      terrain = Cesium.Terrain.fromWorldTerrain();
    } else {
      console.info('[VideoAugment] no Ion token: ellipsoid, no terrain occlusion');
    }
    const creditDiv = document.createElement('div');
    creditDiv.style.display = 'none';
    container.appendChild(creditDiv);
    let v: Cesium.Viewer;
    try {
      v = new Cesium.Viewer(container, {
        animation: false, timeline: false, homeButton: false, sceneModePicker: false, baseLayerPicker: false,
        navigationHelpButton: false, geocoder: false, fullscreenButton: false, infoBox: false,
        selectionIndicator: false, creditContainer: creditDiv,
        baseLayer: false,
        showRenderLoopErrors: false,
        skyBox: false,
        skyAtmosphere: false,
        terrain,
        contextOptions: { webgl: { alpha: true } },
        requestRenderMode: true,
        maximumRenderTimeChange: Infinity,
        msaaSamples: 1,
        useBrowserRecommendedResolution: false,
        scene3DOnly: true,
        // Cesium's OIT composite writes alpha 0 where a translucent fragment is fully opaque over the clear
        // background: on the see-through canvas that part vanishes.
        orderIndependentTranslucency: false,
      });
    } catch (e) {
      console.warn('[VideoAugment] viewer construction failed', e);
      return () => { unsubHost(); el.remove(); };
    }
    viewer = v;
    const scene = v.scene;
    scene.backgroundColor = Cesium.Color.TRANSPARENT;
    if (scene.sun) scene.sun.show = false;
    if (scene.moon) scene.moon.show = false;
    scene.fog.enabled = false;
    scene.globe.show = true;
    scene.globe.showGroundAtmosphere = false;
    scene.globe.baseColor = new Cesium.Color(0, 0, 0, 0);
    // Default black: with the camera below the loaded terrain (geoid or tiles not in yet) the globe's far back
    // faces paint opaque black over the picture.
    scene.globe.undergroundColor = Cesium.Color.TRANSPARENT;
    scene.globe.translucency.enabled = false;
    scene.globe.depthTestAgainstTerrain = true;
    scene.screenSpaceCameraController.enableInputs = false;
    missionLayer = createPerspectiveMission(v);
    // A stopped canvas keeps its last frame over the video.
    let renderFailed = false;
    scene.renderError.addEventListener((_s: unknown, e: unknown) => {
      console.warn('[VideoAugment] render error', e);
      renderFailed = true;
      layerShown = false;
    });
    // Hidden until a frame with the transparent setup has been drawn; Cesium raises postRender after a failed
    // frame too.
    const unreveal = scene.postRender.addEventListener(() => {
      unreveal();
      if (v === viewer && !renderFailed) layerShown = true;
    });

    terrain?.readyEvent.addEventListener(() => {
      if (v !== viewer) return;
      terrainReady = true;
      if (lastTelem && lastTelem.fixType >= 2 && isValidGpsCoordinate(lastTelem.lat, lastTelem.lon)) void ensureGeoid(lastTelem.lat, lastTelem.lon);
      scheduleRebuild();
    });
    terrain?.errorEvent.addEventListener(() => {
      if (v !== viewer || v.isDestroyed()) return;
      console.warn('[VideoAugment] world terrain failed: ellipsoid, no terrain occlusion');
      if (!scene.terrainProvider) scene.terrainProvider = new Cesium.EllipsoidTerrainProvider();
      scene.requestRender();
    });

    const unsubProvider = watchMapProvider((p) => { provider = p; if (alignMode) applyImagery(); });
    const unsubTelem = telemetry.subscribe((t) => {
      lastTelem = t;
      if (t.fixType >= 2 && isValidGpsCoordinate(t.lat, t.lon)) void ensureGeoid(t.lat, t.lon);
      if (Math.abs(liveGroundShift() - shiftDrawn) > 0.75) scheduleRebuild();
      pushSample();
    });
    const unsubHome = homePosition.subscribe(() => scheduleRebuild());
    const unsubMission = mission.subscribe(() => scheduleRebuild());
    const unsubArdu = arduMission.subscribe(() => scheduleRebuild());
    const unsubSystem = autopilotSystem.subscribe(() => scheduleRebuild());

    return () => {
      unsubHost(); unsubProvider(); unsubTelem(); unsubHome(); unsubMission(); unsubArdu(); unsubSystem();
      // Svelte removes the park, not the root that moved out of it.
      el.remove();
      if (rebuildFrame) cancelFrame(rebuildFrame);
      rebuildFrame = 0;
      smoother.reset();
      missionLayer?.destroy();
      missionLayer = null;
      homeEntity = null;
      viewer = null;
      imagery = null;
      const canvas = v.canvas;
      if (!v.isDestroyed()) v.destroy();
      // Cesium does not release the context; a remount per video reconnect would pile them up.
      (canvas.getContext('webgl2') ?? canvas.getContext('webgl'))?.getExtension('WEBGL_lose_context')?.loseContext();
    };
  });

  $effect(() => {
    void profile; void layer; void showHud;
    untrack(() => applyCamera());
  });

  $effect(() => {
    void alignMode;
    untrack(() => applyImagery());
  });

  $effect(() => {
    void showWaypoints;
    untrack(() => scheduleRebuild());
  });
</script>

<div class="ar-park" bind:this={park}>
  <div class="ar-root" bind:this={root} bind:clientWidth={boxW} bind:clientHeight={boxH}>
    <div class="ar-layer" class:shown={layerShown} class:align={alignMode} bind:this={container} style={layerStyle}></div>
    {#if showHud}
      {@const sp = convertSpeed(hud.speedMs, speedUnit)}
      {@const al = convertAltitude(hud.altM, altUnit)}
      <div class="ar-hud" style={layerStyle}>
        <FpvHud
          heading={hud.heading}
          pitch={hud.pitch}
          roll={hud.roll}
          speed={sp.value}
          speedUnit={sp.unit}
          speedDigits={speedDigits(speedUnit)}
          speedLabel={hud.speedIsAir ? 'ASPD' : 'SPD'}
          altitude={al.value}
          altitudeUnit={al.unit}
          fov={profile.fov}
          fpmGamma={hud.fpmGamma}
          fpmCrab={hud.fpmCrab}
          fpmShown={hud.fpmShown}
        />
      </div>
    {/if}
  </div>
</div>

<style>
  .ar-park {
    display: none;
  }
  /* Its own stacking context above the picture, below the host's controls (z 2 and up). A cover-fitted layer is
     larger than the host box. */
  .ar-root {
    position: absolute;
    inset: 0;
    z-index: 1;
    overflow: hidden;
    pointer-events: none;
  }
  .ar-layer,
  .ar-hud {
    position: absolute;
    overflow: hidden;
  }
  /* A class, not an inline style: the style attribute is rewritten with every layout change. */
  .ar-layer:not(.shown) {
    visibility: hidden;
  }
  .ar-layer,
  .ar-layer :global(*) {
    pointer-events: none;
  }
  /* The HUD's own inset is the 3D map's phone column; over the picture there is none. */
  .ar-hud {
    --map-inset-right: 0px;
  }
  .ar-layer.align {
    -webkit-mask-image: linear-gradient(to right, #000 0 31.3%, transparent 35.3% 64.7%, #000 68.7%);
    mask-image: linear-gradient(to right, #000 0 31.3%, transparent 35.3% 64.7%, #000 68.7%);
  }
</style>
