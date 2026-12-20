<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<script lang="ts" module>
  import type { FlightSummary } from '$lib/stores/flightlogTypes';

  /** Source and link marks in front of a flight's date: ◈ imported log, ◉ log + live, 🔗 linked. */
  export function flightListMarker(f: FlightSummary): string {
    let marker = '';
    if (f.source === 'blackbox') marker = '◈ ';
    else if (f.source === 'both') marker = '◉ ';
    if (f.linked_flight_id) marker += '🔗 ';
    return marker;
  }
</script>

<script lang="ts">
  // A flight as one clickable row in the look of the logbook tree's rows, led by its location: for the
  // lists of linked flights (vehicle, battery and mission pages).
  import { t } from 'svelte-i18n';
  import { formatDurationSec, formatFlightDateTime, flightTzLabel } from '$lib/stores/flightlog';

  let { flight, title = '', onclick }: { flight: FlightSummary; title?: string; onclick: () => void } = $props();
</script>

<button class="fr" {title} {onclick}>
  <div class="fr-title">
    {flightListMarker(flight)}{flight.location_name || $t('logbook.unknownLocation')}
    <span class="fr-tz">{flightTzLabel(flight.utc_offset_min)}</span>
    <span class="fr-id">#{flight.id}</span>
  </div>
  <div class="fr-meta">
    <span>{flight.craft_name || $t('logbook.unnamedCraft')}</span>
    <span>{formatFlightDateTime(flight.start_time, flight.utc_offset_min)}</span>
    <span>{formatDurationSec(flight.duration_sec)}</span>
  </div>
</button>

<style>
  .fr {
    display: block;
    width: 100%;
    box-sizing: border-box;
    margin-bottom: 4px;
    padding: 8px 6px;
    background: #383838;
    border: 1px solid #555;
    border-radius: 4px;
    color: #ddd;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .fr:hover { border-color: #37a8db; }
  .fr-title { font-size: 12px; font-weight: 600; color: #fff; }
  .fr-tz { margin-left: 2px; font-size: 10px; font-weight: 400; color: #949494; }
  .fr-id { margin-left: 4px; font-size: 10px; font-weight: 400; color: #777; }
  .fr-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    margin-top: 2px;
    font-size: 10px;
    color: #aaa;
  }
</style>
