<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  import { untrack } from 'svelte';
  import { t } from 'svelte-i18n';
  import type { Flight, TelemetryRecord } from '$lib/stores/flightlog';
  import { getUsedFlightModes, segmentTrackByAltitude, segmentTrackBySpeed, segmentTrackBySignal, AGL_OVER_LIMIT_COLOR, SIGNAL_LOST_COLOR, type TrackColorMode, type FlightModeInfo, type GradientResult } from '$lib/helpers/trackColors';
  import type { ReplayAglState } from '$lib/stores/replayAgl';
  import type { UavModelOverride } from '$lib/helpers/uavIcons';
  import type { AltitudeUnit, SpeedUnit } from '$lib/stores/settings';
  import { convertAltitude, convertSpeed } from '$lib/utils/units';
  import { showMission, geoWaypoints } from '$lib/stores/mission';
  import { arduMission } from '$lib/stores/missionArdupilot';
  import { autopilotSystem } from '$lib/stores/autopilotContext';
  import { cmdHasLocation } from '$lib/helpers/arduCommandCatalog';
  import StickOverlay from '$lib/components/sticks/StickOverlay.svelte';
  import { computeStickData } from '$lib/helpers/stickInput';
  import { flightFirmware } from '$lib/helpers/flightlogHelpers';
  import SegmentedToggle, { type SegOption } from '$lib/components/panel/SegmentedToggle.svelte';
  import Button from '$lib/components/panel/Button.svelte';

  let {
    showPlayer = false,
    selectedFlight = null,
    playbackPlaying = false,
    playbackSpeed = 1,
    playbackCurrentMs = 0,
    playbackTotalMs = 0,
    trackLength = 0,
    playbackIndex = 0,
    onClose = () => {},
    onSeekToStart = () => {},
    onSeek = (_deltaMs: number) => {},
    onTogglePlayPause = () => {},
    onCycleSpeed = () => {},
    onScrub = (_index: number) => {},
    onScrubStart = () => {},
    onScrubEnd = () => {},
    trackColorMode = 'flightmode' as TrackColorMode,
    onTrackColorModeChange = (_mode: TrackColorMode) => {},
    onExpandedChange = (_expanded: boolean) => {},
    modelOverride = 'auto' as UavModelOverride,
    onModelOverrideChange = (_v: UavModelOverride) => {},
    playbackTrack = [] as TelemetryRecord[],
    replayAgl = null as ReplayAglState | null,
    warnAltitudeM = 120,
    altitudeUnit = 'm' as AltitudeUnit,
    speedUnit = 'kmh' as SpeedUnit,
    replaySource = 'live' as 'live' | 'blackbox',
    hasLinkedPartner = false,
    onSwitchSource = (_source: 'live' | 'blackbox') => {},
    hiresAvailable = false,
    hiresActive = false,
    hiresParsing = false,
    onHiresToggle = (_active: boolean) => {},
    hiresRecord = null as TelemetryRecord | null,
  }: {
    showPlayer?: boolean;
    selectedFlight?: Flight | null;
    playbackPlaying?: boolean;
    playbackSpeed?: number;
    playbackCurrentMs?: number;
    playbackTotalMs?: number;
    trackLength?: number;
    playbackIndex?: number;
    onClose?: () => void;
    onSeekToStart?: () => void;
    onSeek?: (deltaMs: number) => void;
    onTogglePlayPause?: () => void;
    onCycleSpeed?: () => void;
    onScrub?: (index: number) => void;
    onScrubStart?: () => void;
    onScrubEnd?: () => void;
    trackColorMode?: TrackColorMode;
    onTrackColorModeChange?: (mode: TrackColorMode) => void;
    /** The full panel is showing (player open and paused / pinned) — the phone slides its widget column aside for it. */
    onExpandedChange?: (expanded: boolean) => void;
    modelOverride?: UavModelOverride;
    onModelOverrideChange?: (v: UavModelOverride) => void;
    playbackTrack?: TelemetryRecord[];
    /** AGL state of `playbackTrack`; null when it belongs to another track or AGL is off. */
    replayAgl?: ReplayAglState | null;
    warnAltitudeM?: number;
    altitudeUnit?: AltitudeUnit;
    speedUnit?: SpeedUnit;
    replaySource?: 'live' | 'blackbox';
    hasLinkedPartner?: boolean;
    onSwitchSource?: (source: 'live' | 'blackbox') => void;
    /** Hi-res replay (HIRES_REPLAY plan): the toggle only shows when an archived log is parseable. */
    hiresAvailable?: boolean;
    hiresActive?: boolean;
    hiresParsing?: boolean;
    onHiresToggle?: (active: boolean) => void;
    /** Latest full-rate sample while hi-res is on — drives the stick overlay at tick rate. */
    hiresRecord?: TelemetryRecord | null;
  } = $props();

  const COLOR_MODES: { value: TrackColorMode; labelKey: string }[] = [
    { value: 'flightmode', labelKey: 'player.trackFlightMode' },
    { value: 'altitude',   labelKey: 'player.trackAltitude' },
    { value: 'agl',        labelKey: 'player.trackAgl' },
    { value: 'speed',      labelKey: 'player.trackSpeed' },
    { value: 'signal',     labelKey: 'player.trackSignal' },
    { value: 'none',       labelKey: 'player.trackNone' },
  ];

  const MODEL_OPTIONS: { value: UavModelOverride; labelKey: string }[] = [
    { value: 'auto',      labelKey: 'player.modelAuto' },
    { value: 'quad',      labelKey: 'player.modelQuad' },
    { value: 'tricopter', labelKey: 'player.modelTricopter' },
    { value: 'plane',     labelKey: 'player.modelPlane' },
    { value: 'vtol',      labelKey: 'player.modelVtol' },
    { value: 'generic',   labelKey: 'player.modelGeneric' },
  ];

  function handleModelChange(event: Event) {
    onModelOverrideChange((event.target as HTMLSelectElement).value as UavModelOverride);
  }

  let usedModes = $derived(
    trackColorMode === 'flightmode' ? getUsedFlightModes(playbackTrack ?? []) : []
  );

  let gradientMeta = $derived.by(() => {
    const track = playbackTrack ?? [];
    if (track.length === 0) return null;
    if (trackColorMode === 'altitude') return segmentTrackByAltitude(track, warnAltitudeM);
    if (trackColorMode === 'speed') return segmentTrackBySpeed(track);
    if (trackColorMode === 'signal') return segmentTrackBySignal(track);
    return null;
  });

  // The gradient is computed in metres and m/s; only the legend labels are converted.
  const legendMax = $derived(
    !gradientMeta ? null
    : trackColorMode === 'altitude' ? convertAltitude(gradientMeta.max, altitudeUnit)
    : trackColorMode === 'speed' ? convertSpeed(gradientMeta.max, speedUnit)
    : null
  );
  const aglLegendMax = $derived(
    trackColorMode === 'agl' && replayAgl?.agl ? convertAltitude(replayAgl.agl.scaleMax, altitudeUnit) : null,
  );
  const legendMin = $derived(
    gradientMeta && trackColorMode === 'speed' ? Math.round(convertSpeed(gradientMeta.min, speedUnit).value) : 0
  );

  function handleColorModeChange(event: Event) {
    const value = (event.target as HTMLSelectElement).value as TrackColorMode;
    onTrackColorModeChange(value);
  }

  function formatPlaybackTime(ms: number): string {
    const totalSec = Math.floor(ms / 1000);
    const h = Math.floor(totalSec / 3600);
    const m = Math.floor((totalSec % 3600) / 60);
    const s = totalSec % 60;
    return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }

  // Wall-clock time-of-day at the current playback position = flight start + elapsed, shown in the
  // flight's LOCAL time (ADR-048). `start_time` is true UTC; `utc_offset_min` is the location's offset
  // (null ⇒ UTC). We add the offset to the epoch and read UTC components to get the local wall clock
  // without involving the browser timezone.
  const logClock = $derived.by(() => {
    const s = selectedFlight?.start_time;
    if (!s) return null;
    const base = new Date(s).getTime();
    if (!Number.isFinite(base)) return null;
    const offMin = selectedFlight?.utc_offset_min ?? 0;
    const d = new Date(base + playbackCurrentMs + offMin * 60_000);
    const p = (n: number) => String(n).padStart(2, '0');
    return `${p(d.getUTCHours())}:${p(d.getUTCMinutes())}:${p(d.getUTCSeconds())}`;
  });

  function handleScrub(event: Event) {
    const target = event.currentTarget as HTMLInputElement;
    onScrub(Number(target.value));
  }

  // REC/BBX as one SegmentedToggle (its own header names this switch as the intended use):
  // both live for a linked pair, otherwise the missing source is a disabled segment.
  const sourceOptions = $derived.by((): SegOption[] => {
    if (hasLinkedPartner) {
      return [
        { value: 'live', label: 'REC' },
        { value: 'blackbox', label: 'BBX' },
      ];
    }
    if (selectedFlight?.source === 'blackbox') {
      return [
        { value: 'live', label: 'REC', disabled: true },
        { value: 'blackbox', label: 'BBX' },
      ];
    }
    return [
      { value: 'live', label: 'REC' },
      { value: 'blackbox', label: 'BBX', disabled: true, title: $t('player.bbxNotAvailable') },
    ];
  });
  const sourceValue = $derived(
    hasLinkedPartner ? replaySource : selectedFlight?.source === 'blackbox' ? 'blackbox' : 'live',
  );

  const hiresOptions = $derived.by((): SegOption[] => [
    { value: 'std', label: '10 Hz', title: $t('player.hiresStandardTitle') },
    { value: 'hires', label: 'HI-RES', title: $t('player.hiresTitle') },
  ]);

  // The system on screen only: the other editor may keep a mission no map draws.
  const hasMapMission = $derived(
    $autopilotSystem === 'inav' ? $geoWaypoints.length > 0 : $arduMission.some((w) => cmdHasLocation(w.command)),
  );

  // Stick overlay (replay-only): normalize the current sample's recorded RC channels. Null when the
  // log has no RC (e.g. .tlog / live-recorded flights) → the overlay is hidden. While hi-res is on,
  // the full-rate sample drives the sticks so they move at tick rate, not 10 Hz.
  const currentRecord = $derived(
    hiresRecord ??
      (playbackTrack.length > 0
        ? playbackTrack[Math.min(playbackIndex, playbackTrack.length - 1)]
        : null),
  );
  const stickData = $derived(
    currentRecord
      ? computeStickData(currentRecord.rc_command_json, currentRecord.rc_data_json, selectedFlight?.fc_variant)
      : null,
  );

  // Measured player-bar height so the stick overlay sits flush (top + bottom) beside it. Measured
  // on the FULL panel and kept while it is collapsed (a transform doesn't change offsetHeight), so
  // the sticks keep their size and position in compact mode.
  let barHeight = $state(0);

  // ── Compact mode (Dev-Docs active/REPLAY_PANEL_COMPACT.md) ────────────────────────────
  // While playback runs the full panel collapses into a non-interactive strip under the top bar,
  // so it hides as little of the picture as possible. It is expanded whenever playback is PAUSED
  // (configuring speed/colours or scrubbing must never fight a collapsing panel), while the mouse
  // is inside the zone the full panel occupies, or while a touch tap has pinned it open.
  //   • Mouse: the zone is hit-tested from the full panel's last measured rect on window
  //     pointermove — no invisible overlay, so the map under the zone stays fully usable. While a
  //     button is held (a map drag) the test is deferred; the pointerup decides.
  //   • Touch/pen (no hover): a tap inside the zone pins, a tap anywhere else unpins.
  //   Per-event pointerType, never a device flag — hybrids behave right per input.
  let hoverInZone = $state(false);
  let touchPinned = $state(false);
  const expanded = $derived(!playbackPlaying || hoverInZone || touchPinned);
  let zoneEl = $state<HTMLDivElement>();
  let zoneRect: DOMRect | null = null;

  // The zone is measured from an invisible, NON-animated sibling laid out exactly like the full
  // panel (same top/left/width, height = the panel's measured height). Measuring the panel itself
  // was wrong: it is mid-transition (still translated up) right when a hover expands it, and that
  // stale rect became a hard-to-hit sliver under the top bar.
  function measureZone() {
    if (zoneEl) zoneRect = zoneEl.getBoundingClientRect();
  }
  function inZone(x: number, y: number): boolean {
    const r = zoneRect;
    if (r == null || x < r.left || x > r.right || y < r.top || y > r.bottom) return false;
    // A surface lying OVER the zone (a side panel, a dialog, the floating video window) blocks
    // it: only the map, the player itself or the compact strip under the pointer counts. The
    // strip is pointer-events:none, but elementFromPoint still reports it on Android's WebView
    // (and the desktop's top rows behaved the same) — the strip IS the thing the user aims for,
    // so it counts as in-zone explicitly instead of being read as a blocking surface.
    const el = document.elementFromPoint(x, y);
    return (
      el != null &&
      (el.closest('.layer-map') != null || el.closest('.log-player') != null || el.closest('.log-player-compact') != null)
    );
  }

  $effect(() => {
    if (!zoneEl) return;
    const ro = new ResizeObserver(() => measureZone());
    ro.observe(zoneEl);
    untrack(measureZone);
    return () => ro.disconnect();
  });

  $effect(() => {
    const onMove = (e: PointerEvent) => {
      if (e.pointerType !== 'mouse') return;
      measureZone();
      if (e.buttons !== 0) return; // dragging the map — decide on release
      hoverInZone = inZone(e.clientX, e.clientY);
    };
    const onUp = (e: PointerEvent) => {
      if (e.pointerType !== 'mouse') return;
      hoverInZone = inZone(e.clientX, e.clientY);
    };
    const onDown = (e: PointerEvent) => {
      if (e.pointerType === 'mouse') return;
      measureZone(); // a moved (not resized) zone is invisible to the ResizeObserver — the phone's
                     // widget column shifts it after the first layout
      touchPinned = inZone(e.clientX, e.clientY);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointerdown', onDown, true);
    return () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointerdown', onDown, true);
    };
  });

  // A new flight starts expanded and unpinned.
  $effect(() => {
    void selectedFlight?.id;
    touchPinned = false;
    hoverInZone = false;
  });

  $effect(() => {
    onExpandedChange(showPlayer && selectedFlight != null && expanded);
  });

  // Compact strip content: craft · type, elapsed, progress, total.
  const PLATFORM_KEYS: Record<number, string> = {
    0: 'platform.multirotor', 1: 'platform.airplane', 2: 'platform.helicopter',
    3: 'platform.tricopter', 4: 'platform.rover', 5: 'platform.boat', 6: 'platform.other',
    7: 'platform.vtol', 255: 'platform.generic',
  };
  const compactType = $derived.by(() => {
    const pt = selectedFlight?.platform_type;
    return pt != null && PLATFORM_KEYS[pt] ? $t(PLATFORM_KEYS[pt]) : '';
  });
  const progressPct = $derived(
    trackLength > 1 ? (Math.min(playbackIndex, trackLength - 1) / (trackLength - 1)) * 100 : 0,
  );
</script>

{#if showPlayer && selectedFlight}
  <!-- Hover/tap zone: invisible twin of the full panel's box, never animated, never interactive. -->
  <div class="log-player-zone" bind:this={zoneEl} style:height={barHeight ? `${barHeight + 9}px` : undefined}></div>
  <div class="log-player" class:collapsed={!expanded} bind:offsetHeight={barHeight}>
    <div class="log-player-top">
      <div class="log-player-source">
        <SegmentedToggle
          options={sourceOptions}
          value={sourceValue}
          onchange={(v) => onSwitchSource(v as 'live' | 'blackbox')}
        />
        {#if hiresAvailable}
          <span class="log-player-hires">
            <SegmentedToggle
              options={hiresOptions}
              value={hiresActive ? 'hires' : 'std'}
              disabled={hiresParsing}
              onchange={(v) => onHiresToggle(v === 'hires')}
            />
          </span>
        {/if}
        {#if hasMapMission}
          <span class="log-player-mission">
            <Button variant="mode" active={$showMission} onclick={() => showMission.update((v) => !v)} title={$t('player.toggleMission')}>{$t('player.missionLabel')}</Button>
          </span>
        {/if}
      </div>
      <div class="log-player-title">
        {selectedFlight.craft_name || $t('logbook.unknownCraft')}
        {#if selectedFlight.fc_variant || selectedFlight.fc_version}
          <span class="log-player-firmware">- {flightFirmware(selectedFlight.fc_variant, selectedFlight.fc_version)}</span>
        {/if}
      </div>
      {#if logClock}
        <span class="log-player-clock" title={$t('player.logTimeOfDay')}>{logClock}</span>
      {/if}
      <Button variant="warning" icon="close" onclick={onClose} title={$t('player.close')} />
    </div>

    <div class="log-player-controls">
      <div class="log-player-buttons">
        <button class="log-player-btn" onclick={onSeekToStart} title={$t('player.toStart')}>|&lt;</button>
        <button class="log-player-btn" onclick={() => onSeek(-300000)} title="-5min">-5m</button>
        <button class="log-player-btn" onclick={() => onSeek(-60000)} title="-1min">-1m</button>
        <button class="log-player-btn" onclick={() => onSeek(-10000)} title="-10s">-10s</button>
        <button class="log-player-btn play-btn" onclick={onTogglePlayPause} title={playbackPlaying ? $t('player.pause') : $t('player.play')}>
          {playbackPlaying ? '||' : '>'}
        </button>
        <button class="log-player-btn" onclick={() => onSeek(10000)} title="+10s">+10s</button>
        <button class="log-player-btn" onclick={() => onSeek(60000)} title="+1min">+1m</button>
        <button class="log-player-btn" onclick={() => onSeek(300000)} title="+5min">+5m</button>
        <button class="log-player-btn speed-btn" onclick={onCycleSpeed} title={$t('player.speed')}>
          {playbackSpeed}x
        </button>
      </div>
    </div>
    <!-- Times on their own line under the buttons (the panel auto-hides now, so height is cheap and
         the buttons get the full width — the panel is 640 px wide on the desktop, 480 on the phone, not 800). -->
    <div class="log-player-times">
      <span class="log-player-time">{formatPlaybackTime(playbackCurrentMs)}</span>
      <span class="log-player-time">{formatPlaybackTime(playbackTotalMs)}</span>
    </div>

    <div class="log-player-scrubber">
      <input
        type="range"
        min="0"
        max={Math.max(trackLength - 1, 0)}
        value={playbackIndex}
        class="log-player-slider"
        oninput={handleScrub}
        onpointerdown={onScrubStart}
        onpointerup={onScrubEnd}
      />
    </div>

    <div class="log-player-bottom">
      <div class="track-color-select">
        <select class="player-select" value={trackColorMode} onchange={handleColorModeChange}>
          {#each COLOR_MODES as mode}
            <option value={mode.value}>{$t(mode.labelKey)}</option>
          {/each}
        </select>
      </div>
      {#if trackColorMode === 'flightmode' && usedModes.length > 0}
        <div class="track-legend">
          {#each usedModes as mode}
            <span class="legend-item">
              <span class="legend-dot" style="background:{mode.color}"></span>
              {mode.label}
            </span>
          {/each}
        </div>
      {:else if aglLegendMax}
        <div class="track-legend">
          <span class="gradient-label">0 {aglLegendMax.unit}</span>
          <span class="gradient-bar altitude-bar"></span>
          <span class="gradient-label">{Math.round(aglLegendMax.value)} {aglLegendMax.unit}</span>
          {#if replayAgl?.agl?.limitOn}
            <span class="legend-dot" style:background={AGL_OVER_LIMIT_COLOR}></span>
            <span class="gradient-label">{$t('player.aglAboveLimit')}</span>
          {/if}
        </div>
      {:else if trackColorMode === 'agl' && replayAgl}
        <div class="track-legend">
          <span class="gradient-label">{replayAgl.status === 'unavailable' ? $t('player.aglNoTerrain') : $t('player.aglLoading')}</span>
        </div>
      {:else if legendMax}
        <div class="track-legend">
          <span class="gradient-label">{legendMin} {legendMax.unit}</span>
          <span class="gradient-bar {trackColorMode === 'altitude' ? 'altitude-bar' : 'speed-bar'}"></span>
          <span class="gradient-label">{Math.round(legendMax.value)} {legendMax.unit}</span>
        </div>
      {:else if gradientMeta && trackColorMode === 'signal'}
        <div class="track-legend">
          <span class="gradient-label">{gradientMeta.fieldLabel}</span>
          {#if gradientMeta.max > 0}
            <span class="legend-item">
              <span class="legend-dot" style:background={SIGNAL_LOST_COLOR}></span>
              <span class="gradient-label">0</span>
            </span>
          {/if}
          <span class="gradient-label">{Math.round(gradientMeta.min)}</span>
          <span class="gradient-bar signal-bar"></span>
          <span class="gradient-label">{Math.round(gradientMeta.max)}</span>
        </div>
      {/if}
      <div class="model-select">
        <select class="player-select" value={modelOverride} onchange={handleModelChange} title={$t('player.modelTitle')}>
          {#each MODEL_OPTIONS as m}
            <option value={m.value}>{$t(m.labelKey)}</option>
          {/each}
        </select>
      </div>
    </div>
  </div>

  {#if stickData}
    <StickOverlay data={stickData} {barHeight} compact={!expanded} />
  {/if}

  <!-- Compact strip: slides out from under the top bar while the full panel is collapsed. Never
       interactive — pointer events pass through to whatever is underneath. -->
  <div class="log-player-compact" class:shown={!expanded} aria-hidden={expanded}>
    <span class="lpc-craft">
      {selectedFlight.craft_name || $t('logbook.unknownCraft')}{#if compactType}<span class="lpc-type"> · {compactType}</span>{/if}
    </span>
    <span class="lpc-time">{formatPlaybackTime(playbackCurrentMs)}</span>
    <div class="lpc-bar"><div class="lpc-fill" style="width: {progressPct}%"></div></div>
    <span class="lpc-time">{formatPlaybackTime(playbackTotalMs)}</span>
  </div>
{/if}

<style>
  /* --log-player-drop (set by +page): the player hangs below the terrain strip while that lies under the
     top bar. Every box of the player takes it, the stick overlay too. */
  .log-player {
    position: absolute;
    top: calc(62px + var(--log-player-drop, 0px));
    left: 50%;
    transform: translateX(-50%);
    width: var(--log-player-w, 640px);
    max-width: calc(100vw - 40px);
    box-sizing: border-box;
    z-index: 50;
    background: rgba(46, 46, 46, 0.92);
    backdrop-filter: var(--panel-blur, blur(10px));
    -webkit-backdrop-filter: var(--panel-blur, blur(10px));
    border: 1px solid rgba(55, 168, 219, 0.35);
    border-radius: 8px;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.4);
    padding: 8px 14px 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    user-select: none;
    transition: transform 0.2s ease, opacity 0.2s ease, top 0.2s ease;
  }

  /* Starts 9px above the panel (the top bar's or the terrain strip's lower edge), so the gap counts too:
     the collapsed strip hangs there and users aim for it. */
  .log-player-zone {
    position: absolute;
    top: calc(53px + var(--log-player-drop, 0px));
    left: 50%;
    transform: translateX(-50%);
    width: var(--log-player-w, 640px);
    max-width: calc(100vw - 40px);
    box-sizing: border-box;
    pointer-events: none;
    visibility: hidden;
  }

  /* Phone (Dev-Docs archive/PHONE_UI.md D14): no top bar — the player hangs from the top safe inset,
     centred in the gap between the rail burger and the chain-link button; +page widens that gap by
     --phone-shift while the full panel shows. */
  :global(html.is-phone) .log-player,
  :global(html.is-phone) .log-player-zone,
  :global(html.is-phone) .log-player-compact {
    --phone-gap-l: calc(62px + var(--safe-left, 0px));
    --phone-gap-r: calc(100vw - var(--phone-panel-w, 0px) - 58px + var(--phone-shift, 0px));
    left: calc((var(--phone-gap-l) + var(--phone-gap-r)) / 2);
    max-width: calc(var(--phone-gap-r) - var(--phone-gap-l) - 16px);
  }
  /* Tablet: the toolbar is taller than 53px (status bar inset) and the panels follow its live height. */
  :global(html.is-tablet) .log-player {
    top: calc(var(--toolbar-h, 53px) + 9px + var(--log-player-drop, 0px));
  }
  :global(html.is-tablet) .log-player-zone,
  :global(html.is-tablet) .log-player-compact {
    top: calc(var(--toolbar-h, 53px) + var(--log-player-drop, 0px));
  }
  :global(html.is-phone) .log-player {
    top: calc(8px + var(--safe-top, 0px) + var(--log-player-drop, 0px));
  }
  :global(html.is-phone) .log-player-zone,
  :global(html.is-phone) .log-player-compact {
    top: calc(var(--safe-top, 0px) + var(--log-player-drop, 0px));
  }

  /* Collapsed: the full panel slides up out of view and fades; it stays in the DOM (its measured
     height keeps the stick overlay in place) but takes no pointer events. */
  .log-player.collapsed {
    transform: translate(-50%, -120%);
    opacity: 0;
    pointer-events: none;
  }

  /* Compact strip: hangs from the top bar or the terrain strip (no top border), hidden under it until
     the full panel collapses. */
  .log-player-compact {
    position: absolute;
    top: calc(53px + var(--log-player-drop, 0px));
    left: 50%;
    width: var(--log-player-w, 640px);
    max-width: calc(100vw - 40px);
    box-sizing: border-box;
    z-index: 50;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 7px 18px 8px;
    background: rgba(46, 46, 46, 0.92);
    backdrop-filter: var(--panel-blur, blur(10px));
    -webkit-backdrop-filter: var(--panel-blur, blur(10px));
    border: 1px solid rgba(55, 168, 219, 0.35);
    border-top: none;
    border-radius: 0 0 8px 8px;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.4);
    font-size: 16px;
    color: #e0e0e0;
    user-select: none;
    pointer-events: none;
    transform: translate(-50%, -110%);
    opacity: 0;
    transition: transform 0.2s ease, opacity 0.2s ease, top 0.2s ease;
  }
  .log-player-compact.shown {
    transform: translate(-50%, 0);
    opacity: 1;
  }
  .lpc-craft {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 40%;
    flex-shrink: 1;
  }
  .lpc-type {
    font-weight: 400;
    color: #949494;
  }
  .lpc-time {
    font-family: 'JetBrains Mono', 'Fira Code', monospace;
    font-size: 15px;
    color: #949494;
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }
  .lpc-bar {
    flex: 1;
    height: 8px;
    background: #434343;
    border-radius: 3px;
    overflow: hidden;
  }
  .lpc-fill {
    height: 100%;
    background: #37a8db;
    border-radius: 3px;
  }

  .log-player-top {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .log-player-source {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  /* Set the resolution switch apart from the REC/BBX source group. */
  .log-player-hires {
    display: inline-flex;
    margin-left: 8px;
  }

  /* Mission visibility toggle, set apart from the REC/BBX source group. */
  .log-player-mission {
    display: inline-flex;
    margin-left: 8px;
  }

  .log-player-title {
    flex: 1;
    text-align: center;
    font-size: 13px;
    font-weight: 600;
    color: #e0e0e0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .log-player-firmware {
    font-weight: 400;
    color: #949494;
    font-size: 12px;
  }

  .log-player-clock {
    font-family: 'JetBrains Mono', 'Fira Code', monospace;
    font-size: 13px;
    font-weight: 600;
    color: #37a8db;
    flex-shrink: 0;
    letter-spacing: 0.02em;
    font-variant-numeric: tabular-nums;
  }

  .log-player-controls {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .log-player-times {
    display: flex;
    justify-content: space-between;
    padding: 0 2px;
  }
  .log-player-time {
    font-family: 'JetBrains Mono', 'Fira Code', monospace;
    font-size: 12px;
    color: #949494;
    font-variant-numeric: tabular-nums;
  }

  .log-player-buttons {
    display: flex;
    align-items: stretch;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }

  .log-player-btn {
    flex: 1 1 0;
    min-width: 0;
    background: #434343;
    border: 1px solid #555;
    color: #e0e0e0;
    font-size: 12px;
    padding: 7px 2px;
    border-radius: 4px;
    cursor: pointer;
    line-height: 1;
    transition: background 0.2s ease, border-color 0.2s ease;
  }

  .log-player-btn:hover {
    background: rgba(55, 168, 219, 0.15);
    border-color: #37a8db;
  }

  .log-player-btn.play-btn {
    font-size: 14px;
    padding: 6px 2px;
    flex-grow: 1.4; /* the one button you aim for most */
    background: #37a8db;
    color: #fff;
    border-color: #339cc1;
  }

  .log-player-btn.play-btn:hover {
    background: #45bce5;
  }

  .log-player-btn.speed-btn {
    font-weight: 700;
    min-width: 32px;
    text-align: center;
    color: #37a8db;
  }

  .log-player-scrubber {
    padding: 2px 0 0;
  }

  .log-player-slider {
    width: 100%;
    height: 6px;
    -webkit-appearance: none;
    appearance: none;
    background: #434343;
    border-radius: 3px;
    outline: none;
    cursor: pointer;
  }

  .log-player-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #37a8db;
    border: 2px solid #e0e0e0;
    cursor: pointer;
  }

  .log-player-slider::-moz-range-thumb {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #37a8db;
    border: 2px solid #e0e0e0;
    cursor: pointer;
  }

  .log-player-bottom {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 2px 0 0;
    flex-wrap: wrap;
  }

  .player-select {
    height: 28px;
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
    font-family: inherit;
    cursor: pointer;
    outline: none;
    color-scheme: dark;
  }
  .player-select:hover,
  .player-select:focus {
    border-color: #37a8db;
  }

  .model-select {
    margin-left: auto; /* push to the opposite (right) corner of the bottom row */
  }

  .track-legend {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 11px;
    color: #c0c0c0;
  }

  .legend-item {
    display: flex;
    align-items: center;
    gap: 3px;
    white-space: nowrap;
  }

  .legend-dot {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .gradient-bar {
    display: inline-block;
    width: 120px;
    height: 8px;
    border-radius: 4px;
    flex-shrink: 0;
  }

  .altitude-bar {
    background: linear-gradient(to right, hsl(240,80%,50%), hsl(120,80%,50%), hsl(60,80%,50%), hsl(0,80%,50%));
  }

  .speed-bar {
    background: linear-gradient(to right, hsl(0,80%,50%), hsl(60,80%,50%), hsl(120,80%,50%), hsl(240,80%,50%));
  }

  .signal-bar {
    background: linear-gradient(to right, hsl(0,80%,45%), hsl(60,80%,45%), hsl(120,80%,45%));
  }

  .gradient-label {
    font-size: 10px;
    color: #949494;
  }
</style>