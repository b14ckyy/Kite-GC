#!/usr/bin/env node
// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)
//
// Checks the INAV index loading of the FC Config list (src/lib/helpers/fcconfig/indexPlan.ts) against a simulated
// FC: a settings table that lacks some metadata entries and carries one the metadata does not know. Every screen
// window must resolve with range reads, remove only rows the FC lacks, and never fill a row from another setting.
//
// Usage: node tools/helpers/fcconfig-index-check.mjs
//        npm run check:fcconfig
//
// The helper is bundled with esbuild (a devDependency, so `npm ci` first) into a folder in the OS temp dir, which is
// removed again. Exit code 0 when every case holds, 1 on a failed case, 2 when the bundle fails.

import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { build } from 'esbuild';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '../..');
const ENTRY = join(ROOT, 'src/lib/helpers/fcconfig/indexPlan.ts');
const OPTIONS = { chunk: 10, slack: 2, maxTries: 3 };
const MAX_ROUNDS = 60;
/** Per screen window over all pumps: past it the loader counts as looping. */
const MAX_STEPS = 400;

async function loadHelper() {
  const dir = mkdtempSync(join(tmpdir(), 'kite-fcconfig-check-'));
  try {
    const outfile = join(dir, 'indexPlan.mjs');
    await build({ entryPoints: [ENTRY], outfile, bundle: true, platform: 'node', format: 'esm', target: 'node20', logLevel: 'silent' });
    return await import(pathToFileURL(outfile).href);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/** Metadata of `n` settings; the FC lacks `lacks` and has `extra` after the named setting. */
function makeFc(n, lacks, extra, opts = {}) {
  const meta = Array.from({ length: n }, (_, i) => `s${String(i).padStart(3, '0')}`);
  const table = meta.filter((_, i) => !lacks.has(i));
  for (const [after, name] of extra) table.splice(table.indexOf(after) + 1, 0, name);
  const at = new Map(table.map((name, i) => [name, i]));
  const stats = { indexReads: 0, nameReads: 0 };
  return {
    meta,
    table,
    stats,
    readRange(first, count) {
      stats.indexReads += count;
      return table.slice(first, first + count).map((name, i) => {
        const index = first + i;
        // The LTO trap: this index answers with its own data but the backend drops the index.
        return { name, index: opts.untrusted === index ? null : index };
      });
    },
    readNames(names) {
      stats.nameReads += names.length;
      return names.filter((nm) => at.has(nm)).map((name) => ({ name, index: at.get(name) }));
    },
    at,
  };
}

/** The controller's pumps over one screen window (list positions a..b), against the simulated FC. A step that
 *  changes the list ends the pump and starts a new one (the list's effect does that); `tries` lives across pumps.
 *  A pump that ends after MAX_ROUNDS without a list change is not restarted in the app: that is a failure here. */
function pass(h, fc, state, a, b, total, tries) {
  const isMeta = (nm) => fc.meta.includes(nm);
  let steps = 0;
  for (;;) {
    let restart = false;
    for (let round = 0; round < MAX_ROUNDS && !restart; round++) {
      if (++steps > MAX_STEPS) throw new Error(`window ${a}..${b} not resolved in ${MAX_STEPS} steps`);
      const before = state.names;
      const gone = new Set(h.absentRows(h.viewOf(state, isMeta, total)));
      if (gone.size) state.names = state.names.filter((nm) => !gone.has(nm));
      const missing = state.names.slice(a, b).filter((nm) => !state.entries.has(nm));
      const step = h.nextStep(h.viewOf(state, isMeta, total), missing, tries, OPTIONS);
      if (!step) return steps;
      if (step.kind === 'range') {
        tries.set(step.target, (tries.get(step.target) ?? 0) + 1);
        Object.assign(state, h.applyRangeReply(state, fc.readRange(step.first, step.count), step.first, step.count, isMeta, total));
      } else {
        const res = fc.readNames(step.names);
        const got = new Set(res.map((e) => e.name));
        for (const e of res) state.entries.set(e.name, e);
        state.names = state.names.filter((nm) => !step.names.includes(nm) || got.has(nm));
      }
      restart = state.names !== before;
    }
    if (!restart) throw new Error(`window ${a}..${b} still unresolved after ${MAX_ROUNDS} rounds without a list change`);
  }
}

function check(cond, message) {
  if (!cond) throw new Error(message);
}

function runCase(h, label, fc, windows, { total = fc.table.length, maxNameReads = Infinity, maxIndexReads = Infinity, untrusted = null } = {}) {
  const state = { names: fc.meta.slice(), entries: new Map() };
  const tries = new Map();
  let rounds = 0;
  for (const [a, b] of windows) {
    rounds += pass(h, fc, state, a, b, total, tries);
    for (const name of state.names.slice(a, b)) check(state.entries.has(name), `${label}: ${name} on screen but neither loaded nor removed`);
  }
  for (const [name, e] of state.entries) {
    check(fc.at.has(name), `${label}: ${name} loaded but not on the FC`);
    if (e.index != null) check(e.index === fc.at.get(name), `${label}: ${name} carries index ${e.index}, FC has ${fc.at.get(name)}`);
  }
  for (const name of fc.meta) {
    if (!state.names.includes(name)) check(!fc.at.has(name), `${label}: ${name} removed although the FC has it`);
  }
  for (const name of fc.table) {
    if (!fc.meta.includes(name) && state.entries.has(name)) check(state.names.includes(name), `${label}: FC-only ${name} lost`);
  }
  // The list must keep the FC's order for every loaded row with an index.
  let last = -1;
  for (const name of state.names) {
    const k = state.entries.get(name)?.index;
    if (k == null) continue;
    check(k > last, `${label}: ${name} (index ${k}) out of order`);
    last = k;
  }
  for (const name of fc.table) {
    if (!fc.meta.includes(name)) check(state.entries.has(name), `${label}: FC-only ${name} not loaded`);
  }
  if (untrusted != null) {
    const e = state.entries.get(fc.table[untrusted]);
    check(e && e.index == null, `${label}: ${fc.table[untrusted]} should be loaded without an index`);
  }
  check(fc.stats.indexReads <= maxIndexReads, `${label}: ${fc.stats.indexReads} index reads (at most ${maxIndexReads})`);
  check(fc.stats.nameReads <= maxNameReads, `${label}: ${fc.stats.nameReads} name reads (at most ${maxNameReads})`);
  console.log(`ok  ${label}: ${rounds} steps, ${fc.stats.indexReads} index reads, ${fc.stats.nameReads} name reads`);
}

const SCREENS = [[0, 30], [650, 680], [300, 330], [100, 130], [670, 700], [400, 430]];

function trailing() {
  const s = new Set();
  for (let i = 690; i < 700; i++) s.add(i);
  return s;
}

function lacking() {
  const s = new Set();
  for (let i = 5; i < 700; i += 17) s.add(i);
  for (let i = 300; i < 320; i++) s.add(i);
  for (let i = 695; i < 700; i++) s.add(i);
  return s;
}

let helper;
try {
  helper = await loadHelper();
} catch (e) {
  console.error(`bundle failed: ${e.message}`);
  process.exit(2);
}

const cases = [
  ['complete table', () => makeFc(700, new Set(), []), { maxNameReads: 0 }],
  ['lacking entries', () => makeFc(700, lacking(), []), { maxNameReads: 0 }],
  ['setting unknown to the metadata', () => makeFc(700, lacking(), [['s110', 'x_fc_only']]), {}],
  ['untrusted index', () => makeFc(700, lacking(), [], { untrusted: 120 }), { untrusted: 120 }],
  ['no setting count', () => makeFc(700, lacking(), []), { total: 0 }],
  ['trailing rows missing, on screen', () => makeFc(700, trailing(), []), { windows: [[690, 700]], maxIndexReads: 600, maxNameReads: 10 }],
  ['trailing rows missing, no setting count', () => makeFc(700, trailing(), []), { windows: [[690, 700]], total: 0, maxIndexReads: 600, maxNameReads: 10 }],
];

let failed = 0;
for (const [label, make, opt] of cases) {
  try {
    runCase(helper, label, make(), opt.windows ?? SCREENS, opt);
  } catch (e) {
    failed++;
    console.error(`FAIL ${e.message}`);
  }
}
process.exit(failed ? 1 : 0);
