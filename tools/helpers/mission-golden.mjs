#!/usr/bin/env node
// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)
//
// Golden master for the pure mission functions (INAV, ArduPilot, PX4). Runs the fixtures in
// tools/fixtures/missions/ through them (mission-golden-entry.ts lists what is called) and
// compares the result with tools/fixtures/missions/golden.json. mission-golden-stores.ts adds
// step sequences on the mission stores; `invoke` is mission-golden-tauri.ts in the bundle.
//
// Usage: node tools/helpers/mission-golden.mjs [--update | --library <rows.json>]
//        npm run check:mission [-- --update]
//
//   (no flag)   compare with golden.json. Exit 0 when identical, else exit 1 and print the
//               differing JSON paths with the old and the new value (the first 40, then a count).
//   --update    rewrite golden.json from the current code. Only for an intended change: its diff
//               is then part of the review.
//   --library   one-off check on a COPY of real library data. <rows.json> is a JSON array of
//               { id, format, waypoints_json, content_hash, vehicle_class } with format inav, ardupilot or px4.
//               Every content hash is recomputed with the app's own functions; the output is
//               counts per format only (rows, matching, differing, skipped with the reason),
//               never waypoints, names or coordinates. An INAV row with an AGL waypoint is skipped:
//               its hash resolves through Rust.
//
// The entry is bundled with esbuild (a devDependency, so `npm ci` first) into a folder in the OS
// temp dir, imported, and the folder is removed again; only --update writes into the repo.
// Before the comparison every non-integer number is rounded to 12 significant digits, Map and Set become
// sorted arrays, undefined becomes the string "<undefined>" and object keys are sorted, so the
// file does not depend on the Node version. Exit code 2 when the bundle, a fixture or an argument
// fails.

import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { build } from 'esbuild';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '../..');
const ENTRY = join(ROOT, 'tools/helpers/mission-golden-entry.ts');
const FIXTURES = join(ROOT, 'tools/fixtures/missions');
const GOLDEN = join(FIXTURES, 'golden.json');
const MAX_LINES = 40;

const USAGE = 'Usage: node tools/helpers/mission-golden.mjs [--update | --library <rows.json>]';

class Failure extends Error {}

function fail(message) {
  throw new Failure(message);
}

function parseArgs(args) {
  let mode = 'compare';
  let libraryFile = null;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--update' && mode === 'compare') mode = 'update';
    else if (args[i] === '--library' && mode === 'compare') {
      libraryFile = args[++i];
      if (!libraryFile || libraryFile.startsWith('--')) fail(`--library needs a file\n${USAGE}`);
      mode = 'library';
    } else if (args[i] === '--help' || args[i] === '-h') {
      mode = 'help';
    } else {
      fail(`Unexpected argument: ${args[i]}\n${USAGE}`);
    }
  }
  return { mode, libraryFile };
}

async function loadEntry() {
  const dir = mkdtempSync(join(tmpdir(), 'kite-mission-golden-'));
  try {
    const outfile = join(dir, 'entry.mjs');
    await build({
      entryPoints: [ENTRY],
      outfile,
      bundle: true,
      platform: 'node',
      format: 'esm',
      target: 'node20',
      alias: { $lib: join(ROOT, 'src/lib'), '@tauri-apps/api/core': join(ROOT, 'tools/helpers/mission-golden-tauri.ts') },
      // Not the repo's tsconfig: it extends .svelte-kit/, which exists only after `svelte-kit sync`.
      tsconfigRaw: { compilerOptions: { verbatimModuleSyntax: true } },
      logLevel: 'warning',
    });
    return await import(pathToFileURL(outfile).href);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function compareValues(a, b) {
  if (typeof a === 'number' && typeof b === 'number') return a - b;
  const x = JSON.stringify(a);
  const y = JSON.stringify(b);
  return x < y ? -1 : x > y ? 1 : 0;
}

function normalize(v) {
  if (v === undefined) return '<undefined>';
  if (v === null || typeof v === 'string' || typeof v === 'boolean') return v;
  if (typeof v === 'number') {
    if (Number.isNaN(v)) return '<NaN>';
    if (!Number.isFinite(v)) return v > 0 ? '<Infinity>' : '<-Infinity>';
    const r = Number.isInteger(v) ? v : Number(v.toPrecision(12));
    return r === 0 ? 0 : r;
  }
  if (typeof v === 'function') return '<function>';
  if (typeof v === 'bigint') return `${v}n`;
  if (v instanceof Map) {
    return [...v].map(([k, x]) => [normalize(k), normalize(x)]).sort((p, q) => compareValues(p[0], q[0]));
  }
  if (v instanceof Set) return [...v].map(normalize).sort(compareValues);
  if (Array.isArray(v)) return v.map(normalize);
  if (typeof v === 'object') {
    const out = {};
    for (const k of Object.keys(v).sort()) out[k] = normalize(v[k]);
    return out;
  }
  return String(v);
}

const IDENT = /^[A-Za-z_$][\w$]*$/;
const step = (path, key) => {
  if (typeof key === 'number') return `${path}[${key}]`;
  if (!IDENT.test(key)) return `${path}[${JSON.stringify(key)}]`;
  return path ? `${path}.${key}` : key;
};
const isObject = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);

function diff(oldV, newV, path, out) {
  if (Array.isArray(oldV) && Array.isArray(newV)) {
    for (let i = 0; i < Math.max(oldV.length, newV.length); i++) {
      if (i >= oldV.length) out.push([step(path, i), undefined, newV[i]]);
      else if (i >= newV.length) out.push([step(path, i), oldV[i], undefined]);
      else diff(oldV[i], newV[i], step(path, i), out);
    }
  } else if (isObject(oldV) && isObject(newV)) {
    for (const k of [...new Set([...Object.keys(oldV), ...Object.keys(newV)])].sort()) {
      if (!(k in oldV)) out.push([step(path, k), undefined, newV[k]]);
      else if (!(k in newV)) out.push([step(path, k), oldV[k], undefined]);
      else diff(oldV[k], newV[k], step(path, k), out);
    }
  } else if (JSON.stringify(oldV) !== JSON.stringify(newV)) {
    out.push([path, oldV, newV]);
  }
  return out;
}

const shorten = (s, n = 100) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);
const show = (v) => (v === undefined ? '<absent>' : shorten(JSON.stringify(v)));

function describe([path, oldV, newV]) {
  // Serialised files and hash inputs are one long string: show where old and new part.
  if (typeof oldV === 'string' && typeof newV === 'string' && (oldV.length > 60 || newV.length > 60)) {
    let i = 0;
    while (i < oldV.length && oldV[i] === newV[i]) i++;
    const from = Math.max(0, i - 20);
    return `${path} @${i}: ${JSON.stringify(oldV.slice(from, i + 30))} -> ${JSON.stringify(newV.slice(from, i + 30))}`;
  }
  return `${path}: ${show(oldV)} -> ${show(newV)}`;
}

const goldenText = (result) => `${JSON.stringify(result, null, 2)}\n`;

async function main() {
  const { mode, libraryFile } = parseArgs(process.argv.slice(2));
  if (mode === 'help') {
    console.log(USAGE);
    return 0;
  }
  let entry;
  try {
    entry = await loadEntry();
  } catch (e) {
    fail(`Bundling mission-golden-entry.ts failed: ${e.message}`);
  }

  if (mode === 'library') {
    let rows;
    try {
      rows = JSON.parse(readFileSync(libraryFile, 'utf8').replace(/^\uFEFF/, ''));
    } catch (e) {
      fail(`${libraryFile}: ${e.message}`);
    }
    if (!Array.isArray(rows)) fail(`${libraryFile}: not a JSON array`);
    const counts = await entry.libraryCounts(rows);
    for (const format of Object.keys(counts).sort()) {
      const c = counts[format];
      const skipped = Object.values(c.skipped).reduce((s, n) => s + n, 0);
      const why = Object.entries(c.skipped).map(([k, n]) => `${k}: ${n}`).join(', ');
      console.log(`${format}: ${c.rows} rows, ${c.matching} matching, ${c.differing} differing, ${skipped} skipped${why ? ` (${why})` : ''}`);
    }
    if (rows.length === 0) console.log('no rows');
    return 0;
  }

  let result;
  try {
    result = normalize(await entry.goldenResult(FIXTURES));
  } catch (e) {
    fail(`Running the fixtures failed: ${e.stack ?? e.message}`);
  }

  let oldText = null;
  try {
    oldText = readFileSync(GOLDEN, 'utf8');
  } catch {
    oldText = null;
  }

  if (mode === 'update') {
    const text = goldenText(result);
    if (oldText !== null && oldText.replace(/\r\n/g, '\n') === text) {
      console.log(`golden.json unchanged (${Object.keys(result).length} fixtures)`);
    } else {
      writeFileSync(GOLDEN, text);
      console.log(`golden.json written: ${Object.keys(result).length} fixtures, ${Buffer.byteLength(text)} bytes`);
    }
    return 0;
  }

  if (oldText === null) fail('tools/fixtures/missions/golden.json is missing: run with --update first');
  const changes = diff(JSON.parse(oldText), result, '', []);
  if (changes.length === 0) {
    console.log(`mission golden master: ${Object.keys(result).length} fixtures identical`);
    return 0;
  }
  console.log(`mission golden master: ${changes.length} difference(s) against golden.json (old -> new)`);
  for (const c of changes.slice(0, MAX_LINES)) console.log(`  ${describe(c)}`);
  if (changes.length > MAX_LINES) console.log(`  … and ${changes.length - MAX_LINES} more`);
  console.log('An intended change: npm run check:mission -- --update, then review the diff of golden.json.');
  return 1;
}

try {
  process.exitCode = await main();
} catch (e) {
  console.error(e instanceof Failure ? e.message : (e?.stack ?? String(e)));
  process.exitCode = 2;
}
