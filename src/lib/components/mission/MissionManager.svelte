<!--
  SPDX-License-Identifier: GPL-3.0-or-later
  Copyright (C) 2026 Marc Hoffmann (b14ckyy)
-->

<!-- MissionManager.svelte
     Mission library on the panel framework (docs/active/PANEL_FRAMEWORK.md): its own PanelShell
     (compact ↔ advanced 1:2) — grouped mission list in the main field, mission detail (preview
     map · name/notes · stats · linked flights) in the detail field. Opened from the mission
     planner's "Mission Manager" toggle.
-->
<script lang="ts">
  import { t, locale } from 'svelte-i18n';
  import { get } from 'svelte/store';
  import { open } from '$lib/helpers/fileDialog';
  import { invoke } from '@tauri-apps/api/core';
  import { settings } from '$lib/stores/settings';
  import {
    missionDbList, missionDbFlights, missionDbDelete, missionDbSetMeta,
    missionExportFileFromJson, missionFileWrite, missionDbGeocode, missionDbSave,
  } from '$lib/stores/flightlog';
  import type { LibraryMission, FlightSummary } from '$lib/stores/flightlogTypes';
  import { serializeWaypointFile, wplHome } from '$lib/stores/missionArdupilot';
  import {
    mission, missionModified, missionLoadLibrary, loadedMissionId, markMissionSynced, markAllMissionsSynced,
    missionLoadFile, applyMissionLaunchDefault, missionSetSize, getTotalWpCount, hashWaypoints,
    combinedMissionWaypoints, type Waypoint,
  } from '$lib/stores/mission';
  import {
    arduMission, arduSelectedWpIndex, arduLoadedMissionId, markArduMissionSynced, arduClearUndoHistory,
    parseWaypoints, parsePlanFile, planFirmwareTarget, planVehicleClass, knownVehicleClass, setArduVehicleClass,
    arduVehicleClass, type ArduWaypoint,
  } from '$lib/stores/missionArdupilot';
  import { frameMissionOnMap } from '$lib/stores/mapCamera';
  import { requestMapAccess } from '$lib/stores/panelYield';
  import { tick, untrack } from 'svelte';
  import {
    autopilotSystem, autopilotLocked, setAutopilotSystem, confirmSystemSwitch,
    pendingSystemSwitch, type AutopilotSystem,
  } from '$lib/stores/autopilotContext';
  import { missionManagerSelectedId, requestOpenFlightId, missionLibraryRevision } from '$lib/stores/missionManager';
  import { buildMissionInput, findLibraryMission } from '$lib/helpers/missionLibrary';
  import { importMissionFile } from '$lib/helpers/missionFile';
  import { exportFile, fileSafeName } from '$lib/helpers/exportFile';
  import type { VehicleClass } from '$lib/helpers/arduCommandCatalog';
  import { openFilters, missionFileKind } from '$lib/helpers/fileFilters';
  import { buildArduMissionInput, findArduLibraryMissionId } from '$lib/helpers/missionLibraryArdu';
  import { convertAltitude, convertDistance, formatConverted } from '$lib/utils/units';
  import PanelShell, { type PanelVariant } from '$lib/components/panel/PanelShell.svelte';
  import Button from '$lib/components/panel/Button.svelte';
  import LinkedFlights from '$lib/components/logbook/LinkedFlights.svelte';
  import { withoutPairPartners } from '$lib/helpers/flightlogHelpers';
  import ConfirmDialog from '$lib/components/ConfirmDialog.svelte';
  import MissionPreviewMap from '$lib/components/mission/MissionPreviewMap.svelte';

  let { onBack }: { onBack: () => void } = $props();

  let ui = $derived($settings.interface);
  let confirmDialog: ReturnType<typeof ConfirmDialog>;

  let missions = $state<LibraryMission[]>([]);
  let linkedFlights = $state<FlightSummary[]>([]);
  // Location groups open on request: a long library opens as a list of places.
  let expanded = $state<Set<string>>(new Set());
  let statusMessage = $state('');
  // A result that worked is confirmed in green, a refusal or failure in amber (as in the mission panel).
  let statusOk = $state(false);
  function setStatus(text: string, ok = false) { statusOk = ok; statusMessage = text; }
  // Auto-clear the transient status line after 10s — persistent state is shown elsewhere.
  $effect(() => {
    if (!statusMessage) return;
    const id = setTimeout(() => { statusMessage = ''; }, 10000);
    return () => clearTimeout(id);
  });
  let nameDraft = $state('');
  let notesDraft = $state('');

  const UNKNOWN = ''; // sorts first; rendered as the localized "unknown" label

  let selected = $derived(missions.find((m) => m.id === $missionManagerSelectedId) ?? null);
  const variant = $derived<PanelVariant>(selected != null ? 'advanced' : 'compact');

  // ── Format filter (shown only when the library holds ≥2 mission formats) ──────────
  // Starts on the editor's system and follows a system switch; a manual choice holds until the next one.
  let formatFilter = $state<string>(get(autopilotSystem));
  $effect(() => {
    const sys = $autopilotSystem;
    untrack(() => { formatFilter = sys; });
  });

  /** Distinct formats present in the library, ordered INAV → ArduPilot → PX4 → other. */
  let presentFormats = $derived.by(() => {
    const set = new Set<string>();
    for (const m of missions) set.add(m.format || 'inav');
    const order = ['inav', 'ardupilot', 'px4'];
    const rank = (f: string) => { const i = order.indexOf(f); return i < 0 ? 99 : i; };
    return [...set].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
  });

  // A filter no entry answers (none of that system, or its last one deleted) falls back to "all"; not before
  // the list is read.
  $effect(() => {
    if (missions.length > 0 && formatFilter !== 'all' && !presentFormats.includes(formatFilter)) formatFilter = 'all';
  });

  let filteredMissions = $derived(
    formatFilter === 'all' ? missions : missions.filter((m) => (m.format || 'inav') === formatFilter),
  );

  /** Preview aspect ratio (width / height) = the mission's geographic bbox aspect. */
  let previewAspect = $derived.by(() => {
    const m = selected;
    if (!m || m.bndbox_min_lat == null || m.bndbox_min_lon == null || m.bndbox_max_lat == null || m.bndbox_max_lon == null) return 1.6;
    const meanLat = ((m.bndbox_min_lat + m.bndbox_max_lat) / 2) * Math.PI / 180;
    const lonSpan = Math.max(1e-9, (m.bndbox_max_lon - m.bndbox_min_lon) * Math.cos(meanLat));
    const latSpan = Math.max(1e-9, m.bndbox_max_lat - m.bndbox_min_lat);
    return Math.min(3, Math.max(1, lonSpan / latSpan));
  });

  /** Missions in an INAV entry (a set stores several, each ending on its terminator); 1 otherwise. */
  function setSize(m: LibraryMission): number {
    if (formatToSystem(m.format) !== 'inav') return 1;
    try { return missionSetSize(JSON.parse(m.waypoints_json)); } catch { return 1; }
  }
  let selectedSetSize = $derived(selected ? setSize(selected) : 1);

  function dbPath(): string { return get(settings).flightLogDbPath; }
  function lang(): string { return get(locale) ?? 'en'; }

  /** Group missions by location_name (missions without one go to the Unknown group). */
  let groups = $derived.by(() => {
    const map = new Map<string, LibraryMission[]>();
    for (const m of filteredMissions) {
      const key = groupKey(m);
      const arr = map.get(key);
      if (arr) arr.push(m);
      else map.set(key, [m]);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  });

  async function reload() {
    try {
      missions = await missionDbList(dbPath());
    } catch (e) {
      setStatus($t('missionMgr.loadFailed', { values: { error: String(e) } }));
    }
  }

  async function loadDetails(id: number) {
    const m = missions.find((x) => x.id === id);
    nameDraft = m?.name ?? '';
    notesDraft = m?.notes ?? '';
    try {
      linkedFlights = await missionDbFlights(id, dbPath());
    } catch {
      linkedFlights = [];
    }
    if (m && !m.location_name) {
      const name = await missionDbGeocode(id, lang(), dbPath()).catch(() => null);
      if (name) await reload();
    }
  }

  function select(id: number) {
    missionManagerSelectedId.set(id);
    void loadDetails(id);
  }

  function toggleGroup(key: string) {
    const n = new Set(expanded);
    if (n.has(key)) n.delete(key); else n.add(key);
    expanded = n;
  }

  const groupKey = (m: LibraryMission) => (m.location_name?.trim() ? m.location_name.trim() : UNKNOWN);
  // The selected entry's place opens when the selection or its place changes, not at every reload: a group
  // closed by hand stays closed.
  const selectedPlace = $derived(selected ? `${selected.id}\u0000${groupKey(selected)}` : '');
  $effect(() => {
    if (!selectedPlace) return;
    untrack(() => {
      const key = selected ? groupKey(selected) : null;
      if (key != null && !expanded.has(key)) expanded = new Set(expanded).add(key);
    });
  });

  /** An imported entry in view: a filter on another system widens to all, its group opens (also when it is
   *  the entry selected already, which the effect above does not see). */
  function showEntry(id: number) {
    const m = missions.find((x) => x.id === id);
    if (!m) return;
    if (formatFilter !== 'all' && (m.format || 'inav') !== formatFilter) formatFilter = 'all';
    const key = groupKey(m);
    if (!expanded.has(key)) expanded = new Set(expanded).add(key);
    select(id);
  }

  async function saveMeta() {
    const id = get(missionManagerSelectedId);
    if (id == null) return;
    try {
      await missionDbSetMeta(id, nameDraft.trim(), notesDraft.trim() || null, dbPath());
      await reload();
      setStatus($t('missionMgr.saved'), true);
    } catch (e) {
      setStatus($t('missionMgr.saveFailed', { values: { error: String(e) } }));
    }
  }

  /** The autopilot system a library mission belongs to (its DB `format` → active-system enum). */
  function formatToSystem(fmt: string): AutopilotSystem {
    return fmt === 'ardupilot' || fmt === 'px4' ? (fmt as AutopilotSystem) : 'inav';
  }

  function sameFamily(a: AutopilotSystem, b: AutopilotSystem): boolean {
    return (a === 'ardupilot' || a === 'px4') && (b === 'ardupilot' || b === 'px4');
  }

  /** Short badge label for a non-INAV mission format. */
  function formatBadge(fmt: string): string {
    if (fmt === 'ardupilot') return 'ArduPilot';
    if (fmt === 'px4') return 'PX4';
    return fmt.toUpperCase();
  }

  /** Readable name for an autopilot system (switch-dialog message). */
  function systemLabel(sys: AutopilotSystem): string {
    if (sys === 'ardupilot') return 'ArduPilot';
    if (sys === 'px4') return 'PX4';
    return 'INAV';
  }

  /** Cross-format guard: switch the active editor to the system the mission belongs to. INAV and
   *  ArduPilot keep separate stores, so the switch never destroys data — the user chooses whether to
   *  keep the current editor's mission in memory or discard it. Returns false if blocked (FC locked
   *  to another system) or cancelled. */
  async function ensureSystemForFormat(targetSys: AutopilotSystem): Promise<boolean> {
    const cur = get(autopilotSystem);
    if (cur === targetSys) return true;
    if (get(autopilotLocked)) {
      setStatus($t('missionMgr.systemLocked'));
      return false;
    }
    const curHasMission = cur === 'inav'
      ? get(mission).waypoints.length > 0
      : get(arduMission).length > 0;
    let action: 'keep' | 'clear' = 'keep';
    if (curHasMission && !sameFamily(cur, targetSys)) {
      const ans = await confirmDialog.show({
        title: $t('mission.systemSwitchTitle'),
        message: $t('mission.systemSwitchChooseBody', { values: { from: systemLabel(cur) } }),
        buttons: [
          { label: $t('mission.switchClear'), value: 'clear', danger: true },
          { label: $t('mission.switchKeep'), value: 'keep', primary: true },
        ],
      });
      if (ans == null) return false;
      action = ans as 'keep' | 'clear';
    }
    setAutopilotSystem(targetSys);
    // setAutopilotSystem defers a cross-family switch to a pending request when the source has a
    // mission — resolve it synchronously here with the user's choice (no global dialog flashes).
    if (get(pendingSystemSwitch)) confirmSystemSwitch(action);
    return get(autopilotSystem) === targetSys;
  }

  async function loadToMap(m: LibraryMission) {
    const targetSys = formatToSystem(m.format);
    const curSys = get(autopilotSystem);
    const size = setSize(m);

    if (targetSys === curSys) {
      // Same system: warn before discarding unsaved changes in the active editor. A set replaces every
      // slot, so anything on the map counts — unless it is this very entry, unchanged.
      const replacesAll = size > 1 && getTotalWpCount() > 0
        && hashWaypoints(combinedMissionWaypoints()) !== hashWaypoints(JSON.parse(m.waypoints_json));
      const dirty = curSys === 'inav'
        ? (get(missionModified) && get(mission).waypoints.length > 0) || replacesAll
        : (get(arduMission).length > 0 && get(arduLoadedMissionId) !== m.id);
      if (dirty) {
        const ans = await confirmDialog.show({
          title: $t('missionMgr.replaceTitle'),
          message: replacesAll
            ? $t('missionMgr.replaceSetMsg', { values: { count: String(size) } })
            : $t('missionMgr.replaceMsg'),
          buttons: [{ label: $t('missionMgr.replaceYes'), value: 'replace', primary: true }],
        });
        if (ans !== 'replace') return;
      }
    } else if (!(await ensureSystemForFormat(targetSys))) {
      return;
    }

    try {
      if (targetSys === 'inav') {
        const loaded = await missionLoadLibrary(JSON.parse(m.waypoints_json));
        loadedMissionId.set(m.id);
        // Launch/home reference (REL altitude + 3D-preview): UAV HOME → the DB-saved home → WP1.
        applyMissionLaunchDefault(
          loaded,
          m.home_lat != null && m.home_lon != null ? { lat: m.home_lat, lng: m.home_lon } : undefined,
          true, // fresh load → reset to this mission's home/first-WP, don't keep the previous launch
        );
      } else {
        const wps = JSON.parse(m.waypoints_json) as ArduWaypoint[];
        // The class the mission was planned for; ignored while connected (the FC decides then).
        const cls = knownVehicleClass(m.vehicle_class);
        if (cls) setArduVehicleClass(cls);
        arduMission.set(wps);
        arduSelectedWpIndex.set(-1);
        arduLoadedMissionId.set(m.id);
        arduClearUndoHistory();
        markArduMissionSynced('db', wps);
      }
      frameMissionOnMap(); // standalone library load → frame the mission (not a replay-linked attach)
      onBack();
      // After the manager's wide shell is gone: the request measures the panel that is left.
      await tick();
      requestMapAccess();
    } catch (e) {
      setStatus($t('missionMgr.loadToMapFailed', { values: { error: String(e) } }));
    }
  }

  /** The counter tells entries apart whose FILE names would be equal (same system, same name once the
   *  characters a file system refuses are gone). */
  function exportFileName(m: LibraryMission): string {
    const sys = m.format === 'ardupilot' ? 'AP' : m.format === 'px4' ? 'PX' : 'IN';
    const name = fileSafeName(m.name, 'mission');
    const twins = missions
      .filter((x) => fileSafeName(x.name, 'mission') === name && (x.format || 'inav') === (m.format || 'inav'))
      .sort((x, y) => x.id - y.id);
    const counter = twins.length > 1 ? `_${twins.findIndex((x) => x.id === m.id) + 1}` : '';
    return `${name}_${sys}${counter}`;
  }

  const isMavFormat = (m: LibraryMission) => m.format === 'ardupilot' || m.format === 'px4';
  const platformExt = (m: LibraryMission) => (isMavFormat(m) ? 'waypoints' : 'mission');

  /** `kmission` carries the whole entry incl. data of a newer Kite; the platform format only the waypoints. */
  async function exportMission(m: LibraryMission, kind: 'kmission' | 'platform') {
    try {
      const isMav = isMavFormat(m);
      const ext = kind === 'kmission' ? 'kmission' : platformExt(m);
      const path = await exportFile({
        title: $t('missionMgr.exportTitle'),
        name: `${kind === 'kmission' ? exportFileName(m) : fileSafeName(m.name, 'mission')}.${ext}`,
        filters: [{ name: kind === 'kmission' ? $t('missionMgr.kmissionFilter') : isMav ? 'Waypoints' : 'Mission', extensions: [ext] }],
        write: async (p) => {
          if (kind === 'kmission') {
            await missionFileWrite(p, m.id, dbPath());
          } else if (isMav) {
            const wps = JSON.parse(m.waypoints_json) as ArduWaypoint[];
            await invoke<void>('write_text_file', { path: p, content: serializeWaypointFile(wps, wplHome(wps, null)) });
          } else {
            // Library numbering may restart per mission; a `.mission` file numbers through.
            const wps = (JSON.parse(m.waypoints_json) as Waypoint[]).map((w, i) => ({ ...w, number: i + 1 }));
            await missionExportFileFromJson(p, JSON.stringify(wps));
          }
        },
      });
      if (!path) return;
      setStatus($t('missionMgr.exported'), true);
    } catch (e) {
      setStatus($t('missionMgr.exportFailed', { values: { error: String(e) } }));
    }
  }

  async function deleteMission(m: LibraryMission) {
    const count = withoutPairPartners(linkedFlights).length;
    const ans = await confirmDialog.show({
      title: $t('missionMgr.deleteTitle'),
      message: count > 0
        ? $t('missionMgr.deleteMsgLinked', { values: { count: String(count) } })
        : $t('missionMgr.deleteMsg'),
      buttons: [{ label: $t('missionMgr.deleteYes'), value: 'delete', danger: true }],
    });
    if (ans !== 'delete') return;
    try {
      await missionDbDelete(m.id, dbPath());
      if (get(missionManagerSelectedId) === m.id) { missionManagerSelectedId.set(null); linkedFlights = []; }
      await reload();
      setStatus($t('missionMgr.deleted'), true);
    } catch (e) {
      setStatus($t('missionMgr.deleteFailed', { values: { error: String(e) } }));
    }
  }

  /** After a file is loaded onto the map, ask whether to also save it to the library. */
  async function importMission(loadedWps: Waypoint[], suggestedName: string) {
    const markDb = () => (missionSetSize(loadedWps) > 1 ? markAllMissionsSynced('db') : markMissionSynced('db'));
    const entry = await findLibraryMission(loadedWps, dbPath()).catch(() => null);
    const existingId = entry?.id ?? null;
    // An entry with AGL waypoints is shown in its own form: left in the file's AMSL form, an overwrite
    // would turn the entry into it.
    const adoptEntry = async () => {
      if (!entry) return;
      if (!entry.sameForm) await missionLoadLibrary(entry.waypoints);
      loadedMissionId.set(entry.id);
      markDb();
    };
    const ans = await confirmDialog.show({
      title: $t('missionMgr.importTitle'),
      message: $t('missionMgr.importMsg'),
      buttons: [
        { label: $t('missionMgr.importMapOnly'), value: 'map' },
        { label: $t('missionMgr.importDb'), value: 'db', primary: true },
      ],
    });
    if (ans == null) return;
    if (ans === 'db') {
      let id = existingId;
      if (id != null) {
        await adoptEntry();
      } else {
        const input = await buildMissionInput(loadedWps, { name: suggestedName });
        id = await missionDbSave(input, dbPath());
        loadedMissionId.set(id);
        markDb();
        void missionDbGeocode(id, lang(), dbPath()).catch(() => {});
      }
      await reload();
      showEntry(id);
      setStatus($t('missionMgr.imported'), true);
    } else {
      await adoptEntry();
      setStatus($t('missionMgr.loadedToMap'), true);
    }
  }

  async function importArduMission(wps: ArduWaypoint[], suggestedName: string, system: 'ardupilot' | 'px4' = 'ardupilot', vehicleClass: VehicleClass | null = null) {
    // The class the entry would be saved with (the file's, or unknown); a file without one may also be an
    // entry saved with the editor's class.
    const find = (cls: VehicleClass | null) => findArduLibraryMissionId(wps, dbPath(), system, cls).catch(() => null);
    const existingId = (await find(vehicleClass)) ?? (vehicleClass == null ? await find(get(arduVehicleClass)) : null);
    const ans = await confirmDialog.show({
      title: $t('missionMgr.importTitle'),
      message: $t('missionMgr.importMsg'),
      buttons: [
        { label: $t('missionMgr.importMapOnly'), value: 'map' },
        { label: $t('missionMgr.importDb'), value: 'db', primary: true },
      ],
    });
    if (ans == null) return;
    if (ans === 'db') {
      let id = existingId;
      if (id == null) {
        const input = await buildArduMissionInput(wps, { name: suggestedName, format: system, vehicleClass });
        id = await missionDbSave(input, dbPath());
        void missionDbGeocode(id, lang(), dbPath()).catch(() => {});
      }
      await reload();
      showEntry(id);
      setStatus($t('missionMgr.imported'), true);
    } else {
      // ArduPilot and PX4 share the editor: with a vehicle of the other one connected the plan still loads.
      const locked = get(autopilotLocked) && sameFamily(get(autopilotSystem), system);
      if (!locked && !(await ensureSystemForFormat(system))) return;
      if (vehicleClass) setArduVehicleClass(vehicleClass);
      arduMission.set(wps);
      arduSelectedWpIndex.set(-1);
      arduLoadedMissionId.set(existingId);
      arduClearUndoHistory();
      setStatus($t('missionMgr.loadedToMap'), true);
    }
  }

  /** A file with several missions replaces every tab: ask when other tabs hold waypoints. */
  const confirmReplaceAll = async (count: number) => (await confirmDialog.show({
    title: $t('missionMgr.replaceTitle'),
    message: $t('missionMgr.replaceSetMsg', { values: { count: String(count) } }),
    buttons: [{ label: $t('missionMgr.replaceYes'), value: 'replace', primary: true }],
  })) === 'replace';

  async function handleImportButton() {
    try {
      const path = await open({ title: $t('missionMgr.openTitle'), multiple: false, filters: openFilters('Mission', ['kmission', 'mission', 'waypoints', 'txt', 'plan']) });
      if (!path || typeof path !== 'string') return;
      // The name as the user sees it: an Android document URI need not contain it.
      const fileName = await invoke<string>('file_display_name', { path });
      const stem = fileName.replace(/\.[^.]+$/, '');
      const readText = () => invoke<string>('read_text_file', { path });
      const kind = await missionFileKind(fileName, readText);
      if (kind == null) { setStatus($t('missionMgr.unknownFile')); return; }
      if (kind === 'kmission') {
        const res = await importMissionFile(path, dbPath(), (o) => confirmDialog.show(o), (key) => $t(key));
        if (!res) return;
        await reload();
        showEntry(res.id);
        setStatus($t(res.added ? 'missionMgr.imported' : 'mission.saveLibAlready'), res.added);
      } else if (kind === 'plan') {
        // The plan names its firmware: a PX4 plan must not be forced onto the ArduPilot tab (locked while a
        // PX4 vehicle is connected).
        const text = await readText();
        await importArduMission(parsePlanFile(text), stem || autoName(), planFirmwareTarget(text), planVehicleClass(text));
      } else if (kind === 'waypoints') {
        await importArduMission(parseWaypoints(await readText()), stem || autoName());
      } else {
        const wps = await missionLoadFile(path, confirmReplaceAll);
        if (wps) await importMission(wps, stem || autoName());
      }
    } catch (e) {
      setStatus($t('missionMgr.importFailed', { values: { error: String(e) } }));
    }
  }

  function autoName(): string {
    const d = new Date();
    const p = (n: number) => String(n).padStart(2, '0');
    return `New Mission - ${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
  }

  // No DOM drop zone: with Tauri's dragDropEnabled file drops arrive as the native `tauri://drag-drop`
  // event, routed in +page.svelte.

  // ── Formatters ─────────────────────────────────────────────────────
  function fmtDist(m: number | null): string {
    if (m == null) return '—';
    const c = convertDistance(m, ui.distanceUnit);
    return formatConverted(c, c.unit === 'm' || c.unit === 'ft' ? 0 : 1);
  }
  function fmtAlt(m: number | null): string {
    if (m == null) return '—';
    return formatConverted(convertAltitude(m, ui.altitudeUnit), 1);
  }
  /** Jump to a flight in the Logbook (request handled by +page). */
  function openFlight(id: number) {
    requestOpenFlightId.set(id);
  }

  function autoResizeNotes(el: HTMLTextAreaElement, allowShrink = false) {
    const current = el.offsetHeight;
    el.style.height = 'auto';
    const extra = el.offsetHeight - el.clientHeight;
    const minH = allowShrink ? 44 : Math.max(44, current);
    el.style.height = Math.max(minH, Math.min(el.scrollHeight + extra, 140)) + 'px';
  }
  function notesAutoSize(el: HTMLTextAreaElement, _value: string) {
    autoResizeNotes(el, true);
    return { update() { autoResizeNotes(el, true); } };
  }

  // The library changed outside this panel (a `.kmission` dropped on the window).
  let seenRevision = get(missionLibraryRevision);
  $effect(() => {
    const rev = $missionLibraryRevision;
    if (rev === seenRevision) return;
    seenRevision = rev;
    void reload();
  });

  // Init once: load the list and restore any persisted selection.
  let didInit = false;
  $effect(() => {
    if (didInit) return;
    didInit = true;
    void (async () => {
      await reload();
      const id = get(missionManagerSelectedId);
      if (id != null && missions.some((m) => m.id === id)) await loadDetails(id);
      else if (id != null) missionManagerSelectedId.set(null);
    })();
  });
</script>

{#snippet toolbar()}
  <div class="mmv2-toolbtns">
    <Button variant="standard" icon="library" onclick={onBack}>← {$t('missionMgr.back')}</Button>
    <Button variant="data" icon="import" onclick={handleImportButton}>{$t('missionMgr.import')}</Button>
    {#if presentFormats.length >= 2}
      <select class="fmt-filter" bind:value={formatFilter} title={$t('missionMgr.filterByFormat')}>
        <option value="all">{$t('missionMgr.filterAll')}</option>
        {#each presentFormats as f}
          <option value={f}>{formatBadge(f)}</option>
        {/each}
      </select>
    {/if}
  </div>
{/snippet}

{#snippet body()}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="mmv2-dropzone">
    {#if statusMessage}<div class="mmv2-status" class:ok={statusOk}>{statusMessage}</div>{/if}
    {#if missions.length === 0}
      <div class="panel-empty">
        <span class="panel-empty-icon">🗂</span>
        <span>{$t('missionMgr.empty')}</span>
      </div>
    {:else}
      {#each groups as [key, items] (key)}
        <div class="tree-node">
          <button class="tree-toggle" onclick={() => toggleGroup(key)}>
            <span class="tree-caret">{expanded.has(key) ? '▾' : '▸'}</span>
            <span class="tree-label">{key === UNKNOWN ? $t('missionMgr.unknownLocation') : key}</span>
            <span class="tree-count">{items.length}</span>
          </button>
          {#if expanded.has(key)}
            <div class="tree-items">
              {#each items as m (m.id)}
                <div class="lib-item" class:selected={m.id === $missionManagerSelectedId}>
                  <button class="lib-item-main" onclick={() => select(m.id)}>
                    <div class="lib-item-title">{m.name || $t('missionMgr.unnamed')}</div>
                    <div class="lib-item-meta">
                      <span>{m.wp_count} WP</span>
                      <span>{fmtDist(m.total_distance_m)}</span>
                      <span class="fmt-badge">{formatBadge(m.format || 'inav')}</span>
                      {#if setSize(m) > 1}<span class="fmt-badge multi-badge">{$t('missionMgr.multiBadge')}</span>{/if}
                    </div>
                  </button>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/each}
    {/if}
  </div>
{/snippet}

{#snippet detailToolbar()}
  <div class="mmv2-detail-actions">
    <Button variant="data" icon="map" onclick={() => selected && loadToMap(selected)}>{$t('missionMgr.loadToMap')}</Button>
    <Button variant="data" icon="export" onclick={() => selected && exportMission(selected, 'platform')} title={selected ? `${$t('missionMgr.export')} .${platformExt(selected)}` : undefined}>{selected ? `.${platformExt(selected)}` : ''}</Button>
    <Button variant="data" icon="export" onclick={() => selected && exportMission(selected, 'kmission')} title={`${$t('missionMgr.export')} .kmission`}>{'.kmission'}</Button>
    <Button variant="danger" icon="delete" onclick={() => selected && deleteMission(selected)} title={$t('missionMgr.delete')} />
  </div>
{/snippet}

{#snippet detail()}
  {#if selected}
    {@const m = selected}
    <div class="mmv2-detail">
      {#if m.bndbox_min_lat != null}
        <div class="preview-wrap" style="aspect-ratio: {previewAspect};">
          {#key m.id}
            <MissionPreviewMap waypointsJson={m.waypoints_json} format={m.format} />
          {/key}
        </div>
      {/if}

      <label class="fld">
        <span class="fld-label">{$t('missionMgr.name')}</span>
        <input class="fld-input" type="text" bind:value={nameDraft} />
      </label>
      <label class="fld">
        <span class="fld-label">{$t('missionMgr.notes')}</span>
        <textarea
          class="fld-input fld-area"
          rows="2"
          bind:value={notesDraft}
          oninput={(e: Event) => autoResizeNotes(e.target as HTMLTextAreaElement)}
          use:notesAutoSize={notesDraft}
        ></textarea>
      </label>
      <div class="mmv2-save-row">
        <Button variant="data" icon="save" onclick={saveMeta}>{$t('missionMgr.saveMeta')}</Button>
      </div>

      <div class="fc-info-grid">
        {#if selectedSetSize > 1}
          <span class="fc-label">{$t('missionMgr.missions')}</span><span class="fc-value">{selectedSetSize}</span>
        {/if}
        <span class="fc-label">{$t('missionMgr.waypoints')}</span><span class="fc-value">{m.wp_count}</span>
        <span class="fc-label">{$t('missionMgr.distance')}</span><span class="fc-value">{fmtDist(m.total_distance_m)}</span>
        <span class="fc-label">{$t('missionMgr.altDiff')}</span><span class="fc-value">{fmtAlt(m.alt_diff_m)}</span>
        <span class="fc-label">{$t('missionMgr.altRange')}</span><span class="fc-value">{fmtAlt(m.min_alt_m)} … {fmtAlt(m.max_alt_m)}</span>
        <span class="fc-label">{$t('missionMgr.location')}</span><span class="fc-value">{m.location_name || $t('missionMgr.unknownLocation')}</span>
        <span class="fc-label">{$t('missionMgr.created')}</span><span class="fc-value">{new Date(m.created_at + 'Z').toLocaleString()}</span>
      </div>

      <div class="det-flights">
        <LinkedFlights
          flights={linkedFlights}
          levels={['location']}
          stateKey={`mission:${selected.id}`}
          rowTitle={$t('missionMgr.openFlight')}
          emptyText={$t('missionMgr.noFlights')}
          onopen={openFlight}
        />
      </div>
    </div>
  {/if}
{/snippet}

<div class="mmv2">
  <PanelShell {variant} title={$t('missionMgr.title')} {toolbar} {body} {detailToolbar} {detail} />
</div>

<ConfirmDialog bind:this={confirmDialog} />

<style>
  .mmv2-toolbtns { display: flex; align-items: center; gap: 6px; width: 100%; }
  /* Matches the framework form-control height (28px md button), like AutopilotSelect's .ap-select. */
  .fmt-filter { margin-left: auto; height: 28px; padding: 0 8px; font-size: 12px; color: #e0e0e0; background: #434343; border: 1px solid #555; border-radius: 4px; font-family: 'Segoe UI', Tahoma, sans-serif; cursor: pointer; }
  .fmt-filter:focus { outline: none; border-color: #37a8db; }

  .mmv2-detail-actions { display: flex; flex: 1; justify-content: flex-end; gap: 6px; flex-wrap: wrap; }


  .mmv2-dropzone { position: relative; min-height: 100%; }

  .panel-empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; padding: 40px 0; color: #555; font-size: 12px; }
  .panel-empty-icon { font-size: 28px; opacity: 0.4; }

  .tree-node { margin-bottom: 4px; }
  .tree-toggle { width: 100%; text-align: left; border: 1px solid #555; border-radius: 4px; background: #353535; color: #ddd; cursor: pointer; display: grid; grid-template-columns: 14px minmax(0, 1fr) auto; align-items: center; gap: 6px; padding: 7px 7px; font-size: 12px; font-weight: 600; }
  .tree-toggle:hover { border-color: #37a8db; }
  .tree-caret { color: #9cc6d9; font-size: 11px; line-height: 1; }
  .tree-label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tree-count { font-size: 10px; color: #8fb4c5; background: rgba(55, 168, 219, 0.12); border: 1px solid rgba(55, 168, 219, 0.32); border-radius: 999px; padding: 1px 6px; }
  .tree-items { margin-top: 4px; margin-left: 12px; }

  .lib-item { display: flex; align-items: stretch; width: calc(100% - 12px); border: 1px solid #555; border-radius: 4px; background: #383838; color: #ddd; margin-bottom: 4px; }
  .lib-item:hover { border-color: #37a8db; }
  .lib-item.selected { border-color: #37a8db; background: rgba(55, 168, 219, 0.18); }
  .lib-item-main { flex: 1 1 auto; min-width: 0; text-align: left; padding: 8px 6px; background: transparent; border: 0; color: inherit; font: inherit; cursor: pointer; }
  .lib-item-title { font-size: 12px; color: #fff; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .lib-item-meta { margin-top: 2px; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 10px; font-size: 10px; color: #aaa; }
  .multi-badge { color: #e8c98a; background: rgba(245, 166, 35, 0.14); border-color: rgba(245, 166, 35, 0.4); }
  .fmt-badge { font-size: 9px; font-weight: 600; color: #9cc6d9; background: rgba(55, 168, 219, 0.14); border: 1px solid rgba(55, 168, 219, 0.34); border-radius: 999px; padding: 0 6px; text-transform: uppercase; letter-spacing: 0.4px; }

  .mmv2-detail { display: flex; flex-direction: column; gap: 10px; overflow-anchor: none; }
  .preview-wrap { width: 100%; max-height: 300px; flex-shrink: 0; overflow: hidden; border-radius: 4px; }
  .mmv2-save-row { display: flex; }

  .fld { display: block; }
  .fld-label { display: block; font-size: 11px; font-weight: 600; color: #949494; text-transform: uppercase; letter-spacing: 0.04em; margin-bottom: 3px; }
  .fld-input { box-sizing: border-box; width: 100%; padding: 5px 7px; font-size: 12px; color: #e0e0e0; background: #1f1f1f; border: 1px solid #444; border-radius: 4px; font-family: 'Segoe UI', Tahoma, sans-serif; }
  .fld-input:focus { outline: none; border-color: #37a8db; }
  .fld-area { resize: vertical; }

  .fc-info-grid { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 6px 10px; font-size: 12px; }
  .fc-label { color: #949494; }
  .fc-value { color: #e0e0e0; font-weight: 600; overflow-wrap: anywhere; }

  .det-flights { border-top: 1px solid #333; padding-top: 8px; }


  /* The look of the mission panel's banners; stays in view while the list scrolls. */
  .mmv2-status {
    position: sticky; top: 0; z-index: 1; margin-bottom: 4px; padding: 4px 8px; font-size: 11.5px; font-weight: 600; border-radius: 4px;
    color: #f5a623; background: rgb(60, 50, 34); border: 1px solid rgba(245, 166, 35, 0.45);
  }
  .mmv2-status.ok { color: #8fd45f; background: rgb(40, 54, 34); border-color: rgba(89, 170, 41, 0.55); }
</style>
