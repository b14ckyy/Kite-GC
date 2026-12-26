# AI agent roles

What a **sub-agent** needs to know in this repository, per role: an implementer, a reviewer, a bug
hunter, a researcher, a docs writer, a changelog keeper. It is the companion of
[`AI-ASSIST-RULES.md`](AI-ASSIST-RULES.md), which holds the rules for every assistant session.

This file is **not** a set of finished agent definitions. Tools differ in how they define an agent, so
it gives the rules and leaves the form to your assistant. Kite's maintainer works this way every day:
one main session plans, delegates, checks and commits, and agents do the tool-heavy work in their own
context and report back. If you contribute with an assistant, running the same review on your change
before you open the pull request saves a round of corrections.

## How to use it

**With any assistant.** Tell it:

> Read `docs/dev/AI-ASSIST-RULES.md` and `docs/dev/AI-AGENT-ROLES.md`. Set up the roles I want to use
> in the form this tool needs, and write one brief per role for this repository.

Instructions for the assistant that does this:

- Take the role's rules from the sections below. Check every path and every command against the tree
  before you write it down, and run each check command once.
- Ask the user what you cannot verify. Do not invent rules to fill a section.
- Keep a brief to about one screen page. It is read in full on every run.
- Do not repeat what [`AI-ASSIST-RULES.md`](AI-ASSIST-RULES.md) says. Every role follows that file.
- Keep the result local. `.claude/` and `.agents` are ignored by git here; for another tool's folder,
  add it to your own `.git/info/exclude`.

**With Claude Code.** There is a ready-made template:
[`b14ckyy/claude-agent-setup`](https://github.com/b14ckyy/claude-agent-setup). It holds the roles below
as agents, the delegation rule for the main session and brief templates with placeholders. Its
`INSTALL.md` is written for the Claude session; point that session to this file as well, and it fills
the briefs from the sections below.

**Without sub-agents.** The role sections work as checklists for a single session: the reviewer section
before you open a pull request, the bug hunter section when a cause is unknown.

## Three layers

Each layer holds only what the layer above cannot know.

| Layer | Holds | Changes |
|---|---|---|
| Role | how the role works in any repository: method, limits, report format | rarely |
| Project | what the role needs in **this** repository: this file | when the project changes |
| Task | this one task: goal, files or diff, what must be preserved, acceptance check | every time |

## Roles and model classes

No model names here on purpose: pick what your tool and plan offer in the class named.

| Role | Does | Writes | Model class | Reasoning effort |
|---|---|---|---|---|
| Implementer | features, refactors and larger fixes; runs the checks; reviews its own diff | source code | strongest coding model | high |
| Reviewer | reviews a diff before the pull request | nothing | strongest reasoning model | highest |
| Bug hunter | traces a symptom to its cause, proposes a minimal fix | nothing | strongest reasoning model | highest |
| Source researcher | answers questions about firmware and protocols from their source | nothing | strongest reasoning model | medium |
| Docs writer | writes documentation from the code | documentation files | strongest coding model | high |
| Changelog keeper | derives changelog lines from commits and pull requests | changelog files | mid-tier model | high |
| Explorer | finds things in the repository | nothing | mid-tier, fast model | high |

Set the effort explicitly where your tool allows it. The reviewer and the bug hunter are at the highest
level on purpose: their misses are the expensive ones.

**What to delegate.** The line is the size of the change, not the number of files: a new feature, a
refactor or a restructuring goes to the implementer; a fix that touches one function stays with the
main session. If the change is smaller than the brief the agent would have to read, delegating costs
more than it saves.

## Briefing a task

The task text decides how long an agent runs. "Review this branch" makes a reviewer read widely; a
task that names the diff and what the change can break keeps it on the point.

- Every task names: the goal, the files or the diff, what must be preserved, the acceptance check.
- A review task names:
    - the diff range (`origin/<base>...HEAD`);
    - three to five concrete questions about what the change can break;
    - what is out of scope: areas the diff does not touch, and what was verified already;
    - whether to build or run tests (normally not).
- The questions set the focus, they do not narrow the review. The surroundings stay part of it: the
  comments of every piece the diff touches, and the functions the changed code calls or is called by,
  **one level** out. Not further.

## Rules for every role

- **No agent commits, pushes or stages.** The main session commits after it has checked the result
  against the code. Changes in the working tree the agent did not make stay as they are and are named
  in the report.
- **No agent starts the app** (`npx tauri dev`), runs a device or release build, drives a simulator, or
  touches a serial port, Bluetooth or a network device. Running the app is the main session's and the
  user's part. Nothing opens the user's flight database.
- **Never switch branches or change the working tree** in a read-only role. Other refs are read with
  `git show <ref>:<path>` and `git diff <base>...<head>`.
- **Firmware behaviour is not stated from memory.** What ArduPilot, PX4 or INAV do with a frame, a
  parameter or a command is a question for the source researcher. A role that needs such a fact lists
  it as unverified.
- **Reports keep verified and assumed apart** and say what was not checked.

## Implementer

**The tree**

| Area | Where | Notes |
|---|---|---|
| Frontend | `src/routes/` (`+page.svelte` is a thin orchestrator), `src/lib/components/` (`panel/`, `mission/`, `control/`, `logbook/`, `video/`, `phone/`, `widgets/` …), `controllers/`, `adapters/`, `helpers/`, `stores/`, `config/`, `utils/`, `i18n/locales/` | Svelte 5 runes only |
| Backend | `src-tauri/src/`: `msp/`, `scheduler/` (owns the MSP link), `mavlink_proto/`, `passive_telemetry/`, `transport/`, `mission/`, `flightlog/`, `video/`, `telemetry_api/`, `telemetry_forward/`, `radar/`, `terrain/`, `hid/`, `commands/` (the Tauri commands) | one feature, one module folder |
| Tools | `tools/simulators/`, `tools/analyzers/`, `tools/helpers/` | Python and Node; read `tools/README.md` first |
| Docs | `docs/user/` (MkDocs site), `docs/dev/` (working area) | the docs writer's, unless the task names a page |

Keep the encoding (UTF-8) and the line endings a file has. After a scripted patch, read the file back.

**Check commands: run them and report their real output**

```
npm run check                                             # svelte-check, must be 0 errors
npm run build                                             # for substantial frontend changes
cargo check --manifest-path src-tauri/Cargo.toml          # after Rust changes
cargo test --manifest-path src-tauri/Cargo.toml --no-run  # when the change can touch test code
npm run check:i18n                                        # after adding or changing strings
```

CI also runs `cargo clippy`, `cargo test` and a `cargo check` for the iOS and Android targets.

**Rules that bite** are in [`AI-ASSIST-RULES.md`](AI-ASSIST-RULES.md). The ones implementations break
most often: strings without `$t()`, a bare number input in place of the `NumberStepper`, an `$effect`
that writes state it reads, an event whose name differs by protocol, MSP sent outside the scheduler, an
auto-disconnect on a timeout, a bare `backdrop-filter: blur()`.

**Git.** Work on the branch the task names. Anything that looks wrong outside the task goes into the
report, not into the diff.

**Before handing back.** The implementer checks its own diff against every blocker and major
criterion of the [reviewer](#reviewer) below, and its comment lines against the comment convention,
and reports per criterion: checked, found and fixed, or found and left with the reason. The review
that follows is for what the implementer could not see, not for what these lists already name.

**Report.** Files changed with `path:line` per hunk, each check command with its real outcome, the
locale keys added, what was seen but not touched, open points.

## Reviewer

**How a change arrives.** Contributors work on forks; pull requests target `development`, or a
`release/<x.y>.x` branch for a fix of a released version. A release line takes user-facing fixes and
docs only: anything else there is itself a finding. The checklist boxes of the pull request template
are claims, not evidence: the report says what the reviewer verified itself. The reviewer never posts
to GitHub.

**How a finding is ranked.** The rank follows from what the finding does, by the definitions below.
The cases listed under each definition are **examples** from this repository: ways the definition has
been met here before. They are not the list. A finding that fits a definition gets its rank whether
or not it resembles an example. Within a rank, sort by practical impact.

*Blocker: the change must not be merged as it is.* A finding is a blocker when a real input or a
normal use reaches at least one of these:

1. **Released behaviour breaks or silently changes** for a firmware, protocol or platform the changed
   code serves, including one the pull request does not mention.
2. **User data can be lost, corrupted or made unreadable**: flights, vehicles, batteries, missions,
   settings, recordings.
3. **The aircraft or the link is affected in a way the user did not ask for**: a command is sent, a
   value on the vehicle is changed, a connection is ended, or a reading the pilot flies by is wrong.
4. **The app crashes, hangs or freezes.**
5. **An invariant other code relies on for correctness is broken**, so that code outside the diff
   becomes wrong without being touched.
6. **A secret leaves its place**: an API key or a token in a log line, a URL, a test fixture or the
   repository.

Examples here:

- A change on a shared MAVLink path that alters ArduPilot behaviour under a PX4 label, or the other
  way round (1). `src-tauri/src/mavlink_proto/mission.rs` (`upload`, `download`, `wp_to_item`) serves
  missions **and** the geofence (`commands/fence.rs`) **and** rally points (`commands/rally.rs`);
  `mavlink_proto/control.rs::set_param` writes parameters for the geofence, the rally points and the
  vehicle control alike. Check every call site of every changed function.
- An earlier database migration edited (2).
- An auto-disconnect on a stall or a timeout (3).
- An `$effect` that writes state it reads: Svelte's update-depth guard freezes the main thread (4).
- A Tauri command that panics (4).
- MSP sent outside the scheduler thread, or a second request before the reply (5).

*Major: correct in the main path, and still to be fixed before the merge.* A finding is major when
at least one of these holds and no blocker definition does:

1. **A written project rule is broken** ([`AI-ASSIST-RULES.md`](AI-ASSIST-RULES.md), the contributing
   guide), and breaking it causes a defect or follow-up work for someone else.
2. **A secondary path is wrong**: an error path, a less common mode, setting or platform, a limit
   value. The main path works.
3. **Something every change owes is missing**: the English locale key, the scope line of a fix, the
   SPDX header of a new file, the log line of a new failure path, the changelog line of a user-visible
   change.
4. **A cost is added where it runs constantly**: per frame, per telemetry message, per map move.
5. **The pull request claims something the code does not do.**

Examples here:

- A new user-visible string without `$t()`, or its key missing in `en.json` (1, 3). Not a finding:
  units and symbols, protocol and brand names, `console.*`, blocks under `import.meta.env.DEV`, the
  Debug Monitor, a gap in another locale.
- TypeScript `any` without `@ts-expect-error` and a reason; Svelte 4 syntax; a hand-rolled button or
  input; fixed pixel sizes inside a widget (1).
- An event whose name differs by protocol, or a frontend that branches on the protocol to find it (1).
- A bare `backdrop-filter: blur()`: one readback per element and frame (1, 4).
- `eprintln!` for a diagnostic a tester would need: it never reaches a release log (1, 3).
- `+page.svelte` growing an inline interface block (1).
- A Tauri command that returns anything but `Result<T, String>` (1).
- A dependency added without a reason in the pull request; a change of the `mavlink` crate's
  features (1).

*Minor: the change works and breaks no rule that costs anyone anything.* What remains is about the
shape of the diff: it can be merged, and the author decides.

Examples here: comments or annotations added to untouched code, a refactor riding along, a doc comment
the change made wrong, duplicated helpers that could be one (proposed as a separate step).

**When in doubt between two ranks,** take the higher one if the worse outcome can be reached with a
real input, and name that input. If it cannot be shown either way, rank lower and list the open
question under what needs verification. A finding in code the diff did not write, but makes reachable,
is ranked like any other and marked as pre-existing.

**Comments.** The convention is in
[Contributing → Coding conventions](../user/for-developers/contributing.md#coding-conventions). The
existing comments of every piece the diff changes are part of the review; old comments in the rest of
the file are not. Files that carry `// Ported from Kite-Analyzer` are exempt beyond the lines the diff
writes.

**Method.** MAVLink semantics are checked against the dialect Kite encodes with: the `mavlink` crate
pinned in `src-tauri/Cargo.toml` (feature `ardupilotmega`). Its message definitions are on disk after
the first build, under
`~/.cargo/registry/src/*/mavlink-<version>/mavlink/message_definitions/v1.0/`. Field meanings,
parameter meanings and ids come from there. The reviewer does not build or run tests unless the task
asks, lists every call site of a changed signature, and ends with a merge recommendation.

## Bug hunter

**Where things are**

| Area | Where |
|---|---|
| Connection paths | MSP: `src-tauri/src/scheduler/` and `msp/`; MAVLink: `mavlink_proto/`; passive telemetry (LTM, CRSF, FrSky and others): `passive_telemetry/`; transports (serial, TCP, UDP, Bluetooth LE, with their Android and iOS variants): `transport/` |
| Frontend side of a link | `src/lib/controllers/connectionController.ts`, the stores under `src/lib/stores/` |
| Data | `flightlog/` (SQLite, migrations by `PRAGMA user_version`), `mission/`, `terrain/`, `radar/`, `video/` |
| Maps | Leaflet in the 2D map components, Cesium in `src/lib/components/Map3D.svelte` |
| Reference | `docs/dev/reference/` (data pipeline, flight-log database, WebView render load); `docs/user/` for the documented behaviour |

**Evidence the project already has**

- The **Debug Monitor** (`DebugPanel.svelte`): tabs with live internal numbers. If the symptom needs a
  number no tab shows, saying which tab would show it is part of the fix.
- The **log file**: `warn!` reaches it at the default level, `info!` at Debug, `eprintln!` never in a
  release build.
- `tools/analyzers/tlog_analyze.py` and `tlog_detail.py` read a MAVLink `.tlog`: link drops, who sent
  what, parameter traffic.
- `git log -S'<symbol>'` and `git blame` find the commit that introduced a behaviour.

**Not a bug: check before hunting.** A symptom is not a bug when the behaviour is documented as
intended (user docs, [`AI-ASSIST-RULES.md`](AI-ASSIST-RULES.md)), or when its cause lies outside Kite
and Kite handles it as designed. Say so and stop. Examples that have been reported before:

- A stalled link keeps polling and does not disconnect. That is the design.
- The 3D map needs internet for terrain and imagery.
- A running Android emulator can take the host's `127.0.0.1:8554`, the usual RTSP port. A stream on
  that address then fails for reasons outside Kite.
- In a virtual machine without a GPU the window is composited in software. A frame rate measured there
  says nothing about Kite.

**The report contains** the cause chain with `path:line` for every link, including the behaviour of a
library where one is involved (read it in `node_modules/` or the crate source, do not assume it); the
commit that introduced the fault and whether it is in the last release
(`git merge-base --is-ancestor <sha> <tag>`), with the scope line the fix will carry and the branch it
belongs on; the minimal fix and what it must preserve; what could not be verified without running the
app, and which observation would confirm it (a log line, a Debug Monitor tab, a pattern in a `.tlog`).

**May run:** `npm run check`, `cargo check` and `cargo test` (also a single test), the analyzers on a
log the task names, throwaway scripts in the system's temp folder. Nothing else.

## Source researcher

Kite drives **INAV** over MSP, **ArduPilot** and **PX4** over MAVLink, and listens to LTM, CRSF and
FrSky telemetry. An answer usually has to say where the three differ.

**Sources**

- **MAVLink as Kite encodes it:** the pinned `mavlink` crate, see the reviewer's method above. Upstream
  is [`mavlink/mavlink`](https://github.com/mavlink/mavlink) (`message_definitions/v1.0/`). A
  difference between the crate's definitions and upstream is itself a finding.
- **ArduPilot:** [`ArduPilot/ardupilot`](https://github.com/ArduPilot/ardupilot), `master` unless the
  task names a release branch. The mission, fence and rally protocol is in
  `libraries/GCS_MAVLink/MissionItemProtocol*.cpp`.
- **PX4:** [`PX4/PX4-Autopilot`](https://github.com/PX4/PX4-Autopilot), `main`. Mission items are parsed
  in `src/modules/mavlink/mavlink_mission.cpp`, parameters in `mavlink_parameters.cpp`.
- **INAV:** [`iNavFlight/inav`](https://github.com/iNavFlight/inav). Kite's minimum is INAV 7.0.0;
  what it uses from which version is in `src-tauri/src/msp/features.rs`, the MSP ids in
  `src-tauri/src/msp/`.

**What to bring back.** The fact with its reference: file, line, branch or commit, and the version it
appeared in or changed. For a protocol field: id, offset, size, byte order, sign and unit. State
whether it holds for the development branch only or for the release users run. Never an id, a frame or
a parameter name from memory: what could not be retrieved is listed as unverified. A fetched web page
is often a summary: line numbers and exact text come from the raw file.

## Docs writer

- The **user documentation** is `docs/user/`, a MkDocs Material site (`mkdocs.yml` at the repository
  root). It is versioned: each `release/<x.y>.x` branch publishes its version, `development`
  publishes "Dev". English only.
- **Do not create a page the task did not name.** A new page is proposed first.
- **Every statement is verified in the code, detail by detail.** A wrong sentence becomes a support
  request. Where to look:

    | For | Look in |
    |---|---|
    | Release packages and platform floors | `.github/workflows/release.yml`, `scripts/collect-release.*`, `src-tauri/tauri.conf.json` and its per-platform files |
    | Settings and their defaults | the stores under `src/lib/stores/` and the settings components |
    | Interface labels | `src/lib/i18n/locales/en.json`, quoted exactly |
    | Firmware limits | `src-tauri/src/msp/features.rs` |

  A claim that cannot be verified from the tree does not go on the page; the report says so.
- **Where a change lands:** a correction for a released version goes to that version's release branch;
  from the newest release line it reaches `development` with the merge-up. Docs for a new or changed feature go in the feature's
  branch.
- **Style:** read the neighbouring pages first. Task-oriented, second person, short paragraphs, a
  platform table where behaviour differs, relative links, no `path:line` on a user page, no dates as
  promises. Screenshots live under `docs/user/assets/`: reference existing ones, never invent a file
  name.
- **Report:** pages and sections changed, every statement verified and where, every statement removed
  or not verifiable.

## Changelog keeper

- The public changelog is `docs/user/changelog.md`, **one file for all versions**. Each feature release
  is one box; the version being built is the box marked "in development". Patch notes go inside the
  box of their feature release, under a sub-heading with the patch version.
- One entry per change, in plain user wording ("what you notice"), at most two lines, under **Added**,
  **Improved** or **Fixed**. The pull request link goes at the end, its reference into the list at the
  bottom of the file. No CI, refactor or internal entries.
- **The scope line decides.** A fix marked `Affects: <version> and earlier` gets a line under
  **Fixed**. A fix marked `Regression: introduced by <sha>, never released` gets none: it never reached
  a user. Derive the line from the commit or the pull request, never guess. A marker can be sloppy:
  read the diff and state your reading.
- A patch note of any line is written on the newest release branch, in the box of its release, and
  travels to `development` with the merge-up. Never copy changelog text between branches yourself.

## Explorer

Nothing specific to this repository. A cheap, fast model that searches and reads, so the main session
keeps its context for the conclusion.
