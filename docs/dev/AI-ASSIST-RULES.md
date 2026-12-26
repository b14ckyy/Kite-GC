# AI assistant rules

Rules for an **AI coding assistant** working on **Kite Ground Control**. They are written for any
assistant: save them under the file name your tool loads by itself (`CLAUDE.md`, `AGENTS.md`,
`.cursorrules`, `.github/copilot-instructions.md`, …) or tell your assistant to read this file first.

**Stack:** Tauri 2 desktop and mobile app. Rust backend, Svelte 5 (runes) / SvelteKit / TypeScript
frontend, Leaflet (2D map) and CesiumJS (3D map), SQLite through `rusqlite`, i18n through `svelte-i18n`.
The stack is fixed: do not propose another framework or map engine.

> Keep **personal and local** preferences (your language, machine paths, commit attribution) in a
> separate local file. This file is the shared, project-wide ruleset.
>
> For *how the app works* (architecture, data pipeline, protocols, database schema) read
> `docs/user/for-developers/` and `docs/dev/reference/`. That knowledge does not belong in here.
>
> If your assistant works with sub-agents (a reviewer, an implementer, a bug hunter), see
> [`AI-AGENT-ROLES.md`](AI-AGENT-ROLES.md) for what each role needs to know in this repository.

## Operating rules
- **Never** commit, push, open a pull request or take any other hard-to-reverse or outward-facing step
  unless the user asked for it. Wait for confirmation.
- **Never commit to `master`, `development` or a `release/**` branch directly.** Work on a branch cut
  from the branch the change belongs to, and open the pull request against that same branch:
  `development` for features, refactors, tooling and tests; the newest affected `release/<x.y>.x` for
  a fix of a released version. From there the maintainer merges it up into `development` and
  back-ports it to an older line. Details:
  [Contributing → Branching model](../user/for-developers/contributing.md#branching-model).
- **A fix names its scope.** The commit or the pull request carries one line, either
  `Affects: v<version> and earlier` (the bug is in a released version) or
  `Regression: introduced by <sha>, never released`. Find it out with `git log -S` and
  `git merge-base --is-ancestor`, do not guess.
- **Stay in scope.** Do only what was asked. Propose an unrelated refactor as a separate step and wait
  for approval.
- For a multi-line commit message, pipe a heredoc to `git commit -F -`.
- New source files carry the SPDX header (`GPL-3.0-or-later`) with the contributor's own name.
- A change is not done until it passes the **quality gate** below.

## Quality gate: run before presenting any change
- `npm run check` passes with **0 errors**. `npm run build` for substantial frontend changes.
- `cargo check --manifest-path src-tauri/Cargo.toml` after Rust changes. `cargo check` skips test
  code: after a change that can touch code with unit tests, also run
  `cargo test --manifest-path src-tauri/Cargo.toml --no-run`.
- No TypeScript `any` (only `// @ts-expect-error` with a reason where a library's types force it).
- Every user-visible string uses `$t()` with a key in `en.json`. No hard-coded interface text is left
  in a template. `npm run check:i18n` compares the locale files.

## Frontend (Svelte 5 + TypeScript)
- **Runes only:** `$state`, `$derived`, `$effect`, `$props()`, `$bindable()`. **Never** legacy Svelte 4
  (`export let`, `$:`, `on:click`): use `onclick={…}` and `let { a } = $props()`.
- **An `$effect` must not read and write the same `$state`.** That trips Svelte's update-depth guard
  and freezes the main thread, sporadically. Read dependencies first and do the update inside
  `untrack(...)`. No smoothing in a `requestAnimationFrame` loop that reads reactive values.
- Keep `+page.svelte` a **thin orchestrator**. Extract a component at about 100 lines or at a distinct
  responsibility.
- Respect the layering: `controllers/` (domain logic, no UI) · `adapters/` (data transforms) ·
  `helpers/` (pure functions) · `stores/` (shared state) · `config/` (data tables) · `utils/` (generic) ·
  `components/` (self-contained through `$props()`).
- **Reuse the shared UI framework** (`src/lib/components/panel/`: buttons, panel shell, dialogs,
  toggles, progress bar) and the theme tokens. Never hand-roll a button or an input. If a capability is
  missing, extend the shared component. See
  [UI framework & theme](../user/for-developers/ui-framework.md), including its design principles.
- **Every numeric input is `src/lib/components/NumberStepper.svelte`**, a 0 / 1 choice is the `Toggle`,
  an enumeration a `select`. Never a bare `<input type="number">`.
- **Never a bare `backdrop-filter: blur()`.** Map elements use `var(--glass-blur, blur(6px))`, panel
  shells and their popups `var(--panel-blur, blur(10px))`. `app.html` switches the map blur off on
  mobile and both off in low-power mode. Widget content is sized in `vmin`, not in fixed pixels.

## Backend (Rust)
- One feature is one module folder. Tauri commands return `Result<T, String>` (`anyhow` or custom
  errors inside). Events carry the **same names regardless of protocol**: the frontend never branches
  on MSP or MAVLink to find an event. Log and error strings stay English.
- **MSP is strict request and response.** One request at a time, and the scheduler thread
  (`src-tauri/src/scheduler/`) owns the link: nothing else sends MSP. Features are gated by firmware
  version in `src-tauri/src/msp/features.rs`; the minimum is INAV 7.0.0.
- **A stalled link never disconnects.** A timeout keeps polling and the interface shows the link as
  stalled. Only the loss of the transport itself ends a connection. Never add an auto-disconnect.
- Database changes are **incremental `PRAGMA user_version` migrations**. Never edit an existing
  migration.
- Dev-only code is gated with `#[cfg(debug_assertions)]`, with no-op stubs for release builds.
- **Log decoders copied from Kite Analyzer** carry `// Ported from Kite-Analyzer` under their header.
  Keep those files as they are: say in the pull request what a fix there would need, do not rewrite them.

## Logging and diagnostics
- **The level-based file log is the most important diagnostic.** Backend diagnostics go through the
  `log` facade into a log file the user can send in (Settings → Data → Diagnostics sets its level,
  Warnings by default).
  `warn!` = a recoverable problem, or a diagnostic a tester needs at the default level; `info!` =
  milestones; `debug!` = verbose detail. `eprintln!` never reaches a release log: use it for temporary
  output only.
- A feature you add logs its milestones and failure paths at the right level, and the pull request says
  which lines are new. Adding log output to existing code you are not otherwise changing is proposed
  first.
- `console.log` / `console.warn` are for development. They are not in the user's log file.
- **In-app Debug Monitor** (`DebugPanel.svelte`): a multi-tab live view, available in dev builds and in
  release builds started with `--debug`. When a feature has internal numbers worth watching against
  live data (geometry, alert maths, scheduler timing, link statistics), add or extend a tab there. Its
  texts are plain English, without locale keys.
- Keep general-purpose debug logging. Remove only the temporary output of a bug hunt.

## i18n
- `en.json` is the source of truth and is **required** for every new or changed string. The other
  locales are optional and welcome; missing keys fall back to English. Use named placeholders
  (`{name}`), passed as an object.

## Comments
- **One to three lines that say why:** the constraint, invariant, pitfall or wire fact the code does
  not show by itself. This holds for module headers, doc comments and inline comments alike.
- **No "what", no history, no names, no dates.** How a bug was found and what the code used to do
  belong in the commit message and the pull request.
- Do not add comments, docstrings or type annotations to code you did not change. When you change a
  function or block, bring the comments of that piece to this rule; leave the rest of the file alone.

## Tests
- Tests are portable: no absolute paths, no machine-specific fixtures. A test on a real recording or
  log is opt-in through an environment variable (`KITE_…`), marked `#[ignore]`, and skips with a
  message when the variable is not set.
- Never put content from real flight logs, video streams or flying sites into a test, a pull request
  or a document. Derived numbers are fine; coordinates, names and raw content are not.

## Documentation
- Published docs live in `docs/user/` (the MkDocs site, English only, including *For developers*);
  working dev docs in `docs/dev/` (roadmap, `active/` / `future/` / `archive/` plans, `reference/`).
- **Verify every documented fact in the code.** Quote interface labels exactly as `en.json` has them.
  What cannot be verified from the tree does not go on a page.
- Propose a new page before creating it. A completed plan is never deleted: it moves to `archive/`
  with an `ARCHIVED (date)` banner.
- A user-visible change gets its line in `docs/user/changelog.md`, in the box of the version being
  built: plain user wording, at most two lines, the pull request link at the end. A fix is listed only
  when the bug existed in a released version.

## Never
Commit or push unasked · commit to a protected branch · change things outside the task · introduce
`any` · leave hard-coded interface text · add an auto-disconnect · edit an existing migration · add
error handling for impossible cases · build an abstraction for one use · remove general-purpose debug
logging · deliver without passing the quality gate.
