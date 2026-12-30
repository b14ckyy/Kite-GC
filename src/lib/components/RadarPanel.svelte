<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts">
  // Radar panel (foreign-vehicle tracking): per-system tabs on the left, the grouped vehicle list on the right;
  // Compact collapses to the `info` variant (list only). See docs/active/RADAR_TRACKING_PANEL_AND_MAP.md.
  import { t } from 'svelte-i18n';
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import PanelShell from '$lib/components/panel/PanelShell.svelte';
  import Button from '$lib/components/panel/Button.svelte';
  import Toggle from '$lib/components/panel/Toggle.svelte';
  import SegmentedToggle, { type SegOption } from '$lib/components/panel/SegmentedToggle.svelte';
  import NumberStepper from '$lib/components/NumberStepper.svelte';
  import RadarLinkRow from '$lib/components/RadarLinkRow.svelte';
  import { get } from 'svelte/store';
  import { radarVehicles, radarAdsbStatus, radarSelection, enrichList, type EnrichedVehicle } from '$lib/stores/radarTracking';
  import { focusWaypointOnMap } from '$lib/stores/mapCamera';
  import { BUILTIN_ADSB_PROVIDERS, settings } from '$lib/stores/settings';
  import { panelState } from '$lib/stores/panelState';
  import { providerCatalog, catalogFeedEnabled, catalogFeedUse, patchCatalogChoice, type CatalogAdsbSpec } from '$lib/stores/providerCatalog';
  import { requestNavTab } from '$lib/stores/navRequest';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import type { AppSettings, RadarSettings, InterfaceSettings } from '$lib/stores/settings';
  import type { PortInfo } from '$lib/stores/connection';
  import { convertSpeed, convertAltitude, convertDistance, formatConverted, speedDigits } from '$lib/utils/units';
  import { RELATIVE_LEGEND_STOPS, LEGEND_LEVEL_PCT } from '$lib/helpers/radarMap';
  import { effectiveLink, withTransport, linkSummary, serialPortClaims, claimOf, ownerLabel, udpPortOwner, type PortOwner } from '$lib/helpers/radarPorts';
  import { hasSerialPorts } from '$lib/platform';
  import type { RadarLinkTransport } from '$lib/stores/settings';

  let { radar, interfaceSettings, referencePoint = null, mspSupported = false, mainSerialPort = null, mainUdpPort = null, onPatch = (_p: Partial<AppSettings>) => {} }: {
    radar: RadarSettings;
    interfaceSettings: InterfaceSettings;
    /** Distance/bearing reference: connected UAV (valid fix) else the GCS location. */
    referencePoint?: { lat: number; lon: number } | null;
    /** ADS-B-via-MSP available (INAV 8.0+ on an active MSP link) — gates the "UAV Source" toggle. */
    mspSupported?: boolean;
    /** Serial port the main connection holds (null = none) — offered as "in use" to the radar sources. */
    mainSerialPort?: string | null;
    /** UDP port set for the main connection while UDP is selected there (connected or not), else null. */
    mainUdpPort?: number | null;
    onPatch?: (patch: Partial<AppSettings>) => void;
  } = $props();

  const RADIUS_STEPS = [10, 25, 50, 75, 100];
  const POLL_STEPS = [2, 5, 10, 30]; // provider limit ≈ 1 req/s, so ≥2 s
  const MAXALT_STEPS = [3000, 5000, 8000, 10000, 12000]; // absolute map ceiling (m)
  const COMPACT_ADSB_MAX = 10; // info view shows only the nearest N ADS-B contacts
  const LEGEND_GRADIENT = `linear-gradient(to right, ${RELATIVE_LEGEND_STOPS.map((s) => `${s.color} ${s.pct}%`).join(', ')})`;

  // Patch helpers — edit the nested radar settings (onPatch merges shallowly at the top level).
  const patchRadar = (partial: Partial<RadarSettings>) => onPatch({ radar: { ...radar, ...partial } });
  const patchAdsb = (partial: Partial<RadarSettings['adsb']>) => patchRadar({ adsb: { ...radar.adsb, ...partial } });
  const patchMap = (partial: Partial<RadarSettings['map']>) => patchRadar({ map: { ...radar.map, ...partial } });
  const patchAlerts = (partial: Partial<RadarSettings['alerts']>) => patchRadar({ alerts: { ...radar.alerts, ...partial } });

  // Local mirror for the C3 threshold steppers: NumberStepper's +/- buttons fire a target-less change
  // event, so bind to a draft + commit it in onchange. Reseeded from props (a commit reseeds to the same
  // value → no drift).
  let alertDraft = $state({ proximityRadiusM: 0, verticalSepM: 0, cpaRadiusM: 0, cpaHeightM: 0, cpaLookAheadS: 0 });
  $effect(() => {
    const a = radar.alerts;
    alertDraft = {
      proximityRadiusM: a.proximityRadiusM, verticalSepM: a.verticalSepM,
      cpaRadiusM: a.cpaRadiusM, cpaHeightM: a.cpaHeightM, cpaLookAheadS: a.cpaLookAheadS,
    };
  });
  // FormationFlight link as shown (iOS: serial shown as TCP); edits apply on top of what is shown.
  const ffLink = $derived(effectiveLink(radar.formationFlight, 'formationFlight', hasSerialPorts));
  const patchFf = (partial: Partial<RadarSettings['formationFlight']>) => patchRadar({ formationFlight: { ...ffLink, ...partial } });
  const setMapVisible = (key: 'adsb' | 'formationFlight' | 'radio', on: boolean) =>
    patchMap({ visible: { ...radar.map.visible, [key]: on } });
  const setBuiltinEnabled = (name: string, on: boolean) =>
    patchAdsb({ builtins: { ...radar.adsb.builtins, [name]: on } });
  const updateProvider = (i: number, patch: Partial<RadarSettings['adsb']['online'][number]>) =>
    patchAdsb({ online: radar.adsb.online.map((p, j) => (j === i ? { ...p, ...patch } : p)) });
  const removeProvider = (i: number) =>
    patchAdsb({ online: radar.adsb.online.filter((_, j) => j !== i) });
  const addProvider = () =>
    patchAdsb({ online: [...radar.adsb.online, { name: '', url: 'https://example.org/v2/point/{lat}/{lon}/{dist}', enabled: false }] });
  const inputVal = (e: Event) => (e.target as HTMLInputElement).value;

  // Catalog feeds: listed as the file has them, polled only when usable and switched on by the user.
  const catalogFeeds = $derived($providerCatalog.adsb);
  const feedOn = (f: CatalogAdsbSpec) => catalogFeedUse(f) === 'ok' && catalogFeedEnabled(f, $settings.catalog);
  const openLink = (url: string) => void openUrl(url).catch((e) => console.warn('[radar] opening a link failed:', e));
  /** ADS-B is on but nothing could deliver contacts — shown once the catalog has answered. */
  const noAdsbSource = $derived(
    radar.adsb.enabled && $providerCatalog.loaded
      && !BUILTIN_ADSB_PROVIDERS.some((b) => radar.adsb.builtins[b.name] ?? true)
      && !catalogFeeds.some(feedOn)
      && !radar.adsb.online.some((p) => p.enabled && p.url.trim() !== '')
      && !radar.adsb.local.some((l) => l.enabled)
      && !(radar.adsb.mspFromFc && mspSupported),
  );
  function showAdsbSources() {
    activeSys = 'adsb';
    setCompact(false);
  }
  function openCatalogSettings() {
    panelState.patch({ settingsTab: 'map' });
    requestNavTab('settings');
  }

  // Local hardware receivers (MAVLink over serial / TCP / UDP). Rows show — and edits apply on top of —
  // the effective link (iOS: a stored serial receiver is shown as TCP).
  const localLinks = $derived(radar.adsb.local.map((l) => effectiveLink(l, 'adsb', hasSerialPorts)));
  const updateLocal = (i: number, patch: Partial<RadarSettings['adsb']['local'][number]>) =>
    patchAdsb({ local: radar.adsb.local.map((l, j) => (j === i ? { ...localLinks[j], ...patch } : l)) });
  const removeLocal = (i: number) =>
    patchAdsb({ local: radar.adsb.local.filter((_, j) => j !== i) });
  const addLocal = () => {
    // New receivers start on serial; without serial ports (iOS) on TCP.
    const fresh = { name: 'Receiver', transport: 'serial' as const, port: '', baud: 57600, host: '', netPort: 0, enabled: false };
    if (hasSerialPorts) void refreshPorts();
    patchAdsb({ local: [...radar.adsb.local, hasSerialPorts ? fresh : withTransport(fresh, 'adsb', 'tcp')] });
  };
  const setLocalTransport = (i: number, next: RadarLinkTransport) =>
    patchAdsb({ local: radar.adsb.local.map((l, j) => (j === i ? withTransport(localLinks[j], 'adsb', next) : l)) });
  const setFfTransport = (next: RadarLinkTransport) => patchRadar({ formationFlight: withTransport(ffLink, 'formationFlight', next) });

  // Serial ports already held by another radar source or the main connection: offered disabled with
  // "(in use: <who>)" — except the row's own current port, which stays shown as it is.
  const portClaims = $derived(serialPortClaims(radar, { activeOnly: false, mainPort: mainSerialPort }));
  const portInUse = (self: PortOwner, path: string): string | null => {
    const owner = claimOf(portClaims, path, self);
    return owner ? ownerLabel(owner, $t) : null;
  };

  // Same idea for UDP: two listeners on one port number cannot both receive — warn in the row.
  const udpInUse = (self: PortOwner, port: number): string | null => {
    const owner = udpPortOwner(radar, self, port, { mainUdpPort, serialAvailable: hasSerialPorts });
    return owner ? ownerLabel(owner, $t) : null;
  };

  // Available serial ports for the local-source picker (refreshed on mount + on demand). Never asked for
  // where the platform has no serial ports (iOS).
  let serialPorts = $state<PortInfo[]>([]);
  async function refreshPorts() {
    try {
      serialPorts = await invoke<PortInfo[]>('list_serial_ports');
    } catch (e) {
      console.warn('list_serial_ports failed:', e);
    }
  }
  onMount(() => {
    if (hasSerialPorts) void refreshPorts();
  });

  // Compact/advanced view persists across panel switches + restart (panelState store).
  const compact = $derived($panelState.radarCompact);

  // Enabled systems → groups (label + enriched, distance-sorted list). Disabled systems are hidden.
  const groups = $derived(
    [
      { key: 'adsb', enabled: radar.adsb.enabled, label: $t('radar.adsb'), list: enrichList($radarVehicles.adsb, referencePoint) },
      { key: 'formationFlight', enabled: radar.formationFlight.enabled, label: $t('radar.formationFlight'), list: enrichList($radarVehicles.formationFlight, referencePoint) },
      // Radio Telemetry parked for now (feature cut; may return) — also commented out in Settings.
      // { key: 'radio', enabled: radar.radio.enabled, label: $t('radar.radio'), list: enrichList($radarVehicles.radio, referencePoint) },
    ].filter((g) => g.enabled),
  );

  // Dynamic tabs derived from the enabled systems (SegmentedToggle takes `options` directly — no
  // framework change needed).
  const tabOptions = $derived<SegOption[]>([
    ...groups.map((g) => ({ value: g.key, label: g.label })),
    { value: 'map', label: $t('radar.mapTab') },
  ]);
  let activeSys = $state('adsb');
  // Keep the selected tab valid when systems are toggled on/off.
  $effect(() => {
    if (tabOptions.length && !tabOptions.some((o) => o.value === activeSys)) {
      activeSys = tabOptions[0].value;
    }
  });

  const variant = $derived(compact ? 'info' : 'advanced');
  const setCompact = (on: boolean) => panelState.patch({ radarCompact: on });

  // A parked panel is still mounted: a map press must not fold it.
  $effect(() => {
    if (compact) return;
    const onDown = (e: PointerEvent) => {
      if (document.querySelector('.panels-hidden')) return;
      const el = e.target instanceof Element ? e.target : null;
      if (!el?.closest('.leaflet-container, .cesium-container') || el.closest('.ps')) return;
      // A typed field saves on `change`: blur it while it is still in the page, the fold removes it.
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
      setCompact(true);
    };
    window.addEventListener('pointerdown', onDown, true);
    return () => window.removeEventListener('pointerdown', onDown, true);
  });

  // A click on the selected row centres it (the maps act on that only from their free camera) and drops
  // the row's frame; the selection stays.
  let centredId = $state<string | null>(null);
  $effect(() => {
    if (centredId && $radarSelection !== centredId) centredId = null;
  });
  function pickRow(v: EnrichedVehicle) {
    if (get(radarSelection) === v.id) {
      focusWaypointOnMap(v.lat, v.lon, 'radar', v.altM);
      centredId = v.id;
    } else {
      radarSelection.set(v.id);
    }
  }

  // ── Formatting helpers (display units) ────────────────────────────
  // formatConverted() already appends the unit — don't add it again.
  const fmtDist = (m: number | null) => {
    if (m == null) return '—';
    const d = convertDistance(m, interfaceSettings.distanceUnit);
    return formatConverted(d, d.value < 10 ? 1 : 0);
  };
  const fmtSpeed = (ms: number | null) =>
    ms == null ? '—' : formatConverted(convertSpeed(ms, interfaceSettings.speedUnit), speedDigits(interfaceSettings.speedUnit));
  const fmtAlt = (m: number | null) =>
    m == null ? '—' : formatConverted(convertAltitude(m, interfaceSettings.altitudeUnit), 0);
  const fmtBrg = (b: number | null) => (b == null ? '—' : `${Math.round(b)}°`);
  const fmtAge = (lastSeenMs: number) => `${Math.max(0, Math.round((Date.now() - lastSeenMs) / 1000))}s`;
  const label = (v: EnrichedVehicle) => v.callsign?.trim() || v.id;

  // ADS-B emitter category code (A1…C7) → short type abbreviation (weight class / heli / glider / …).
  const CATEGORY_ABBREV: Record<string, string> = {
    A1: 'LGT', A2: 'SML', A3: 'LRG', A4: 'LRG+', A5: 'HVY', A6: 'HPF', A7: 'HELI',
    B1: 'GLD', B2: 'LTA', B3: 'PARA', B4: 'ULT', B6: 'UAV', B7: 'SPC',
    C1: 'SURF', C2: 'SURF', C3: 'OBST', C4: 'OBST', C5: 'OBST', C6: 'OBST', C7: 'OBST',
  };
  const categoryAbbrev = (cat: string | null | undefined) => (cat ? (CATEGORY_ABBREV[cat] ?? '') : '');

  // FormationFlight link quality (0–4) → filled/empty pips (the only freshness/signal cue we get).
  const ffLq = (signal: number | null) => {
    if (signal == null) return '—';
    const n = Math.max(0, Math.min(4, Math.round(signal)));
    return '▰'.repeat(n) + '▱'.repeat(4 - n);
  };
</script>

<PanelShell
  {variant}
  title={$t('radar.title')}
  detailTitle={$t('radar.vehicles')}
  headerActions={compact ? expandButton : toolbarSnip}
  detailActions={compact ? undefined : compactButton}
  body={compact ? vehicleList : sourcesPane}
  detail={compact ? undefined : vehicleList}
/>

{#snippet expandButton()}
  <Button icon="chevronRight" onclick={() => setCompact(false)} title={$t('radar.expand')} />
{/snippet}

{#snippet compactButton()}
  <Button icon="chevronLeft" onclick={() => setCompact(true)} title={$t('radar.compact')} />
{/snippet}

{#snippet toolbarSnip()}
  {#if tabOptions.length > 1}
    <SegmentedToggle options={tabOptions} value={activeSys} onchange={(v) => (activeSys = v)} />
  {/if}
{/snippet}

{#snippet sourcesPane()}
  <!-- Source configuration for the selected system. ADS-B: online providers + radius (Phase 1).
       FormationFlight / Radio: source tables arrive in a later phase. -->
  {#if tabOptions.length === 0}
    <p class="radar-hint">{$t('radar.noSystems')}</p>
  {:else if activeSys === 'adsb'}
    <div class="src-block">
      <!-- Conflict alerts (ADS-B only). The ⓘ tooltips quote the thresholds set below, in display units. -->
      <p class="src-head">{$t('radar.alertsGroup')}</p>
      <div class="src-row">
        <span class="src-label">{$t('radar.alertStage1')}<span class="src-info" title={$t('radar.alertStage1Desc', { values: { radius: fmtDist(radar.alerts.proximityRadiusM), vsep: fmtAlt(radar.alerts.verticalSepM) } })}>ⓘ</span></span>
        <Toggle checked={radar.alerts.stage1Enabled} onchange={(c) => patchAlerts({ stage1Enabled: c })} />
      </div>
      {#if radar.alerts.stage1Enabled}
        <div class="src-row src-subrow">
          <span class="src-label">{$t('radar.alertProximityRadius')}</span>
          <NumberStepper bind:value={alertDraft.proximityRadiusM} min={100} max={50000} step={100} unit="m" onchange={() => patchAlerts({ proximityRadiusM: alertDraft.proximityRadiusM })} />
        </div>
        <div class="src-row src-subrow">
          <span class="src-label">{$t('radar.alertVerticalSep')}</span>
          <NumberStepper bind:value={alertDraft.verticalSepM} min={50} max={10000} step={50} unit="m" onchange={() => patchAlerts({ verticalSepM: alertDraft.verticalSepM })} />
        </div>
      {/if}
      <div class="src-row">
        <span class="src-label">{$t('radar.alertStage2')}<span class="src-info" title={$t('radar.alertStage2Desc', { values: { radius: fmtDist(radar.alerts.cpaRadiusM), height: fmtAlt(radar.alerts.cpaHeightM), seconds: radar.alerts.cpaLookAheadS } })}>ⓘ</span></span>
        <Toggle checked={radar.alerts.stage2Enabled} onchange={(c) => patchAlerts({ stage2Enabled: c })} />
      </div>
      {#if radar.alerts.stage2Enabled}
        <div class="src-row src-subrow">
          <span class="src-label">{$t('radar.alertCpaRadius')}</span>
          <NumberStepper bind:value={alertDraft.cpaRadiusM} min={50} max={20000} step={50} unit="m" onchange={() => patchAlerts({ cpaRadiusM: alertDraft.cpaRadiusM })} />
        </div>
        <div class="src-row src-subrow">
          <span class="src-label">{$t('radar.alertCpaHeight')}</span>
          <NumberStepper bind:value={alertDraft.cpaHeightM} min={25} max={5000} step={25} unit="m" onchange={() => patchAlerts({ cpaHeightM: alertDraft.cpaHeightM })} />
        </div>
        <div class="src-row src-subrow">
          <span class="src-label">{$t('radar.alertCpaLookAhead')}</span>
          <NumberStepper bind:value={alertDraft.cpaLookAheadS} min={5} max={180} step={5} unit="s" onchange={() => patchAlerts({ cpaLookAheadS: alertDraft.cpaLookAheadS })} />
        </div>
      {/if}
      <div class="src-row">
        <span class="src-label">{$t('radar.alertSound')}</span>
        <Toggle checked={radar.alerts.soundEnabled} onchange={(c) => patchAlerts({ soundEnabled: c })} />
      </div>
      <div class="src-row">
        <span class="src-label">{$t('radar.alertVoice')}</span>
        <Toggle checked={radar.alerts.voiceEnabled} onchange={(c) => patchAlerts({ voiceEnabled: c })} />
      </div>

      <p class="src-head">{$t('radar.onlineService')}</p>
      <div class="src-row">
        <span class="src-label">{$t('radar.webRadius')}</span>
        <select
          class="src-select"
          value={radar.adsb.radiusKm}
          onchange={(e) => patchAdsb({ radiusKm: Number((e.target as HTMLSelectElement).value) })}
        >
          {#each RADIUS_STEPS as km}<option value={km}>{km} km</option>{/each}
        </select>
      </div>
      <div class="src-row">
        <span class="src-label">{$t('radar.pollInterval')}</span>
        <select
          class="src-select"
          value={radar.adsb.pollSec}
          onchange={(e) => patchAdsb({ pollSec: Number((e.target as HTMLSelectElement).value) })}
        >
          {#each POLL_STEPS as s}<option value={s}>{s} s</option>{/each}
        </select>
      </div>

      <!-- ADS-B from the connected UAV via MSP (INAV 8.0+). Hidden when unsupported. -->
      {#if mspSupported}
        {@const mst = $radarAdsbStatus['UAV (MSP)']}
        <div class="src-row">
          <span class="src-label">{$t('radar.uavSource')}</span>
          <div class="src-row-right">
            {#if radar.adsb.mspFromFc && mst}
              {#if mst.ok}<span class="src-stat ok" title={$t('radar.contacts')}>{mst.count}</span>
              {:else}<span class="src-stat err" title={$t('radar.sourceError')}>✕</span>{/if}
            {/if}
            <Toggle checked={radar.adsb.mspFromFc} onchange={(c) => patchAdsb({ mspFromFc: c })} />
          </div>
        </div>
      {/if}

      <!-- Built-in providers: toggle only (fixed URL, no key, not removable). -->
      <p class="src-head">{$t('radar.onlineSources')}</p>
      {#each BUILTIN_ADSB_PROVIDERS as b (b.name)}
        {@const st = $radarAdsbStatus[b.name]}
        {@const on = radar.adsb.builtins[b.name] ?? true}
        <div class="src-row">
          <span class="src-name" title={b.url}>{b.name}</span>
          {#if on && st}
            {#if st.ok}<span class="src-stat ok" title={$t('radar.contacts')}>{st.count}</span>
            {:else}<span class="src-stat err" title={$t(st.limited ? 'radar.sourceRateLimited' : 'radar.sourceError')}>✕</span>{/if}
          {/if}
          <Toggle checked={on} onchange={(c) => setBuiltinEnabled(b.name, c)} />
        </div>
      {/each}

      <!-- Catalog feeds: toggle only; an offline or unsupported one is listed greyed with its note. -->
      {#each catalogFeeds as f (f.id)}
        {@const use = catalogFeedUse(f)}
        {@const on = feedOn(f)}
        {@const st = $radarAdsbStatus[f.name]}
        {@const terms = f.terms}
        <div class="src-row" class:src-off={use !== 'ok'}>
          <span class="src-name">{f.name}<span class="src-sub"> · {$t('radar.fromCatalog')}</span></span>
          {#if terms}<button type="button" class="src-link" onclick={() => openLink(terms)}>{$t('settings.catalog.terms')}</button>{/if}
          {#if on && st}
            {#if st.ok}<span class="src-stat ok" title={$t('radar.contacts')}>{st.count}</span>
            {:else}<span class="src-stat err" title={$t(st.limited ? 'radar.sourceRateLimited' : 'radar.sourceError')}>✕</span>{/if}
          {/if}
          <Toggle checked={on} disabled={use !== 'ok'} onchange={(c) => patchCatalogChoice(f.id, { enabled: c })} />
        </div>
        {#if use !== 'ok'}
          <p class="src-note">{use === 'offline' ? $t('settings.catalog.stateOffline') : $t('radar.feedUnsupported')}{f.note ? ` · ${f.note}` : ''}</p>
        {/if}
      {/each}

      <!-- Custom providers: editable + removable (same heading — all are online sources). Delete on
           the left, toggle on the right to match the built-in rows. -->
      {#each radar.adsb.online as p, i (i)}
        {@const st = $radarAdsbStatus[p.name]}
        <div class="src-card">
          <div class="src-card-head">
            {#if !p.enabled}
              <Button variant="danger" icon="delete" title={$t('radar.removeSource')} onclick={() => removeProvider(i)} />
              <input
                class="src-input src-input-name"
                placeholder={$t('radar.providerName')}
                value={p.name}
                onchange={(e) => updateProvider(i, { name: inputVal(e) })}
              />
            {:else}
              <span class="src-name" title={p.url}>{p.name || '—'}</span>
              {#if st}
                {#if st.ok}<span class="src-stat ok" title={$t('radar.contacts')}>{st.count}</span>
                {:else}<span class="src-stat err" title={$t(st.limited ? 'radar.sourceRateLimited' : 'radar.sourceError')}>✕</span>{/if}
              {/if}
            {/if}
            <Toggle checked={p.enabled} onchange={(c) => updateProvider(i, { enabled: c })} />
          </div>
          {#if !p.enabled}
            <input
              class="src-input"
              placeholder={$t('radar.providerUrl')}
              value={p.url}
              onchange={(e) => updateProvider(i, { url: inputVal(e) })}
            />
            <input
              class="src-input"
              placeholder={$t('radar.providerKey')}
              value={p.apiKey ?? ''}
              onchange={(e) => updateProvider(i, { apiKey: inputVal(e) || undefined })}
            />
          {/if}
        </div>
      {/each}
      <Button variant="standard" full icon="add" onclick={addProvider}>{$t('radar.addSource')}</Button>

      <!-- Local hardware receivers (MAVLink over serial / TCP / UDP). -->
      <p class="src-head">{$t('radar.localSources')}</p>
      {#each localLinks as l, i (i)}
        {@const st = $radarAdsbStatus[l.name]}
        <div class="src-card">
          <div class="src-card-head">
            {#if !l.enabled}
              <Button variant="danger" icon="delete" title={$t('radar.removeSource')} onclick={() => removeLocal(i)} />
              <input
                class="src-input src-input-name"
                placeholder={$t('radar.providerName')}
                value={l.name}
                onchange={(e) => updateLocal(i, { name: inputVal(e) })}
              />
            {:else}
              {@const where = linkSummary(l)}
              <span class="src-name">{l.name || '—'}{#if where}<span class="src-sub"> · {where}</span>{/if}</span>
              {#if st}
                {#if st.ok}<span class="src-stat ok" title={$t('radar.contacts')}>{st.count}</span>
                {:else}<span class="src-stat err" title={$t(st.limited ? 'radar.sourceRateLimited' : 'radar.sourceError')}>✕</span>{/if}
              {/if}
            {/if}
            <Toggle checked={l.enabled} onchange={(c) => updateLocal(i, { enabled: c })} />
          </div>
          {#if !l.enabled}
            <RadarLinkRow
              link={l}
              {serialPorts}
              portInUse={(path) => portInUse({ kind: 'adsb', index: i, name: l.name }, path)}
              udpPortInUse={udpInUse({ kind: 'adsb', index: i, name: l.name }, l.netPort)}
              onTransport={(next) => setLocalTransport(i, next)}
              onPatch={(p) => updateLocal(i, p)}
              onRefreshPorts={refreshPorts}
            />
          {/if}
        </div>
      {/each}
      <Button variant="standard" full icon="add" onclick={addLocal}>{$t('radar.addLocalSource')}</Button>
    </div>
  {:else if activeSys === 'map'}
    <!-- Map rendering controls + altitude colour legend. -->
    <div class="src-block">
      <p class="src-head">{$t('radar.mapVisibility')}</p>
      <!-- Show all on top: when on, radius + max-altitude have no effect, so they're disabled. -->
      <div class="src-row">
        <span class="src-label">{$t('radar.showAll')}</span>
        <Toggle checked={radar.map.showAll} onchange={(c) => patchMap({ showAll: c })} />
      </div>
      <div class="src-row" class:disabled={radar.map.showAll}>
        <span class="src-label">{$t('radar.radius')}</span>
        <select class="src-select" disabled={radar.map.showAll} value={radar.map.radiusKm} onchange={(e) => patchMap({ radiusKm: Number((e.target as HTMLSelectElement).value) })}>
          {#each RADIUS_STEPS as km}<option value={km}>{km} km</option>{/each}
        </select>
      </div>
      <div class="src-row" class:disabled={radar.map.showAll}>
        <span class="src-label">{$t('radar.maxAltitude')}</span>
        <select class="src-select" disabled={radar.map.showAll} value={radar.map.maxAltM} onchange={(e) => patchMap({ maxAltM: Number((e.target as HTMLSelectElement).value) })}>
          {#each MAXALT_STEPS as m}<option value={m}>{fmtAlt(m)}</option>{/each}
        </select>
      </div>
      {#each groups as g (g.key)}
        <div class="src-row">
          <span class="src-label">{g.label}</span>
          <Toggle
            checked={radar.map.visible[g.key as 'adsb' | 'formationFlight' | 'radio']}
            onchange={(c) => setMapVisible(g.key as 'adsb' | 'formationFlight' | 'radio', c)}
          />
        </div>
      {/each}

      <p class="src-head">{$t('radar.legendTitle')}</p>
      <div class="rt-legend">
        <div class="rt-legend-bar" style="background:{LEGEND_GRADIENT}">
          <span class="rt-legend-tick" style="left:{LEGEND_LEVEL_PCT}%"></span>
        </div>
        <div class="rt-legend-labels">
          <span class="rt-l-left">{$t('radar.legendBelow')}</span>
          <span class="rt-l-level" style="left:{LEGEND_LEVEL_PCT}%">{$t('radar.legendLevel')}</span>
          <span class="rt-l-right">{$t('radar.legendAbove')}</span>
        </div>
      </div>
    </div>
  {:else if activeSys === 'formationFlight'}
    <!-- FormationFlight (INAV-Radar / ESP32): the module Kite talks MSP to as an emulated FC (serial, TCP or UDP). -->
    <div class="src-block">
      <p class="src-head">{$t('radar.ffModule')}</p>
      <RadarLinkRow
        link={ffLink}
        {serialPorts}
        portInUse={(path) => portInUse({ kind: 'formationFlight' }, path)}
        udpPortInUse={udpInUse({ kind: 'formationFlight' }, ffLink.netPort)}
        onTransport={setFfTransport}
        onPatch={patchFf}
        onRefreshPorts={refreshPorts}
      />
      <p class="src-head">{$t('radar.ffNodeName')}</p>
      <input
        class="src-input"
        placeholder={$t('radar.ffNodeNamePlaceholder')}
        value={radar.formationFlight.nodeName}
        onchange={(e) => patchFf({ nodeName: inputVal(e) })}
      />
      <p class="radar-hint">{$t('radar.ffHint')}</p>
    </div>
  {:else}
    <p class="radar-hint">{$t('radar.sourcesPlaceholder')}</p>
  {/if}
{/snippet}

{#snippet vehicleList()}
  {#if groups.length === 0}
    <p class="radar-hint">{$t('radar.noSystems')}</p>
  {:else}
    <div class="radar-list">
      {#each groups as g (g.key)}
        <div class="radar-group">
          <div class="radar-group-head">
            <span class="radar-group-name">{g.label}</span>
            <span class="radar-group-count">{g.list.length}</span>
          </div>
          {#if g.key === 'adsb' && g.list.length === 0 && noAdsbSource}
            <p class="radar-empty">{$t('radar.noActiveSource')}</p>
            <div class="radar-jump">
              {#if compact}<Button variant="standard" size="sm" onclick={showAdsbSources}>{$t('radar.showSources')}</Button>{/if}
              {#if catalogFeeds.length === 0}<Button variant="standard" size="sm" icon="settings" onclick={openCatalogSettings}>{$t('radar.openSettings')}</Button>{/if}
            </div>
          {:else if g.list.length === 0}
            <p class="radar-empty">{$t('radar.noContacts')}</p>
          {:else}
            <!-- Info view caps ADS-B to the nearest COMPACT_ADSB_MAX (sorted by distance). -->
            {@const rows = compact && g.key === 'adsb' ? g.list.slice(0, COMPACT_ADSB_MAX) : g.list}
            {#each rows as v (v.id)}
              <div
                class="radar-row"
                class:compact
                class:selected={$radarSelection === v.id}
                class:centred={centredId === v.id}
                role="button"
                tabindex="0"
                onclick={() => pickRow(v)}
                onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pickRow(v); } }}
              >
                <span class="r-call">{label(v)}</span>
                {#if !compact}
                  <span class="r-type" title={v.system === 'formationFlight' ? $t('radar.linkQuality') : (v.category ?? '')}>
                    {v.system === 'formationFlight' ? ffLq(v.signal) : categoryAbbrev(v.category)}
                  </span>
                {/if}
                <span class="r-dist">{fmtDist(v.distanceM)}</span>
                <span class="r-brg">{fmtBrg(v.bearingDeg)}</span>
                <span class="r-alt">{fmtAlt(v.altM)}</span>
                {#if !compact}
                  <span class="r-spd">{fmtSpeed(v.groundSpeedMs)}</span>
                  <span class="r-age">{fmtAge(v.lastSeenMs)}</span>
                {/if}
              </div>
            {/each}
          {/if}
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

<style>
  .radar-hint { color: #949494; font-size: 12px; line-height: 1.5; margin: 4px 2px; }


  /* ── ADS-B sources pane ── */
  .src-block { display: flex; flex-direction: column; gap: 4px; }
  .src-row { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 3px 2px; }
  .src-subrow { padding-left: 14px; }
  .src-head { color: #949494; font-size: 11px; text-transform: uppercase; letter-spacing: 0.4px; margin: 8px 2px 2px; }
  .src-label { color: #cdd6da; font-size: 12px; }
  .src-info { margin-left: 5px; color: #6f96a6; cursor: help; font-size: 11px; }
  .src-info:hover { color: #37a8db; }
  .src-row-right { display: flex; align-items: center; gap: 8px; }
  .src-name { flex: 1; color: #e0e0e0; font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .src-stat {
    flex-shrink: 0;
    min-width: 22px;
    height: 18px;
    padding: 0 6px;
    border-radius: 9px;
    font-size: 11px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .src-stat.ok { background: rgba(89, 170, 41, 0.2); color: #7ed957; border: 1px solid #59aa29; }
  .src-stat.err { background: rgba(212, 0, 0, 0.2); color: #ff6b6b; border: 1px solid #d40000; }
  .src-select {
    height: 28px;
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
  }
  .src-card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px;
    margin-bottom: 6px;
    border: 1px solid #444;
    border-radius: 5px;
    background: rgba(255, 255, 255, 0.03);
  }
  .src-card-head { display: flex; align-items: center; gap: 6px; }
  .src-input {
    box-sizing: border-box;
    width: 100%;
    height: 28px;
    padding: 0 8px;
    background: #434343;
    border: 1px solid #555;
    border-radius: 4px;
    color: #e0e0e0;
    font-size: 12px;
    font-family: 'Segoe UI', Tahoma, sans-serif;
  }
  .src-input-name { flex: 1; font-weight: 600; }
  .src-sub { color: #949494; font-weight: 400; }
  .src-off .src-name { opacity: 0.45; }
  .src-note { color: #949494; font-size: 11px; font-style: italic; margin: -2px 2px 2px; }
  .src-link { background: none; border: none; padding: 0; color: #37a8db; font-size: 11px; cursor: pointer; font-family: inherit; }
  .src-link:hover { text-decoration: underline; }
  .radar-jump { display: flex; gap: 6px; margin: 0 4px 6px; }

  .radar-list { display: flex; flex-direction: column; gap: 10px; }
  .radar-group { display: flex; flex-direction: column; gap: 2px; }
  .radar-group-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 2px 4px;
    border-bottom: 1px solid #3a3a3a;
    margin-bottom: 2px;
  }
  .radar-group-name { color: #37a8db; font-weight: 600; font-size: 12px; letter-spacing: 0.3px; }
  .radar-group-count {
    color: #c7dfe8;
    font-variant-numeric: tabular-nums;
    background: rgba(55, 168, 219, 0.15);
    border-radius: 8px;
    padding: 0 7px;
    font-size: 11px;
  }
  .radar-empty { color: #6f6f6f; font-size: 11px; font-style: italic; margin: 2px 4px 6px; }

  .radar-row {
    display: grid;
    /* call · type · dist · brg · alt · spd · age — age is narrow (secs are ≤2 digits). */
    grid-template-columns: 1.25fr 0.55fr 0.85fr 0.6fr 0.95fr 0.9fr 0.42fr;
    gap: 6px;
    align-items: center;
    padding: 7px 4px;
    border-radius: 4px;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .radar-row:nth-child(even) { background: rgba(255, 255, 255, 0.03); }
  .radar-row { cursor: pointer; text-align: left; }
  .radar-row:hover { background: rgba(55, 168, 219, 0.12); }
  .radar-row.selected { background: rgba(55, 168, 219, 0.22); box-shadow: inset 0 0 0 1px #37a8db; }
  .radar-row.selected.centred { box-shadow: none; }
  /* Info view: call · dist · brg · alt — dist + alt wide enough for 4-digit km / >10 000 m (no wrap). */
  .radar-row.compact { grid-template-columns: 1.15fr 1.1fr 0.55fr 1.1fr; }
  .r-call { color: #e8e8e8; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .r-type { color: #8fb4c5; font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .r-dist, .r-brg, .r-alt, .r-spd, .r-age { color: #b8b8b8; text-align: right; white-space: nowrap; }

  .src-row.disabled .src-label { opacity: 0.45; }

  /* ── Map tab: altitude colour legend (horizontal) ── */
  .rt-legend { padding: 4px 2px 2px; }
  .rt-legend-bar { position: relative; height: 14px; border-radius: 3px; border: 1px solid #272727; }
  /* UAV-altitude marker (Δ = 0) tick at 20% of the bar. */
  .rt-legend-tick { position: absolute; top: -2px; bottom: -2px; width: 2px; background: #fff; box-shadow: 0 0 2px #000; transform: translateX(-50%); }
  .rt-legend-labels { position: relative; height: 14px; margin-top: 2px; color: #b8b8b8; font-size: 11px; }
  .rt-legend-labels span { position: absolute; white-space: nowrap; }
  .rt-l-left { left: 0; }
  .rt-l-right { right: 0; }
  .rt-l-level { transform: translateX(-50%); color: #d98fe0; font-weight: 600; }
</style>
