// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Golden-master entry, bundled and run by mission-golden.mjs (which also normalises the numbers).
// Pure functions here; what drives the stores is in mission-golden-stores.ts and runs after them.

import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import {
  ALT_MODE_AGL, WP_FLAG_LAST, WpAction, altFromM, altToM, fromDeg, hasLocation, hashWaypoints, isModifier,
  combineMissions, missionSetSize, normalizeSlot, splitMultiMission, toDeg, type Waypoint,
} from '$lib/stores/mission';
import {
  detectVehicleClass, groupArduMission, groupEndIndex, knownVehicleClass, missionForUpload, moveArduGroup,
  parsePlanFile, parseWaypoints, planFirmwareTarget, planHomePosition, planVehicleClass,
  serializeWaypointFile, serializeWaypoints, waypointsHomePosition, wplHome,
  type ArduWaypoint, type WplHome,
} from '$lib/stores/missionArdupilot';
import {
  arduMissionContentHash, buildArduMissionInput, computeArduMissionMetadata, computeArduMissionStats,
} from '$lib/helpers/missionLibraryArdu';
import { arduMissionKey, arduPlannerKey, arduStoredForm, arduUploadForm, framesForUpload, px4StoredForm } from '$lib/helpers/arduStoredForm';
import {
  NO_TAKEOFF_FALLBACK, anchorChanged, arduEffectiveStart, arduItemPos, arduLibraryPosContext, arduMarkerPos, arduMissionPoints, arduPosContext,
  arduPosSource, arduRoutePath, arduRoutePos, arduTakeoffPositions, distanceM, firstTakeoffIndices, firstTakeoffPos, firstTakeoffStored, outOfFit,
  placeFormerFirstTakeoff, placeNewFirstTakeoff, resolveArduTakeoffAnchor,
  type ArduAnchorInputs, type ArduPosContext, type ArduTakeoffAnchor, type ArduTakeoffFallback, type LatLon, type TakeoffPos,
} from '$lib/helpers/arduTakeoffAnchor';
import {
  CMD, cmdDefaultParams, cmdHasLocation, cmdIsLoiter, cmdIsTakeoff, cmdName, cmdParams, cmdRawName,
  cmdStandaloneCoordinate, cmdSupportedByPx4, resolveCatalog, wireCommandId, type VehicleClass,
} from '$lib/helpers/arduCommandCatalog';
import { arduWpDetailLines, inavWpDetailLines, type WpDetailLine } from '$lib/helpers/missionWpDetails';
import { arduToInavIndexed } from '$lib/helpers/missionConverter';
import { arduTerrainInput } from '$lib/helpers/arduTerrainInput';
import { computeMissionMetadata, computeMissionStats, missionContentHash, sha256Hex } from '$lib/helpers/missionLibrary';
import {
  buildDisplayNumbers, findMissionEndIndex, findPreviousGeoWp, getModifiersForWp, isFlightPathWp, isFlyByHome,
  jumpTargetDisplayNum, jumpTargetFromDisplayNum,
} from '$lib/helpers/missionGeometry';
import { computeRouteStats, simulateRoute, traceRoute, type RouteCommand } from '$lib/helpers/missionRoute';
import { cornerPath, courseChangeDeg, previewCorners, type CornerPath, type CornerSpec, type GeoPoint } from '$lib/helpers/turnPreview';
import {
  arduTurnPreview, cornerSpec, inavTurnPreview, turnPreviewApproximate, turnSettingsSystem, type TurnSettings,
} from '$lib/helpers/turnPreviewModels';
import { destinationPoint, haversineDistance } from '$lib/utils/geo';
import { px4RequirementUnmet } from '$lib/helpers/px4MissionRequirement';
import { storeSequences } from './mission-golden-stores';
import { setTerrain } from './mission-golden-tauri';
import {
  ARDU_REF_LABEL, arduAltMode, arduAltRef, arduRefLabel, hasArduAgl, nextArduRef, withArduRef, type ArduAltRef,
} from '$lib/helpers/arduAltRef';
import { applyArduAgl, arduAglGaps, arduAglPoints, nextArduRefChecked, resolveArduAgl } from '$lib/helpers/arduAglResolve';
import { arduContentText } from '$lib/helpers/missionFileArdu';

type Section = Record<string, unknown>;

interface ArduFixture { kind: 'wpl' | 'plan'; vehicleClass: VehicleClass; format: 'ardupilot' | 'px4' }

// Every file in the fixture folder must be listed here, so a new one cannot be skipped silently.
const ARDU_FIXTURES: Record<string, ArduFixture> = {
  'ardu-plane.waypoints': { kind: 'wpl', vehicleClass: 'plane', format: 'ardupilot' },
  'ardu-quadplane.waypoints': { kind: 'wpl', vehicleClass: 'quadplane', format: 'ardupilot' },
  'ardu-copter.waypoints': { kind: 'wpl', vehicleClass: 'copter', format: 'ardupilot' },
  'mp-style.waypoints': { kind: 'wpl', vehicleClass: 'copter', format: 'ardupilot' },
  'kite-old.waypoints': { kind: 'wpl', vehicleClass: 'plane', format: 'ardupilot' },
  'qgc-ardupilot.plan': { kind: 'plan', vehicleClass: 'copter', format: 'ardupilot' },
  'qgc-px4.plan': { kind: 'plan', vehicleClass: 'quadplane', format: 'px4' },
};
const INAV_FIXTURES = ['inav-single.inav.json', 'inav-set.inav.json', 'inav-altmodes.inav.json'];
const NOT_FIXTURES = new Set(['README.md', 'golden.json']);

const VEHICLE_CLASSES: VehicleClass[] = ['plane', 'copter', 'quadplane', 'rover', 'boat', 'sub'];

const FILE_HOME: WplHome = { lat: -35.3632621, lon: 149.1652374, alt: 584.09 };
const PLANNED: LatLon = { lat: -35.36345, lon: 149.16505 };
const REPLAY_HOME: LatLon = { lat: -35.3631, lon: 149.1655 };
const VEHICLE: LatLon = { lat: -35.36338, lon: 149.16518 };

const ANCHORS: Record<string, ArduTakeoffAnchor | null> = {
  none: null,
  standIn: { ...VEHICLE, kind: 'standIn' },
  home: { lat: FILE_HOME.lat, lon: FILE_HOME.lon, kind: 'home' },
};
const FALLBACKS: Record<string, ArduTakeoffFallback> = {
  planned: { planned: PLANNED, replayHome: null },
  replayHome: { planned: null, replayHome: REPLAY_HOME },
  neither: NO_TAKEOFF_FALLBACK,
};

const PX4_POS: ArduPosContext = { system: 'px4', takeoffs: null };

const UNITS: Record<string, Parameters<typeof inavWpDetailLines>[2]> = {
  metric: { altitudeUnit: 'm', speedUnit: 'kmh' },
  imperial: { altitudeUnit: 'ft', speedUnit: 'kt' },
};

function stubT(key: string, params?: Record<string, unknown>): string {
  return params === undefined ? key : `${key} ${JSON.stringify(params)}`;
}

function attempt<T>(fn: () => T): T | { error: string } {
  try {
    return fn();
  } catch (e) {
    return { error: e instanceof Error ? e.message : String(e) };
  }
}

const detailText = (lines: WpDetailLine[]): string[] => lines.map((l) => `${l.label} | ${l.value}`);

const range = (n: number): number[] => Array.from({ length: n }, (_, i) => i);

// ── ArduPilot / PX4 ──────────────────────────────────────────────────────────

async function arduCase(name: string, text: string, fx: ArduFixture): Promise<Section> {
  const out: Section = {};
  let wps: ArduWaypoint[];
  let start: LatLon | null;
  if (fx.kind === 'wpl') {
    wps = parseWaypoints(text);
    start = waypointsHomePosition(text);
    out.parseWaypoints = wps;
    out.waypointsHomePosition = start;
  } else {
    wps = parsePlanFile(text);
    start = planHomePosition(text);
    out.parsePlanFile = wps;
    out.planFirmwareTarget = planFirmwareTarget(text);
    out.planVehicleClass = planVehicleClass(text);
    out.planHomePosition = start;
  }

  out.serializeWaypoints = serializeWaypoints(wps);
  const fallbackHome = wplHome(wps, null);
  out.wplHome = { known: wplHome(wps, FILE_HOME), fallback: fallbackHome };
  const files: Record<string, string> = {
    home: serializeWaypointFile(wps, FILE_HOME),
    none: serializeWaypointFile(wps, null),
    fallback: serializeWaypointFile(wps, fallbackHome),
  };
  out.serializeWaypointFile = files;
  const wpsJson = JSON.stringify(wps);
  out.roundTrip = Object.fromEntries(Object.entries(files).map(([k, file]) => {
    const back = parseWaypoints(file);
    const identical = JSON.stringify(back) === wpsJson;
    return [k, { identical, parseWaypoints: identical ? '<same as input>' : back, waypointsHomePosition: waypointsHomePosition(file) }];
  }));

  out.groupArduMission = groupArduMission(wps).map((g) => ({
    anchorIdx: g.anchorIdx,
    anchorCommand: g.anchor?.command ?? null,
    modifiers: g.modifiers.map((m) => [m.idx, m.wp.command]),
    groupEndIndex: groupEndIndex(g),
  }));

  const framed = framesForUpload(wps);
  const withoutFrame = (list: readonly ArduWaypoint[]) => JSON.stringify(list.map((w) => ({ ...w, frame: 0 })));
  out.framesForUpload = { frames: framed.map((w) => w.frame), restUnchanged: withoutFrame(framed) === withoutFrame(wps) };

  out.hashArduWaypoints = arduPlannerKey(wps);
  out.arduMissionContentHash = await arduMissionContentHash(wps, fx.format, fx.vehicleClass);
  out.computeArduMissionMetadata = computeArduMissionMetadata(wps, arduLibraryPosContext(fx.format, wps, null));
  out.computeArduMissionMetadataPlanned = computeArduMissionMetadata(wps, arduLibraryPosContext(fx.format, wps, PLANNED));
  out.arduStoredForm = storedForm(wps, fx.vehicleClass);

  const maps: Record<string, Map<number, TakeoffPos | null>> = {};
  const positions: Record<string, Section> = {};
  for (const [an, anchor] of Object.entries(ANCHORS)) {
    positions[an] = {};
    for (const [fn, fallback] of Object.entries(FALLBACKS)) {
      const m = arduTakeoffPositions(wps, anchor, fallback);
      maps[`${an}/${fn}`] = m;
      positions[an][fn] = { positions: m, firstTakeoffPos: firstTakeoffPos(m) };
    }
  }
  out.arduTakeoffPositions = positions;
  out.firstTakeoffIndices = firstTakeoffIndices(wps);
  out.firstTakeoffStored = firstTakeoffStored(wps);
  out.arduEffectiveStart = {
    none: arduEffectiveStart(wps, null),
    planned: arduEffectiveStart(wps, PLANNED),
    file: arduEffectiveStart(wps, start),
  };
  const ardu = (key: string): ArduPosContext => ({ system: 'ardupilot', takeoffs: maps[key] });
  const tk = ardu('none/neither');
  out.arduItemPos = {
    takeoffs: [...range(wps.length), wps.length].map((i) => arduItemPos(wps, i, tk)),
    noTakeoffs: range(wps.length).map((i) => arduItemPos(wps, i, PX4_POS)),
  };
  out.arduMissionPoints = {
    noTakeoffs: arduMissionPoints(wps, PX4_POS),
    'none/neither': arduMissionPoints(wps, tk),
    'none/planned': arduMissionPoints(wps, ardu('none/planned')),
    'standIn/planned': arduMissionPoints(wps, ardu('standIn/planned')),
  };
  out.computeArduMissionStats = {
    plain: computeArduMissionStats(wps, PX4_POS),
    'none/planned': computeArduMissionStats(wps, ardu('none/planned')),
    'none/neither': computeArduMissionStats(wps, tk),
    'standIn/neither': computeArduMissionStats(wps, ardu('standIn/neither')),
  };
  out.buildArduMissionInput = await buildArduMissionInput(wps, {
    name,
    format: fx.format,
    vehicleClass: fx.vehicleClass,
    home: arduEffectiveStart(wps, start),
  });
  const METRIC = { altitudeUnit: 'm', distanceUnit: 'metric', speedUnit: 'ms', verticalSpeedUnit: 'ms' } as const;
  out.arduWpDetailLines = {
    ardupilot: wps.map((w) => detailText(arduWpDetailLines(w, stubT, 'ardupilot', fx.vehicleClass, METRIC))),
    px4: wps.map((w) => detailText(arduWpDetailLines(w, stubT, 'px4', fx.vehicleClass, METRIC))),
  };
  out.arduToInavIndexed = arduToInavIndexed(wps);
  return out;
}

function arduCatalog(): Section {
  const ids = [...new Set<number>(Object.values(CMD))].sort((a, b) => a - b);
  const classes = (firmware: 'ardupilot' | 'px4') =>
    Object.fromEntries(VEHICLE_CLASSES.map((c) => [c, resolveCatalog(c, firmware).map((d) => d.id)]));
  return {
    commands: Object.fromEntries(ids.map((id) => [String(id), {
      cmdHasLocation: cmdHasLocation(id),
      cmdStandaloneCoordinate: cmdStandaloneCoordinate(id),
      cmdIsTakeoff: cmdIsTakeoff(id),
      cmdIsLoiter: cmdIsLoiter(id),
      cmdSupportedByPx4: cmdSupportedByPx4(id),
      cmdDefaultParams: {
        ardupilot: cmdDefaultParams(id, 'ardupilot', null),
        plane: cmdDefaultParams(id, 'ardupilot', 'plane'),
        copter: cmdDefaultParams(id, 'ardupilot', 'copter'),
        px4: cmdDefaultParams(id, 'px4', null),
      },
    }])),
    // Ids outside CMD: 201 is the legacy DO_SET_ROI, which must not count as a flight-path item.
    cmdHasLocationOutsideCatalog: Object.fromEntries([0, 201, 205, 9999].map((id) => [String(id), cmdHasLocation(id)])),
    resolveCatalog: { ardupilot: classes('ardupilot'), px4: classes('px4') },
  };
}

const itemRow = (w: ArduWaypoint) => [w.command, w.frame, w.param1, w.param2, w.param3, w.param4, w.lat, w.lon, w.alt];

/** What the FC keeps, what goes out, and the identity over it, for the class and for an unknown one. */
function storedForm(wps: ArduWaypoint[], cls: VehicleClass): Section {
  const stored = arduStoredForm(wps, cls);
  return {
    stored: stored.map(itemRow),
    idempotent: JSON.stringify(arduStoredForm(stored, cls)) === JSON.stringify(stored),
    classUnknown: arduStoredForm(wps, null).map(itemRow),
    uploadAltitudes: arduUploadForm(wps, cls).map((w) => w.alt),
    wire: { ardupilot: missionForUpload(wps, 'ardupilot', cls).map(itemRow), px4: missionForUpload(wps, 'px4', cls).map(itemRow) },
    // A download is the stored form: its key must be the mission's own.
    keyAfterRoundTrip: arduMissionKey(stored, 'ardupilot', cls) === arduMissionKey(wps, 'ardupilot', cls),
    key: { ardupilot: arduMissionKey(wps, 'ardupilot', cls), classUnknown: arduMissionKey(wps, 'ardupilot', null), px4: arduMissionKey(wps, 'px4', cls) },
  };
}

/** Values the firmware casts, drops or reduces to a sign, and the id an older Kite saved for Set Reverse. */
function storedFormEdges(): Section {
  const wp = (command: number, frame: ArduWaypoint['frame'], p: [number, number, number, number], lat = 0, lon = 0, alt = 0): ArduWaypoint => ({
    command, frame, param1: p[0], param2: p[1], param3: p[2], param4: p[3], lat, lon, alt, autocontinue: true,
  });
  const at = [-353620000, 1491640000] as const;
  const wps: ArduWaypoint[] = [
    wp(22, 3, [12.5, 0, 0, 45], ...at, 0.53),
    wp(16, 3, [300, 2.7, 1.2, 90], ...at, 327.68),
    wp(16, 10, [-1, 0, 0, 0], ...at, 99.999),
    wp(19, 3, [70000, 0, 50, 1], ...at, 80.07),
    wp(19, 3, [10.9, 0, -50, 0], ...at, 80),
    wp(18, 3, [0.5, 0, 300, 1], ...at, 60),
    wp(18, 3, [3.7, 0, -2600, 0], ...at, 60),
    wp(17, 3, [0, 0, -70000, 0], ...at, 60),
    wp(31, 3, [1, -120.4, 0, 1], ...at, 150),
    wp(21, 3, [5, 0, 0, -0.0000001], ...at, 0),
    wp(177, 3, [3, -1, 0, 0]),
    wp(177, 3, [70000, 40000, 5, 5], 123, 456, 7),
    wp(178, 3, [1, 12.5, -1, 0]),
    wp(594, 3, [1, 0, 0, 0]),
    wp(194, 2, [0, 0, 0, 0]),
    wp(9999, 3, [1.5, 2.5, 3.5, 4.5], 11, 22, 33),
  ];
  const out: Section = {};
  for (const cls of ['plane', 'copter', 'rover', null] as (VehicleClass | null)[]) {
    const stored = arduStoredForm(wps, cls);
    out[String(cls)] = {
      stored: stored.map(itemRow),
      idempotent: JSON.stringify(arduStoredForm(stored, cls)) === JSON.stringify(stored),
      upload: arduUploadForm(wps, cls).map(itemRow),
      wire: missionForUpload(wps, 'ardupilot', cls).map(itemRow),
      keyAfterRoundTrip: arduMissionKey(stored, 'ardupilot', cls) === arduMissionKey(wps, 'ardupilot', cls),
    };
  }
  out.px4Wire = missionForUpload(wps, 'px4', 'copter').map(itemRow);
  out.legacyId = {
    wireCommandId: [594, 194, 16, 9999].map((id) => [id, wireCommandId(id)]),
    names: [594, 194].map((id) => [id, cmdName(id), cmdRawName(id)]),
    sameKey: arduMissionKey([wp(594, 3, [1, 0, 0, 0])], 'ardupilot', 'rover') === arduMissionKey([wp(194, 3, [1, 0, 0, 0])], 'ardupilot', 'rover'),
    file: serializeWaypointFile([wp(594, 3, [1, 0, 0, 0])], null),
  };
  // The fields the editor offers per firmware and class, for the commands whose stored form differs by class.
  out.cmdParams = Object.fromEntries([16, 19, 21, 22].map((id) => [String(id), Object.fromEntries(
    ([['ardupilot', 'plane'], ['ardupilot', 'copter'], ['ardupilot', null], ['px4', null]] as ['ardupilot' | 'px4', VehicleClass | null][])
      .map(([fw, cls]) => [`${fw}/${cls}`, Object.entries(cmdParams(id, fw, cls) ?? {}).map(([i, s]) => `${i} ${s.label}${s.sign ? ' (sign)' : ''}`)]),
  )]));
  return out;
}

function arduVehicle(): Section {
  const detect: [string, number | null][] = [
    ['ArduPlane', 1], ['ArduPlane', 20], ['ArduPlane', null], ['ArduCopter', 2], ['ArduCopter', 13],
    ['Heli', 4], ['ArduRover', 10], ['ArduBoat', 11], ['ArduSub', 12], ['Blimp', 7],
    ['px4', 1], ['PX4', 2], ['px4', 22], ['px4', 10], ['px4', 0], ['px4', null],
  ];
  return {
    detectVehicleClass: detect.map(([variant, mavType]) => ({ variant, mavType, cls: detectVehicleClass(variant, mavType) })),
    planVehicleClassByMavType: Object.fromEntries(
      range(28).map((t) => [String(t), planVehicleClass(JSON.stringify({ mission: { vehicleType: t } }))]),
    ),
    knownVehicleClass: [...VEHICLE_CLASSES, 'helicopter', '', null, undefined].map((c) => [c, knownVehicleClass(c)]),
  };
}

const item = (command: number, lat: number, lon: number, alt = 50): ArduWaypoint => ({
  command, frame: 3, param1: 0, param2: 0, param3: 0, param4: 0, lat, lon, alt, autocontinue: true,
});

function arduAnchor(): Section {
  const home: LatLon = { lat: FILE_HOME.lat, lon: FILE_HOME.lon };
  const base: ArduAnchorInputs = { system: 'ardupilot', connected: true, statusSeen: true, armed: false, fcHome: home, vehicle: VEHICLE };
  const resolve: Record<string, ArduAnchorInputs> = {
    'disarmed, vehicle and FC home': base,
    'disarmed, FC home only': { ...base, vehicle: null },
    'disarmed, nothing': { ...base, vehicle: null, fcHome: null },
    'armed with FC home': { ...base, armed: true },
    'armed without FC home': { ...base, armed: true, fcHome: null },
    offline: { ...base, connected: false },
    'no status frame yet': { ...base, statusSeen: false },
    px4: { ...base, system: 'px4' },
  };

  const a: ArduTakeoffAnchor = { ...VEHICLE, kind: 'standIn' };
  const moved = (m: number): ArduTakeoffAnchor => ({ ...a, lat: a.lat + m / 111_320 });
  const changed: Record<string, [ArduTakeoffAnchor | null, ArduTakeoffAnchor | null]> = {
    'both null': [null, null],
    'null to anchor': [null, a],
    'anchor to null': [a, null],
    same: [a, { ...a }],
    'moved 1 m': [a, moved(1)],
    'moved 5 m': [a, moved(5)],
    'kind changed': [a, { ...a, kind: 'home' }],
  };

  const S: LatLon = { lat: -35.3634, lon: 149.1651 };
  const A = [-353625000, 1491645000] as const;
  const B = [-353618000, 1491652000] as const;
  const C = [-353612000, 1491660000] as const;
  const tkA = item(22, ...A), wpB = item(16, ...B), wpC = item(16, ...C);
  const placeNew: Record<string, [ArduWaypoint[], ArduWaypoint[], LatLon | null]> = {
    'waypoint made a take-off': [[item(16, ...A), item(16, ...B)], [item(22, ...A), item(16, ...B)], S],
    'take-off inserted on top': [[item(16, ...A), item(16, ...B)], [item(84, 0, 0), item(16, ...A), item(16, ...B)], S],
    'previous mission had a take-off': [[item(22, ...A), item(16, ...B)], [item(22, ...A), item(16, ...B), item(16, ...C)], S],
    'no start point': [[item(16, ...A)], [item(22, ...A)], null],
  };
  const placeFormer: Record<string, [ArduWaypoint[], ArduWaypoint[], LatLon | null]> = {
    'take-off made a waypoint': [[item(22, 0, 0), item(16, ...B)], [item(16, 0, 0), item(16, ...B)], S],
    'take-off made a DO item': [[item(22, ...A), item(16, ...B)], [item(178, 0, 0), item(16, ...B)], S],
    'length changed': [[item(22, ...A), item(16, ...B)], [item(16, ...A)], S],
    'no start point': [[item(22, ...A), item(16, ...B)], [item(16, ...A), item(16, ...B)], null],
    // A move keeps the item objects, a retype makes a new one.
    'waypoint moved over the take-off': [[tkA, wpB, wpC], [wpB, tkA, wpC], S],
    'take-off retyped, the rest kept': [[tkA, wpB, wpC], [{ ...tkA, command: 16 }, wpB, wpC], S],
  };

  return {
    resolveArduTakeoffAnchor: Object.fromEntries(Object.entries(resolve).map(([k, i]) => [k, resolveArduTakeoffAnchor(i)])),
    anchorChanged: Object.fromEntries(Object.entries(changed).map(([k, [x, y]]) => [k, anchorChanged(x, y, 2)])),
    distanceM: {
      'vehicle to home': distanceM(VEHICLE, home),
      '0.001 deg north': distanceM(home, { lat: home.lat + 0.001, lon: home.lon }),
      '0.001 deg east at the equator': distanceM({ lat: 0, lon: 0 }, { lat: 0, lon: 0.001 }),
    },
    placeNewFirstTakeoff: Object.fromEntries(Object.entries(placeNew).map(([k, [p, n, s]]) => [k, placeNewFirstTakeoff(p, n, s)])),
    placeFormerFirstTakeoff: Object.fromEntries(Object.entries(placeFormer).map(([k, [p, n, s]]) => [k, placeFormerFirstTakeoff(p, n, s)])),
  };
}

const RA = [-353625000, 1491645000] as const;
const RB = [-353618000, 1491652000] as const;
const RC = [-353612000, 1491660000] as const;

// Take-offs and other items at 0/0 and a Region of Interest, on both systems; where each is and what is measured.
const ROUTE_CASES: Record<string, ArduWaypoint[]> = {
  'take-off at 0/0, ROI, land at 0/0': [item(22, 0, 0, 30), item(16, ...RA, 60), item(195, ...RB, 0), item(16, ...RC, 80), item(21, 0, 0, 0)],
  'VTOL take-off at 0/0': [item(84, 0, 0, 40), item(16, ...RA, 60), item(16, ...RC, 70)],
  'take-off with a position, later take-off': [item(22, ...RA, 30), item(16, ...RC, 60), item(22, 0, 0, 20), item(16, ...RB, 50)],
  'land at 0/0 after a waypoint': [item(16, ...RA, 60), item(16, ...RB, 70), item(21, 0, 0, 0)],
  'loiter at 0/0 as the first location item': [item(178, 0, 0, 0), item(19, 0, 0, 40), item(16, ...RA, 60), item(16, ...RC, 70)],
  'item at 0/0 after a first take-off at 0/0': [item(22, 0, 0, 30), item(16, 0, 0, 45), item(16, ...RA, 60), item(16, ...RC, 70)],
  'two items at 0/0 in a row': [item(16, ...RA, 60), item(178, 0, 0, 0), item(16, 0, 0, 65), item(19, 0, 0, 70), item(16, ...RB, 80)],
  'later take-off after a land at 0/0': [item(22, ...RA, 30), item(16, ...RC, 60), item(21, 0, 0, 0), item(22, 0, 0, 25), item(16, 0, 0, 40), item(16, ...RB, 50)],
  'later take-off after an item at the centroid': [item(22, 0, 0, 30), item(16, 0, 0, 40), item(22, 0, 0, 20), item(16, ...RB, 50)],
};

function arduRoute(): Section {
  const out: Section = {};
  for (const [k, wps] of Object.entries(ROUTE_CASES)) {
    const ctx: Record<string, ArduPosContext> = {
      px4: arduPosContext('px4', wps, ANCHORS.standIn, FALLBACKS.planned),
      'px4/copter': arduPosContext('px4', wps, ANCHORS.standIn, FALLBACKS.planned, { vehicleClass: 'copter', start: PLANNED }),
      'px4/plane': arduPosContext('px4', wps, ANCHORS.standIn, FALLBACKS.planned, { vehicleClass: 'plane', start: PLANNED }),
      'px4/plane, no start': arduPosContext('px4', wps, ANCHORS.standIn, FALLBACKS.planned, { vehicleClass: 'plane', start: null }),
      'ardupilot/planned': arduPosContext('ardupilot', wps, null, FALLBACKS.planned),
      'ardupilot/neither': arduPosContext('ardupilot', wps, null),
      'ardupilot/standIn': arduPosContext('ardupilot', wps, ANCHORS.standIn),
    };
    const each = <T>(fn: (c: ArduPosContext) => T) => Object.fromEntries(Object.entries(ctx).map(([n, c]) => [n, fn(c)]));
    out[k] = {
      arduItemPos: each((c) => range(wps.length).map((i) => arduItemPos(wps, i, c))),
      arduPosSource: each((c) => range(wps.length).map((i) => arduPosSource(wps, i, c))),
      arduMarkerPos: each((c) => range(wps.length).map((i) => arduMarkerPos(wps, i, c))),
      arduRoutePos: each((c) => range(wps.length).map((i) => arduRoutePos(wps, i, c))),
      outOfFit: each((c) => wps.map((w) => outOfFit(w, c))),
      arduMissionPoints: each((c) => arduMissionPoints(wps, c)),
      arduRoutePath: each((c) => arduRoutePath(wps, c)),
      computeArduMissionStats: each((c) => computeArduMissionStats(wps, c)),
      computeArduMissionMetadata: {
        px4: computeArduMissionMetadata(wps, arduLibraryPosContext('px4', wps, PLANNED)),
        'px4/copter': computeArduMissionMetadata(wps, arduLibraryPosContext('px4', wps, PLANNED, 'copter')),
        'px4/plane': computeArduMissionMetadata(wps, arduLibraryPosContext('px4', wps, PLANNED, 'plane')),
        'ardupilot/no start': computeArduMissionMetadata(wps, arduLibraryPosContext('ardupilot', wps, null)),
        'ardupilot/planned': computeArduMissionMetadata(wps, arduLibraryPosContext('ardupilot', wps, PLANNED)),
      },
    };
  }
  return out;
}

const withParams = (w: ArduWaypoint, param1: number, param2 = 0): ArduWaypoint => ({ ...w, param1, param2 });

// The terrain profile's input: which items it gets, where they are, what the correction may rewrite.
const TERRAIN_CASES: Record<string, ArduWaypoint[]> = {
  'take-off with its own coordinates': [item(22, ...RA, 30), item(16, ...RB, 60), item(16, ...RC, 70)],
  'take-off at 0/0, waypoint at 0/0 above it': [item(22, 0, 0, 30), item(16, 0, 0, 60), item(16, ...RC, 70)],
  'spline, frames and rounding': [
    { ...item(16, ...RA, 60.004), frame: 0 }, item(82, ...RB, 65.005), { ...item(16, ...RC, 25.5), frame: 10 },
  ],
  'VTOL take-off and VTOL land': [item(84, ...RA, 40), item(16, ...RB, 60), item(85, ...RC, 0)],
  'VTOL take-off at 0/0, VTOL land at 0/0': [item(84, 0, 0, 40), item(16, ...RB, 60), item(85, 0, 0, 0)],
  'loiters, loiter to altitude, payload place': [
    item(16, ...RA, 60), item(17, ...RB, 70), withParams(item(18, ...RC, 70), 3), withParams(item(19, ...RA, 80), 12.6),
    item(31, ...RB, 120), item(94, ...RC, 20),
  ],
  'land at 0/0 after a waypoint': [item(16, ...RA, 60), item(16, ...RB, 70), item(21, 0, 0, 0)],
  'RTL at the end': [item(16, ...RA, 60), item(16, ...RB, 70), item(20, 0, 0, 0)],
  'ROI and legacy ROI, jumps to them': [
    item(16, ...RA, 60), item(195, ...RB, 0), item(16, ...RC, 70), item(201, ...RA, 5),
    withParams(item(177, 0, 0, 0), 2, 1), withParams(item(177, 0, 0, 0), 4, 1),
  ],
  // Jumps to an item before the dropped DO_ items, to one after them, to a dropped one, past the end.
  'jumps around dropped items': [
    item(16, ...RA, 60), item(178, 0, 0, 0), item(16, ...RB, 70), item(183, 0, 0, 0), item(16, ...RC, 80),
    withParams(item(177, 0, 0, 0), 1, 2), withParams(item(177, 0, 0, 0), 5, 1), withParams(item(177, 0, 0, 0), 4, -1),
    withParams(item(177, 0, 0, 0), 20, 1), item(178, 0, 0, 0),
  ],
  'jump to tag': [
    item(16, ...RA, 60), withParams(item(600, 0, 0, 0), 7), item(16, ...RB, 70), item(16, ...RC, 80),
    withParams(item(601, 0, 0, 0), 7, 2), withParams(item(601, 0, 0, 0), 9, 1),
  ],
};

function arduTerrain(): Section {
  const out: Section = {};
  for (const [k, wps] of Object.entries(TERRAIN_CASES)) {
    const ctx: Record<string, ArduPosContext> = {
      px4: arduPosContext('px4', wps, ANCHORS.standIn, FALLBACKS.planned),
      'px4/copter': arduPosContext('px4', wps, ANCHORS.standIn, FALLBACKS.planned, { vehicleClass: 'copter', start: PLANNED }),
      'px4/plane': arduPosContext('px4', wps, ANCHORS.standIn, FALLBACKS.planned, { vehicleClass: 'plane', start: PLANNED }),
      'px4/plane, no start': arduPosContext('px4', wps, ANCHORS.standIn, FALLBACKS.planned, { vehicleClass: 'plane', start: null }),
      'ardupilot/planned': arduPosContext('ardupilot', wps, null, FALLBACKS.planned),
      'ardupilot/neither': arduPosContext('ardupilot', wps, null),
      'ardupilot/standIn': arduPosContext('ardupilot', wps, ANCHORS.standIn),
    };
    out[k] = Object.fromEntries(Object.entries(ctx).map(([n, c]) => {
      const r = arduTerrainInput(wps, c);
      return [n, {
        waypoints: r.waypoints.map((w) => [w.action, w.lat, w.lon, w.altitude, w.alt_mode, w.p1, w.p2]),
        srcIdx: r.srcIdx,
        correctable: r.correctable,
      }];
    }));
  }
  return out;
}

// A land as the first item and an RTL at the end count as no landing; 6 and null are unknown values.
function px4Requirement(): Section {
  const lists: Record<string, ArduWaypoint[]> = {
    empty: [],
    'take-off only': [item(22, ...RA, 30), item(16, ...RB, 60)],
    'VTOL take-off only': [item(84, ...RA, 30), item(16, ...RB, 60)],
    'landing only': [item(16, ...RA, 60), item(21, ...RB, 0)],
    'landing as the first item': [item(21, ...RA, 0), item(16, ...RB, 60)],
    'take-off and landing': [item(22, ...RA, 30), item(16, ...RB, 60), item(21, ...RC, 0)],
    'take-off and VTOL landing': [item(84, ...RA, 30), item(16, ...RB, 60), item(85, ...RC, 0)],
    'take-off, ends with RTL': [item(22, ...RA, 30), item(16, ...RB, 60), item(20, 0, 0, 0)],
  };
  return Object.fromEntries(Object.entries(lists).map(([k, wps]) => [
    k, Object.fromEntries([0, 1, 2, 3, 4, 5, 6, null].map((req) => [String(req), px4RequirementUnmet(req, wps)])),
  ]));
}

const inavWp = (number: number, action: WpAction, lat: number, lon: number, altitude: number, flag = 0): Waypoint => ({
  number, action, lat, lon, altitude, p1: 0, p2: 0, p3: 0, flag,
});

/** A point of interest is looked at, not flown. */
function inavRoute(): Section {
  const wps = [
    inavWp(1, WpAction.Waypoint, ...RA, 3000), inavWp(2, WpAction.SetPoi, ...RB, 0),
    inavWp(3, WpAction.Waypoint, ...RC, 5000, WP_FLAG_LAST),
  ];
  return { computeMissionStats: computeMissionStats(wps), computeMissionMetadata: computeMissionMetadata(wps) };
}

// Each item's altitude is its name: the result lists the order as altitudes.
function arduGroupMove(): Section {
  const named = (command: number, name: number) => item(command, 0, 0, name);
  const { NAV_WAYPOINT: W, DO_CHANGE_SPEED: S, JUMP_TAG: T, DO_JUMP: J, DO_SET_SERVO: X } = CMD;
  // Groups: [1] without an anchor · [2,3] · [4,5,6,7] with a leading tag · [8] · [9,10,11] with a leading tag.
  const mission = [named(S, 1), named(W, 2), named(X, 3), named(T, 4), named(W, 5), named(X, 6), named(X, 7), named(W, 8), named(T, 9), named(W, 10), named(J, 11)];
  // A tag followed by a modifier: the modifier belongs to the waypoint before the tag.
  const interleaved = [named(W, 1), named(X, 2), named(T, 3), named(X, 4), named(W, 5), named(W, 6)];
  // A tag after the last waypoint stays at the end: in front of a waypoint it would mark that one.
  const trailingTag = [named(W, 1), named(W, 2), named(X, 3), named(W, 4), named(T, 5)];
  const cases: Record<string, [ArduWaypoint[], number, number]> = {
    'leading tag, up by one': [mission, 2, 1],
    'leading tag, down by one': [mission, 2, 4],
    'trailing modifiers, to the end': [mission, 1, 5],
    'last group, in front of the group without an anchor': [mission, 4, 0],
    'first located group, down by three': [mission, 1, 4],
    'group without an anchor, behind the next one': [mission, 0, 2],
    'in front of itself': [mission, 2, 2],
    'in front of the next group': [mission, 2, 3],
    'out of range': [mission, 5, 0],
    'interleaved, second group up': [interleaved, 1, 0],
    'interleaved, first group to the end': [interleaved, 0, 3],
    'interleaved, in front of the next group': [interleaved, 0, 1],
    'trailing tag, last group up': [trailingTag, 2, 1],
    'trailing tag, first group to the end': [trailingTag, 0, 3],
  };
  return Object.fromEntries(Object.entries(cases).map(([k, [wps, from, before]]) => {
    const out = moveArduGroup(wps, from, before);
    return [k, { unchanged: out === wps, order: out.map((w) => w.alt) }];
  }));
}

function wplEdges(mpText: string): Section {
  const texts: Record<string, string> = {
    'line 0 with nan parameters is an item':
      'QGC WPL 110\n0\t1\t0\t16\tnan\tnan\tnan\tnan\t-35.3632\t149.1652\t584.09\t1\n1\t0\t3\t16\t0\t0\t0\tnan\t-35.362\t149.164\t50\t1\n',
    'home line with command 0 at 0/0': `QGC WPL 110\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t1\n1\t0\t3\t16\t0\t0\t0\t0\t-35.362\t149.164\t50\t1\n`,
    'WPL 100 has no home line': 'QGC WPL 100\n0\t1\t0\t16\t0\t0\t0\t0\t-35.3632\t149.1652\t584.09\t1\n',
    'blank and short lines are skipped': 'QGC WPL 110\n\n0\t1\t0\t16\n1\t0\t3\t16\t0\t0\t0\t0\t-35.362\t149.164\t50\t1\n',
    'home line only': 'QGC WPL 110\n0\t1\t0\t16\t0\t0\t0\t0\t-35.3632621\t149.1652374\t584.090000\t1\n',
    'not a WPL file': '{"fileType":"Plan"}',
  };
  const out: Section = Object.fromEntries(Object.entries(texts).map(([k, text]) => [k, {
    parseWaypoints: attempt(() => parseWaypoints(text)),
    waypointsHomePosition: waypointsHomePosition(text),
  }]));
  const crlf = mpText.replace(/\n/g, '\r\n');
  out['mp-style with CRLF'] = {
    sameAsLf: JSON.stringify(parseWaypoints(crlf)) === JSON.stringify(parseWaypoints(mpText)),
    waypointsHomePosition: waypointsHomePosition(crlf),
  };
  return out;
}

function planEdges(): Section {
  const simple = (params: (number | null)[]) => ({ type: 'SimpleItem', command: 16, frame: 3, autoContinue: true, params });
  const plan = (mission: Record<string, unknown>) => JSON.stringify({ fileType: 'Plan', mission });
  const texts: Record<string, string> = {
    'broken JSON': '{"fileType": "Plan", "mission": ',
    'not a plan': JSON.stringify({ fileType: 'Mission', mission: { items: [] } }),
    'items missing': plan({ firmwareType: 12 }),
    'pattern without generated items': plan({ items: [{ type: 'ComplexItem', complexItemType: 'CorridorScan' }] }),
    'malformed pattern item': plan({ items: [{ type: 'ComplexItem', TransectStyleComplexItem: { Items: [{ type: 'Other' }] } }] }),
    'malformed simple item': plan({ items: [simple([0, 0, 0])] }),
    'no firmware type, 0/0 home, null params': plan({
      items: [simple([null, null, null, null, -35.362, 149.164, null])],
      plannedHomePosition: [0, 0, 584],
    }),
    'home without altitude, unknown vehicle type': plan({
      firmwareType: 3, vehicleType: 99, items: [], plannedHomePosition: [-35.3632621, 149.1652374],
    }),
  };
  return Object.fromEntries(Object.entries(texts).map(([k, text]) => [k, {
    parsePlanFile: attempt(() => parsePlanFile(text)),
    planFirmwareTarget: planFirmwareTarget(text),
    planVehicleClass: planVehicleClass(text),
    planHomePosition: planHomePosition(text),
  }]));
}

// ── ArduPilot / PX4: Kite's AGL (D30) ────────────────────────────────────────

// RA and RB have ground, RC none (north of -35.3615).
const stubGround = (lat: number): number | null => (lat > -35.3615 ? null : 580 + Math.round((-35.3615 - lat) * 1e5) / 100);

const REFS: ArduAltRef[] = ['rel', 'amsl', 'agl', 'trn'];

async function arduAgl(): Promise<Section> {
  const out: Section = {};
  const ref = (command: number, frame: number, agl?: boolean): ArduWaypoint =>
    ({ ...item(command, ...RA, 50), frame: frame as ArduWaypoint['frame'], ...(agl === undefined ? {} : { agl }) });
  out.arduAltRef = Object.fromEntries([16, 178].flatMap((cmd) => [0, 2, 3, 5, 6, 10, 11].flatMap((f) =>
    [undefined, false, true].map((agl) => {
      const w = ref(cmd, f, agl);
      return [`${cmd}/${f}/${String(agl)}`, [arduAltRef(w), arduRefLabel(w), arduAltMode(w)]];
    }))));
  out.nextArduRef = Object.fromEntries((['ardupilot', 'px4'] as const).flatMap((sys) => [false, true].map((tk) =>
    [`${sys}/${tk ? 'takeoff' : 'item'}`, REFS.map((r) => [r, nextArduRef(r, sys, tk)])])));
  out.withArduRef = REFS.map((r) => {
    const w = withArduRef(ref(16, 10, true), r, 12.5);
    return [r, w.frame, 'agl' in w ? w.agl : '<absent>', w.alt, ARDU_REF_LABEL[r]];
  });

  const agl = (command: number, lat: number, lon: number, alt: number): ArduWaypoint => withArduRef(item(command, lat, lon, alt), 'agl');
  const mission: ArduWaypoint[] = [
    item(22, ...RA, 30), agl(16, ...RA, 50), { ...item(16, ...RB, 60), frame: 10 }, agl(16, ...RB, 70.004),
    item(178, 0, 0, 0), agl(19, 0, 0, 40), { ...item(16, ...RA, 80), frame: 0 },
  ];
  const noGround = [item(22, ...RA, 30), agl(16, ...RC, 50), agl(16, ...RB, 60)];
  const ctxs: Record<string, ArduPosContext> = {
    ardupilot: arduLibraryPosContext('ardupilot', mission, PLANNED, 'plane'),
    px4: arduLibraryPosContext('px4', mission, PLANNED, 'copter'),
  };
  out.hasArduAgl = { mission: hasArduAgl(mission), noAgl: hasArduAgl([item(16, ...RA)]), aglOnDoItem: hasArduAgl([{ ...item(178, 0, 0), agl: true }]) };
  out.arduAglPoints = Object.fromEntries(Object.entries(ctxs).map(([k, c]) => [k, arduAglPoints(mission, c)]));
  out.applyArduAgl = {
    all: applyArduAgl(mission, new Map([[1, 600], [3, 610.5], [5, 590]])),
    oneMissing: applyArduAgl(mission, new Map([[1, 600], [3, null], [5, 590]])),
  };

  setTerrain((lat) => stubGround(lat));
  const resolved = await resolveArduAgl(mission, ctxs.ardupilot);
  out.resolveArduAgl = {
    ardupilot: resolved,
    px4: await resolveArduAgl(mission, ctxs.px4),
    noGround: await resolveArduAgl(noGround, ctxs.ardupilot),
    noAgl: await resolveArduAgl([item(16, ...RC)], ctxs.ardupilot),
  };
  out.arduAglGaps = { mission: await arduAglGaps(mission, ctxs.ardupilot), noGround: await arduAglGaps(noGround, ctxs.ardupilot) };
  out.nextArduRefChecked = {
    'amsl with ground, ardupilot': await nextArduRefChecked(mission, [1], 'amsl', 'ardupilot', ctxs.ardupilot),
    'amsl without ground, ardupilot': await nextArduRefChecked(noGround, [1], 'amsl', 'ardupilot', ctxs.ardupilot),
    'amsl without ground, px4': await nextArduRefChecked(noGround, [1], 'amsl', 'px4', ctxs.px4),
    'selection with a take-off': await nextArduRefChecked(mission, [0, 1], 'amsl', 'ardupilot', ctxs.ardupilot),
  };
  const r = resolved.wps;
  // Without the item at 0/0, which PX4 places at 0°/0°.
  const px4Mission = mission.filter((_, i) => i !== 5);
  const px4Plain = await resolveArduAgl(px4Mission, ctxs.px4);
  const hash = {
    ardupilot: await arduMissionContentHash(mission, 'ardupilot', 'plane', PLANNED),
    px4: await arduMissionContentHash(px4Mission, 'px4', 'copter', PLANNED),
  };
  out.identity = {
    keyUnresolved: { ardupilot: arduMissionKey(mission, 'ardupilot', 'plane'), px4: arduMissionKey(mission, 'px4', 'copter') },
    keyResolved: arduMissionKey(r, 'ardupilot', 'plane'),
    // The entry holds AGL, the FC returns the stored form of the resolved upload.
    downloadMatchesEntry: {
      ardupilot: (await sha256Hex(arduMissionKey(arduStoredForm(r, 'plane'), 'ardupilot', 'plane'))) === hash.ardupilot,
      px4: (await sha256Hex(arduMissionKey(px4StoredForm(px4Plain.wps), 'px4', 'copter'))) === hash.px4,
    },
    aglDiffersFromTrn: arduMissionKey([agl(16, ...RA, 50)], 'ardupilot', 'plane') !== arduMissionKey([{ ...item(16, ...RA, 50), frame: 10 }], 'ardupilot', 'plane'),
    contentText: { agl: arduContentText([agl(16, ...RA, 50)]), trn: arduContentText([{ ...item(16, ...RA, 50), frame: 10 }]) },
    buildArduMissionInput: (await buildArduMissionInput(mission, { name: 'agl', format: 'ardupilot', vehicleClass: 'plane', home: PLANNED })).content_hash === hash.ardupilot,
  };
  const px4Resolved = await resolveArduAgl(mission, ctxs.px4);
  out.wire = {
    unresolved: attempt(() => missionForUpload(mission, 'ardupilot', 'plane')),
    ardupilot: missionForUpload(r, 'ardupilot', 'plane').map(itemRow),
    // PX4 flies the item at 0/0 to 0°/0°: no ground, nothing resolved, the upload refused.
    px4AtZero: attempt(() => missionForUpload(px4Resolved.wps, 'px4', 'copter')),
    px4: missionForUpload(px4Plain.wps, 'px4', 'copter').map(itemRow),
    fileUnresolved: attempt(() => serializeWaypointFile(mission, null)),
    file: serializeWaypointFile(r, null),
  };
  // No terrain: the AGL form is hashed, the form `rehashLibraryMissions` recognises.
  setTerrain(() => null);
  out.hashWithoutTerrain = (await arduMissionContentHash(mission, 'ardupilot', 'plane', PLANNED))
    === (await sha256Hex(arduMissionKey(mission, 'ardupilot', 'plane')));
  setTerrain(null);

  const METRIC = { altitudeUnit: 'm', distanceUnit: 'metric', speedUnit: 'ms', verticalSpeedUnit: 'ms' } as const;
  out.arduWpDetailLines = mission.map((w) => detailText(arduWpDetailLines(w, stubT, 'ardupilot', 'plane', METRIC)));
  out.arduTerrainInput = arduTerrainInput(mission, ctxs.ardupilot).waypoints.map((w) => [w.action, w.altitude, w.alt_mode]);
  out.arduToInavIndexed = arduToInavIndexed(mission).waypoints.map((w) => [w.action, w.altitude, w.alt_mode]);
  return out;
}

// ── INAV ─────────────────────────────────────────────────────────────────────

function inavGeometry(wps: Waypoint[]): Section {
  const nums = buildDisplayNumbers(wps);
  const jumpTargets = wps.filter((w) => w.action === WpAction.Jump).map((w) => w.p1);
  const probes = [...new Set([0, 1, wps.length, wps.length + 2, ...jumpTargets])].sort((a, b) => a - b);
  return {
    normalizeSlot: normalizeSlot(wps),
    computeMissionStats: computeMissionStats(wps),
    isFlyByHome: wps.map(isFlyByHome),
    buildDisplayNumbers: nums,
    jumpTargetDisplayNum: probes.map((p) => [p, jumpTargetDisplayNum(wps, p)]),
    jumpTargetFromDisplayNum: range(nums.size + 3).map((d) => [d, jumpTargetFromDisplayNum(wps, d)]),
    getModifiersForWp: wps.flatMap((w, i) => (isModifier(w.action) ? [] : [[i, getModifiersForWp(wps, i).map((m) => m.idx)]])),
    findMissionEndIndex: findMissionEndIndex(wps),
    findPreviousGeoWp: wps.map((_, i) => findPreviousGeoWp(wps, i)?.number ?? null),
    inavWpDetailLines: Object.fromEntries(Object.entries(UNITS).map(([k, units]) => [
      k, wps.map((w) => detailText(inavWpDetailLines(w, stubT, units, wps))),
    ])),
  };
}

async function inavCase(wps: Waypoint[]): Promise<Section> {
  if (wps.some((w) => (w.alt_mode ?? 0) === ALT_MODE_AGL)) throw new Error('INAV fixture with an AGL waypoint: its hash resolves through Rust');
  const segments = splitMultiMission(wps);
  return {
    hashWaypoints: hashWaypoints(wps),
    missionContentHash: await missionContentHash(wps),
    normalizeSlot: normalizeSlot(wps),
    splitMultiMission: segments,
    missionSetSize: missionSetSize(wps),
    combineMissions: combineMissions(segments),
    computeMissionMetadata: computeMissionMetadata(wps),
    computeMissionStats: computeMissionStats(wps),
    perMission: segments.map(inavGeometry),
  };
}

async function inavBasics(): Promise<Section> {
  const actions = Object.values(WpAction).filter((v): v is WpAction => typeof v === 'number');
  const table = <T>(values: T[], fn: (v: T) => number) => Object.fromEntries(values.map((v) => [String(v), fn(v)]));
  return {
    actions: actions.map((a) => ({ action: a, hasLocation: hasLocation(a), isModifier: isModifier(a), isFlightPathWp: isFlightPathWp(a) })),
    toDeg: table([470012345, -353632621, 1, 0], toDeg),
    fromDeg: table([47.0012345, -35.36326215, 8.00000005, 149.1652374, 0], fromDeg),
    altToM: table([12345, -50, 1, 0], altToM),
    altFromM: table([123.455, 1.005, -0.5, 0.004999, 584.09], altFromM),
    sha256Hex: { empty: await sha256Hex(''), fixed: await sha256Hex('Kite mission golden master') },
  };
}

// ── Shared route simulation ──────────────────────────────────────────────────

function routeStats(): Section {
  const pt = (lat: number, lon: number, altM: number, legSpeedMs: number | null): RouteCommand =>
    ({ point: { lat, lon, altM, altRef: 'rel', legSpeedMs }, jump: null });
  const jump = (targetIndex: number, repeats: number): RouteCommand => ({ point: null, jump: { targetIndex, repeats } });
  const none: RouteCommand = { point: null, jump: null };
  const lists: Record<string, RouteCommand[]> = {
    'finite jump with repeats': [
      pt(47.0, 8.0, 50, 10), pt(47.001, 8.0, 60, 10), none, pt(47.001, 8.002, 55, 12), jump(1, 2), pt(47.0, 8.002, 40, 12),
    ],
    'infinite jump': [pt(47.0, 8.0, 50, null), pt(47.002, 8.001, 70, 8), jump(0, -1), pt(47.001, 8.003, 30, 8)],
    'jump target out of range': [pt(47.0, 8.0, 50, 10), jump(99, 1), pt(47.0005, 8.0005, 50, 10)],
  };
  const out: Section = {};
  for (const [k, cmds] of Object.entries(lists)) {
    const sim = simulateRoute(cmds);
    out[k] = { simulateRoute: sim, computeRouteStats: computeRouteStats(sim.points), withHold30s: computeRouteStats(sim.points, 30) };
  }
  out['step cap of 5'] = simulateRoute(lists['finite jump with repeats'], 5);
  return out;
}

// ── Turn preview ─────────────────────────────────────────────────────────────

function turnPreviewCases(): Section {
  const WP: GeoPoint = { lat: 47.0, lon: 8.0 };
  const at = (brg: number, m: number): GeoPoint => destinationPoint(WP.lat, WP.lon, brg, m);
  const r7 = (v: number) => Number(v.toFixed(7));
  const r2 = (v: number) => Number(v.toFixed(2));
  const summary = (c: CornerPath | null, wp: GeoPoint = WP) => c && {
    kind: c.kind,
    wp: [r7(c.wp.lat), r7(c.wp.lon)],
    points: c.points.length,
    first: [r7(c.points[0].lat), r7(c.points[0].lon)],
    last: [r7(c.points[c.points.length - 1].lat), r7(c.points[c.points.length - 1].lon)],
    maxDistM: r2(Math.max(...c.points.map((p) => haversineDistance(wp.lat, wp.lon, p.lat, p.lon)))),
    radiusM: r2(c.radiusM),
  };
  // Inbound heading north into WP; the next waypoint `deltaDeg` to the left (negative) or right.
  const corner = (deltaDeg: number, spec: CornerSpec, inM = 1000, outM = 1000) =>
    summary(cornerPath(at(180, inM), WP, at((360 + deltaDeg) % 360, outM), spec));

  const specs: Record<string, CornerSpec> = {
    'fillet r80': { kind: 'fillet', radiusM: 80 },
    'flyOver r80': { kind: 'flyOver', radiusM: 80 },
    'flyOverS r80': { kind: 'flyOverS', radiusM: 80 },
    'flyInto r80': { kind: 'flyInto', radiusM: 80 },
    'flyAround l75 r80': { kind: 'flyAround', loiterM: 75, radiusM: 80 },
    'flyOver r80 lead 100': { kind: 'flyOver', radiusM: 80, leadM: 100 },
  };
  const geometry: Section = {};
  for (const [name, spec] of Object.entries(specs)) {
    for (const d of [20, 45, 90, 135, 170]) {
      geometry[`${name} ${d} left`] = corner(-d, spec);
      geometry[`${name} ${d} right`] = corner(d, spec);
    }
  }

  const shortLegs: Section = {
    'fillet r80 90, outbound 50 m': corner(90, specs['fillet r80'], 1000, 50),
    'fillet r80 90, outbound 100 m': corner(90, specs['fillet r80'], 1000, 100),
    'flyOver r80 lead 2000 90, inbound 1000 m': corner(90, { kind: 'flyOver', radiusM: 80, leadM: 2000 }),
    'flyOver r80 90, outbound 100 m': corner(90, specs['flyOver r80'], 1000, 100),
    'flyOverS r80 90, outbound 300 m': corner(90, specs['flyOverS r80'], 1000, 300),
    'flyInto r80 90, inbound 150 m': corner(90, specs['flyInto r80'], 150, 1000),
    'flyAround l75 r80 135, inbound 100 m': corner(135, specs['flyAround l75 r80'], 100, 1000),
    'courseChangeDeg 135': courseChangeDeg(at(180, 1000), WP, at(135, 1000)),
    'courseChangeDeg zero leg': courseChangeDeg(WP, WP, at(90, 1000)),
  };

  const SETTINGS: Record<string, TurnSettings> = {
    'inav10 flyby': { system: 'inav10', bankDeg: 35, refSpeedMs: 15, turnMode: 1, trackingM: 0 },
    'inav10 flyover': { system: 'inav10', bankDeg: 35, refSpeedMs: 15, turnMode: 2, trackingM: 0 },
    'inav10 flyover tracking': { system: 'inav10', bankDeg: 35, refSpeedMs: 15, turnMode: 2, trackingM: 2 },
    'inav10 flyinto': { system: 'inav10', bankDeg: 35, refSpeedMs: 15, turnMode: 3, trackingM: 0 },
    'inav10 direct': { system: 'inav10', bankDeg: 35, refSpeedMs: 15, turnMode: 0, trackingM: 0 },
    'inav9 off': { system: 'inav', bankDeg: 35, refSpeedMs: 15, smoothing: 0, loiterM: 0, trackingM: 0 },
    'inav9 on': { system: 'inav', bankDeg: 35, refSpeedMs: 15, smoothing: 1, loiterM: 75, trackingM: 0 },
    'inav9 on-cut': { system: 'inav', bankDeg: 35, refSpeedMs: 15, smoothing: 2, loiterM: 75, trackingM: 0 },
    'inav9 off tracking': { system: 'inav', bankDeg: 35, refSpeedMs: 15, smoothing: 0, loiterM: 0, trackingM: 2 },
    'inav9 on tracking': { system: 'inav', bankDeg: 35, refSpeedMs: 15, smoothing: 1, loiterM: 75, trackingM: 2 },
    'inav9 on-cut tracking': { system: 'inav', bankDeg: 35, refSpeedMs: 15, smoothing: 2, loiterM: 75, trackingM: 2 },
    arduplane: { system: 'arduplane', wpRadiusM: 90, l1Period: 17, l1Damping: 0.75, cruiseMs: 18, rollLimitDeg: 45 },
    px4: { system: 'px4', npfgPeriod: 10, npfgDamping: 0.7, trimMs: 15, rollLimitDeg: 50 },
  };
  const models: Section = {};
  for (const [name, s] of Object.entries(SETTINGS)) {
    models[name] = {
      approximate: turnPreviewApproximate(s),
      system: turnSettingsSystem(s),
      specs: [20, 45, 90, 135, 170].map((deltaDeg) => [deltaDeg, cornerSpec(s, { deltaDeg, speedMs: null, acceptM: 0 })]),
      'mission speed 25': cornerSpec(s, { deltaDeg: 90, speedMs: 25, acceptM: 0 }),
      'speed floor': cornerSpec(s, { deltaDeg: 90, speedMs: 1, acceptM: 0 }),
      'accept 30': cornerSpec(s, { deltaDeg: 90, speedMs: null, acceptM: 30 }),
    };
  }

  // INAV: square with a jump back over it once, a speed on WP3, a POI after WP4, a hold and a fly-by-home.
  const e7 = (p: GeoPoint) => ({ lat: Math.round(p.lat * 1e7), lon: Math.round(p.lon * 1e7) });
  const iwp = (n: number, action: WpAction, p: GeoPoint | null, p1 = 0, p2 = 0, flag = 0): Waypoint => ({
    number: n, action, ...(p ? e7(p) : { lat: 0, lon: 0 }), altitude: 5000, p1, p2, p3: 0, flag,
  });
  const sq = [at(0, 0), at(0, 600), at(45, 849), at(90, 600)];
  const inavMission = [
    iwp(1, WpAction.Waypoint, sq[0]), iwp(2, WpAction.Waypoint, sq[1]), iwp(3, WpAction.Waypoint, sq[2], 2500),
    iwp(4, WpAction.Waypoint, sq[3]), iwp(5, WpAction.Jump, null, 1, 1), iwp(6, WpAction.Waypoint, at(135, 500)),
    iwp(7, WpAction.SetPoi, at(135, 900)), iwp(8, WpAction.Waypoint, at(180, 700)),
    iwp(9, WpAction.Waypoint, null, 0, 0, 0x48), iwp(10, WpAction.Waypoint, at(270, 500)),
    iwp(11, WpAction.PosholdTime, at(300, 700), 10), iwp(12, WpAction.Waypoint, at(330, 400)), iwp(13, WpAction.Land, at(0, 300)),
  ];
  const home = at(200, 300);
  const inav: Section = {};
  for (const name of ['inav10 flyby', 'inav10 flyinto', 'inav9 on', 'inav9 on-cut']) {
    inav[name] = inavTurnPreview(inavMission, home, SETTINGS[name]).map((c) => summary(c, c.wp));
  }
  inav['inav10 flyby, no home'] = inavTurnPreview(inavMission, null, SETTINGS['inav10 flyby']).length;
  // A POI or a heading item after the corner waypoint changes nothing: the turn goes to the next flown waypoint.
  for (const [name, mod] of [['poi', iwp(3, WpAction.SetPoi, at(300, 900))], ['heading', iwp(3, WpAction.SetHead, null, 90)]] as const) {
    const m = [iwp(1, WpAction.Waypoint, at(180, 600)), iwp(2, WpAction.Waypoint, WP), mod, iwp(4, WpAction.Waypoint, at(90, 600))];
    for (const sn of ['inav10 flyby', 'inav10 flyinto', 'inav9 on-cut']) {
      inav[`${sn}, ${name} after the corner`] = inavTurnPreview(m, null, SETTINGS[sn]).map((c) => [c.at.label, summary(c, c.wp)]);
    }
  }

  // ArduPlane: take-off at the start, a DO_CHANGE_SPEED, a waypoint with an acceptance radius, an RTL in between.
  const awp = (command: number, p: GeoPoint | null, param1 = 0, param2 = 0): ArduWaypoint => ({
    command, frame: p ? 3 : 2, param1, param2, param3: 0, param4: 0, ...(p ? e7(p) : { lat: 0, lon: 0 }), alt: 80, autocontinue: true,
  });
  const arduMission = [
    awp(CMD.NAV_TAKEOFF, null, 10), awp(CMD.NAV_WAYPOINT, at(0, 500)), awp(CMD.DO_CHANGE_SPEED, null, 0, 24),
    awp(CMD.NAV_WAYPOINT, at(45, 1000), 0, 40), awp(CMD.NAV_WAYPOINT, at(100, 900)), awp(CMD.NAV_RETURN_TO_LAUNCH, null),
    awp(CMD.NAV_WAYPOINT, at(160, 800)), awp(CMD.NAV_WAYPOINT, at(220, 900)), awp(CMD.NAV_LOITER_UNLIM, at(260, 600)),
  ];
  const ctx = arduPosContext('ardupilot', arduMission, null, { planned: at(180, 200), replayHome: null });
  const ardu: Section = {};
  for (const name of ['arduplane', 'px4']) {
    const c = name === 'px4' ? arduPosContext('px4', arduMission, null, NO_TAKEOFF_FALLBACK, { vehicleClass: 'plane', start: at(180, 200) }) : ctx;
    ardu[name] = arduTurnPreview(arduMission, c, null, SETTINGS[name]).map((p) => summary(p, p.wp));
  }

  const none: RouteCommand = { point: null, jump: null };
  const pt = (lat: number): RouteCommand => ({ point: { lat, lon: 8, altM: 0, altRef: 'rel', legSpeedMs: null }, jump: null });
  const trace = traceRoute([pt(47), pt(47.001), { point: null, jump: null, breaksPath: true }, none, pt(47.002), { point: null, jump: { targetIndex: 0, repeats: 1 } }]);

  // Heights of the 3D drawing: the start on the inbound leg, the end on the outbound leg, linear along the line.
  const hRun = (hp: number | null, hw: number | null, hn: number | null, d: number) => [[
    { ...at(180, 1000), corner: false, h: hp }, { ...WP, corner: true, h: hw }, { ...at((360 + d) % 360, 1000), corner: false, h: hn },
  ]];
  const hSummary = (spec: CornerSpec, hp: number | null, hw: number | null, hn: number | null, d = 90) => {
    const c = previewCorners(hRun(hp, hw, hn, d), () => spec)[0];
    const h = c?.heights;
    return c && { kind: c.kind, heights: h && { first: r2(h[0]), last: r2(h[h.length - 1]), min: r2(Math.min(...h)), max: r2(Math.max(...h)), n: h.length } };
  };
  const heights: Section = {
    'fillet r80, climb into level': hSummary(specs['fillet r80'], 100, 200, 200),
    'fillet r80, level into climb': hSummary(specs['fillet r80'], 200, 200, 300),
    'flyOver r80, descending': hSummary(specs['flyOver r80'], 300, 200, 100),
    'flyInto r80, descending': hSummary(specs['flyInto r80'], 300, 200, 100),
    'fillet r80, next without height': hSummary(specs['fillet r80'], 100, 200, null),
    'fillet r80, corner without height': hSummary(specs['fillet r80'], 100, null, 200),
    'inav10 flyby mission': inavTurnPreview(inavMission, home, SETTINGS['inav10 flyby'], { start: 0, at: (i) => (i === 8 ? null : 100 + 10 * i) })
      .map((c) => [c.at.label, c.heights && [r2(c.heights[0]), r2(c.heights[c.heights.length - 1])]]),
    'inav10 flyby mission, no heights': inavTurnPreview(inavMission, home, SETTINGS['inav10 flyby']).map((c) => c.heights),
  };

  // Line capture (ArduPlane / PX4): lead, end, path length, overshoot beyond the outbound leg, tightest radius
  // against the bank limit's V²/a, and whether the right turn mirrors the left one.
  const pathLen = (c: CornerPath) => c.points.slice(1).reduce((sum, p, k) => sum + haversineDistance(c.points[k].lat, c.points[k].lon, p.lat, p.lon), 0);
  const lc = (c: CornerPath | null, vMin: number) => c && {
    ...summary(c), leadM: c.leadM == null ? null : r2(c.leadM), overshootM: c.overshootM == null ? null : r2(c.overshootM),
    pathM: r2(pathLen(c)), radiusOk: c.radiusM >= vMin - 0.01,
  };
  const mirrors = (a: CornerPath | null, b: CornerPath | null) => !!a && !!b && a.points.length === b.points.length
    && a.points.every((p, k) => Math.abs(p.lat - b.points[k].lat) < 1e-9 && Math.abs((p.lon - WP.lon) + (b.points[k].lon - WP.lon)) < 1e-9);
  const lineCapture: Section = {};
  for (const [sys, speeds] of [['arduplane', [15, 25]], ['px4', [15, 25]]] as const) {
    const st = SETTINGS[sys];
    const roll = st.system === 'arduplane' || st.system === 'px4' ? st.rollLimitDeg : 45;
    for (const v of speeds) {
      const vMin = (v * v) / (9.80665 * Math.tan((roll * Math.PI) / 180));
      for (const d of [30, 90, 125, 170]) {
        const spec = cornerSpec(st, { deltaDeg: d, speedMs: v, acceptM: 0 });
        const l = cornerPath(at(180, 1000), WP, at(360 - d, 1000), spec);
        const r = cornerPath(at(180, 1000), WP, at(d, 1000), spec);
        lineCapture[`${sys} ${v} m/s ${d} left`] = lc(l, vMin);
        lineCapture[`${sys} ${v} m/s ${d} right`] = lc(r, vMin);
        lineCapture[`${sys} ${v} m/s ${d} mirrors`] = mirrors(l, r);
      }
    }
    lineCapture[`${sys} 15 m/s 90, acceptance 30`] = lc(cornerPath(at(180, 1000), WP, at(90, 1000), cornerSpec(st, { deltaDeg: 90, speedMs: 15, acceptM: 30 })), 0);
    lineCapture[`${sys} 25 m/s 90, outbound 150 m`] = lc(cornerPath(at(180, 1000), WP, at(90, 150), cornerSpec(st, { deltaDeg: 90, speedMs: 25, acceptM: 0 })), 0);
    lineCapture[`${sys} 15 m/s 3`] = lc(cornerPath(at(180, 1000), WP, at(3, 1000), cornerSpec(st, { deltaDeg: 3, speedMs: 15, acceptM: 0 })), 0);
  }

  // A fly-over whose straight only repeats the leg: dropped or cut to the arc; at 90° unchanged.
  const trim: Section = {
    'flyOver r33 10': corner(10, { kind: 'flyOver', radiusM: 33 }),
    'flyOver r200 15': corner(15, { kind: 'flyOver', radiusM: 200 }),
    'flyOver r33 90': corner(90, { kind: 'flyOver', radiusM: 33 }),
  };

  // INAV 7-9: tracking on ends every exit on the leg, off points it at the next waypoint.
  const legacyTracking: Section = {};
  for (const name of ['inav9 off', 'inav9 on', 'inav9 on-cut', 'inav9 off tracking', 'inav9 on tracking', 'inav9 on-cut tracking']) {
    legacyTracking[name] = corner(90, cornerSpec(SETTINGS[name], { deltaDeg: 90, speedMs: null, acceptM: 0 }));
  }

  return {
    geometry, shortLegs, models, inav, ardu, heights, lineCapture, trim, legacyTracking,
    traceRoute: { sources: trace.sources, breakBefore: trace.breakBefore },
  };
}

// ── Entry points ─────────────────────────────────────────────────────────────

export async function goldenResult(dir: string): Promise<Record<string, Section>> {
  const files = readdirSync(dir).filter((f) => !NOT_FIXTURES.has(f)).sort();
  const unlisted = files.filter((f) => !(f in ARDU_FIXTURES) && !INAV_FIXTURES.includes(f));
  if (unlisted.length) throw new Error(`fixtures not listed in mission-golden-entry.ts: ${unlisted.join(', ')}`);
  // A checkout with CRLF must give the same result.
  const read = (f: string) => readFileSync(join(dir, f), 'utf8').replace(/\r\n/g, '\n');

  const out: Record<string, Section> = {};
  for (const [f, fx] of Object.entries(ARDU_FIXTURES)) out[f] = await arduCase(f, read(f), fx);
  for (const f of INAV_FIXTURES) out[f] = await inavCase(JSON.parse(read(f)) as Waypoint[]);
  out['(ardu-catalog)'] = arduCatalog();
  out['(ardu-vehicle)'] = arduVehicle();
  out['(ardu-stored-form)'] = storedFormEdges();
  out['(ardu-anchor)'] = arduAnchor();
  out['(ardu-route)'] = arduRoute();
  out['(ardu-terrain-input)'] = arduTerrain();
  out['(px4-requirement)'] = px4Requirement();
  out['(inav-route)'] = inavRoute();
  out['(ardu-group-move)'] = arduGroupMove();
  out['(ardu-wpl-edges)'] = wplEdges(read('mp-style.waypoints'));
  out['(ardu-plan-edges)'] = planEdges();
  out['(inav-basics)'] = await inavBasics();
  out['(route-stats)'] = routeStats();
  out['(turn-preview)'] = turnPreviewCases();
  out['(ardu-agl)'] = await arduAgl();
  Object.assign(out, await storeSequences());
  return out;
}

export interface LibraryRow { id?: unknown; format?: unknown; waypoints_json?: unknown; content_hash?: unknown; vehicle_class?: unknown }
export interface FormatCounts { rows: number; matching: number; differing: number; skipped: Record<string, number> }

/** Recomputes each row's content hash the way the app does; counts only, nothing of the rows' content. */
export async function libraryCounts(rows: LibraryRow[]): Promise<Record<string, FormatCounts>> {
  const out: Record<string, FormatCounts> = {};
  for (const row of rows) {
    const format = row.format === 'inav' || row.format === 'ardupilot' || row.format === 'px4' ? row.format : 'other';
    const c = (out[format] ??= { rows: 0, matching: 0, differing: 0, skipped: {} });
    const skip = (why: string) => { c.skipped[why] = (c.skipped[why] ?? 0) + 1; };
    c.rows++;
    if (format === 'other') { skip('unknown format'); continue; }
    let wps: unknown = null;
    try {
      if (typeof row.waypoints_json === 'string') wps = JSON.parse(row.waypoints_json);
    } catch {
      wps = null;
    }
    if (!Array.isArray(wps)) { skip('waypoints_json is no JSON array'); continue; }
    let hash: string;
    try {
      if (format === 'inav') {
        const inav = wps as Waypoint[];
        // Same test as missionContentHash: that path would call into Tauri.
        if (inav.some((w) => (w.alt_mode ?? 0) === ALT_MODE_AGL)) { skip('AGL waypoint, hash resolves through Rust'); continue; }
        hash = await missionContentHash(inav);
      } else {
        hash = await arduMissionContentHash(wps as ArduWaypoint[], format, typeof row.vehicle_class === 'string' ? row.vehicle_class : null);
      }
    } catch {
      skip('hash failed on malformed waypoints');
      continue;
    }
    if (hash === row.content_hash) c.matching++;
    else c.differing++;
  }
  return out;
}
