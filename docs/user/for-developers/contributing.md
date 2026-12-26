# Contributing

Thanks for your interest in improving Kite Ground Control! Bug reports, fixes, features, translations and
documentation are all welcome.

## Getting started

1. Read **[Building from source](building.md)** and get a dev build running with `just dev`.
2. For anything non-trivial, **open an issue first** to discuss the approach — it saves rework.
3. Pick the branch your change belongs to, branch off it, make your change, run the checks, and open
   the pull request **against that same branch**:

    | Your change | Branch from, and PR against |
    |---|---|
    | A new feature, a refactor, tooling or tests | **`development`** — the default; it becomes the version after 2.0 |
    | A fix for **Kite 2.0** (feature-frozen: betas, release candidates, final, patches) | **`release/2.0.x`** |
    | A fix for a bug that exists **only** in the released **Kite 1.0** | **`release/1.0.x`** |

    A fix goes on the **newest** release line that has the bug; the maintainer merges it forward into
    `development` and back-ports it to an older line. GitHub proposes `master` as the base of a new pull request: change it, nothing is
    developed on `master`. The [branching model](#branching-model) below has the details.

## Branching model

Kite uses three kinds of long-lived branches. Which one you target matters:

| Branch | What it is | Push to it? |
| --- | --- | --- |
| **`development`** | The integration trunk — all new work lands here, and it is kept buildable. **For new work this is what you branch from and what your PR targets.** | Only through a reviewed PR |
| **`master`** | A smoke-tested snapshot of `development`, taken by the maintainer when the trunk is in good shape. The repository's front page (README) is read from here, and every release line is cut from it. Nothing is developed on `master` and nothing is released from it directly. | Only the snapshot merge |
| **`release/<major.minor>.x`** | A release line. Cut from `master` at the feature freeze of a feature release, it carries the release candidates, the final release and every patch of that line — and the documentation of that version. Long-lived: it stays open as long as the line is maintained. | Only through a reviewed PR |
| **`feat/<name>`** | Short-lived working branches (`feat/`, `fix/`, `docs/` …), one per feature or fix, cut from the branch they will be merged into and deleted after the merge. Anything may be broken here. | Freely — it's yours |

```
feat/my-feature ──▶ development ──▶ master ──▶ release/2.0.x ──▶ v2.0.0-rc1 … v2.0.0 … v2.0.2
                         ▲          (snapshot)  (feature freeze)              (tags)
                         │                            │
                         └──────── merge-up ───────────┤
                                                      └── back-port ──▶ release/1.0.x
```

**Nobody commits to `master`, `development` or a release branch directly** — not even the
maintainer. Every change arrives as a pull request, so there is always a diff, a CI run and a place to
comment.

**Where your branch lives** depends on your access: maintainers create `feat/*` branches in the main
repository, everyone else forks and opens the PR from the fork. The workflow is otherwise identical.

**Fixes for an already-released version** go on the **newest** release branch that has the bug
(`release/2.0.x` for a bug that exists in 2.0, also when 1.0 has it too) and are merged **up** into
`development` afterwards, so a newer version never misses a fix. An older line still in maintenance
gets the fix as a **back-port** in a pull request of its own, which names the original commit. A bug
that exists only in an older line is fixed there alone. Base the PR on the release branch, not on
`development`, and say so in the description. The merge up and the back-port are done by the
maintainers, collected for several fixes; a contributor opens the one PR only.

Release lines are maintained for a while: a feature release receives patches until the **second**
feature release after it has shipped (1.0.x until 2.1.0 — see [Release support](../release-support.md)),
so two lines take fixes side by side. That is why the regression marker below matters: it tells us at
a glance which lines a fix belongs to.

**Documentation follows the same branches.** Each release branch is the source of that version's pages
on this site — the version dropdown maps one entry to one release line, and **Dev** to `development`.
A change to these pages that touches no code — a correction, a clarification, a missing note — therefore
targets the **release branch of the version it describes**; from the newest release line it reaches
`development` with the same merge-up as a code fix. Documentation *for a new or changed feature* belongs in the same branch as the
feature and reaches a release line together with it. The changelog is kept once for all released
versions: the newest release line renders it, the older versions' Changelog pages lead there.

## Before you open a PR

Run the static checks — the project leans on them heavily:

```bash
just check    # svelte-check + TypeScript + cargo check
```

CI runs the same checks (plus clippy and `cargo test`) on Linux, Windows and macOS, and a `cargo check`
for the iOS and Android targets, for every push to `development`, `master` and the release branches,
and for every PR targeting them. **PRs should be green before review.**

For a **bug-fix PR**, add the **regression marker** to the description — one line, in exactly one of
these two forms (the PR template has a slot for it):

```
Affects: v1.0.1 and earlier
Regression: introduced by 3f2a9c1, never released
```

The first says the bug exists in a **released version** (name the newest one that has it); the second
says it was **introduced since** the last release and never reached a user. Only the first kind belongs
in the release notes, so this one line saves the archaeology at release time.

## Coding conventions

**Frontend (Svelte 5 / TypeScript)**

- **Runes only** — `$state`, `$derived`, `$effect`, `$props()`, `$bindable()`. No legacy Svelte 4
  (`export let`, `$:`, `on:click`); use `onclick={…}` and `let { a } = $props()`.
- **No `any`** in TypeScript.
- **All user-visible text goes through i18n** — `$t('section.key')`. **`en.json` is mandatory**; other
  locales are optional (see [Internationalisation](#internationalisation) below). Never hard-code UI text.
- **Reuse the shared UI framework** — the `Button`, panel, toggle and stepper components and the theme
  tokens. Don't roll your own buttons/inputs. See **[UI framework & theme](ui-framework.md)**.
- **Follow the design principles.** A change to the interface is reviewed against the
  **[design principles](ui-framework.md#design-principles)**: an element appears only when it has
  something to say, a hint is not an alert, and a correct feature can still be declined when it makes
  the interface heavier. Say in the pull request why the interface looks the way you built it.
- Keep page components thin; extract substantial UI into components.

**Backend (Rust)**

- One feature per module folder; Tauri commands return `Result<T, String>`.
- Database changes are **incremental migrations** (`PRAGMA user_version`) — never modify an existing
  migration.
- Route diagnostics through the `log` facade at the right level; user-facing/error strings stay English.

**Comments & scope**

- Keep changes focused; propose unrelated refactors separately.
- Match the surrounding code's style and comment density.
- **Comments are short and say why**: one to three lines on the constraint, invariant or pitfall the
  code does not show by itself. This holds for module and file headers, doc comments and inline
  comments alike.
- **No history in comments**: how a bug was found, what the code used to do, test reports, names
  and dates belong in the commit message and the pull request, not in the source.
- Don't restate what the code plainly does, and don't add comments to code you did not change.

## Working with an AI assistant

Contributions written with an AI assistant are welcome; the maintainer works with one, too. Two files
in the repository keep an assistant on the project's rules, whatever tool you use:

- **[AI assistant rules](https://github.com/b14ckyy/Kite-GC/blob/development/docs/dev/AI-ASSIST-RULES.md)** — the ruleset for the session that writes the
  code. Save it under the file name your tool loads by itself (`CLAUDE.md`, `AGENTS.md`,
  `.cursorrules`, …), or have the assistant read it first.
- **[AI agent roles](https://github.com/b14ckyy/Kite-GC/blob/development/docs/dev/AI-AGENT-ROLES.md)** — what a reviewer, an implementer or a bug hunter
  needs to know in this repository, for assistants that work with sub-agents. Your assistant builds its
  own briefs from it. For Claude Code there is a ready-made template:
  [claude-agent-setup](https://github.com/b14ckyy/claude-agent-setup).

You stay responsible for what you submit: run the checks, read the diff and test the change. A review
pass by your assistant before you open the pull request catches much of what a review would send back.

## Internationalisation

Kite ships in English, German, French, Chinese, Bulgarian, Slovak and Spanish. For contributions:

- **`en.json` is the source of truth and is required** — every new or changed UI string must have its
  English key.
- **Other locales (`de.json`, `fr.json`, `zh.json`, `bg.json`, `sk.json`, `es.json`) are optional but very welcome.** Keeping
  them in sync is appreciated; an AI assistant makes this quick and is the recommended way to fill in
  translations. Chinese, Bulgarian and Slovak came in exactly that way, as community contributions.
- Use **named placeholders** (`{name}`) for parameters, passed as an object.

Missing non-English keys fall back gracefully, so an English-only PR is fine — a maintainer (or you, with
AI help) can top up the other languages afterwards.

**Finding the key for a string you see on screen:** `python tools/helpers/i18n-key-paths.py` writes a pseudo-locale
`src/lib/i18n/locales/xx.json` in which every string is replaced by its own key path (`sensors.gyro`,
`rcLink.noLink`, …). Register it locally in `src/lib/i18n/index.ts` as described in the script's header,
start the dev app and switch the language to it — the interface then shows the key at every position
instead of the text. The file is git-ignored; take the `index.ts` registration out again before you commit.
Contributed by teodoryantcheff.

**Checking the locale files:** `npm run check:i18n` compares every locale with `en.json` and reports keys that
`en.json` does not have, values of another kind and translated strings whose `{placeholders}` differ from the
English ones. It also lists keys missing in `de.json`, which the maintainer keeps complete; in an English-only
PR that part of the report is expected and makes the run end with exit code 1.

## Licensing & contributor terms

Kite Ground Control is licensed under **[GPL-3.0-or-later](https://www.gnu.org/licenses/gpl-3.0.html)**.

- Every source file carries an SPDX header:
  ```
  // SPDX-License-Identifier: GPL-3.0-or-later
  // Copyright (C) 2026 Your Name
  ```
  Add it to any new source file you create, with **your own name** in the copyright line (the
  maintainer's files carry `Marc Hoffmann (b14ckyy)`). Use the comment syntax of the file type
  (`#` in Python and shell scripts).
- By submitting a contribution you agree it is licensed under the project's GPL-3.0-or-later terms.

!!! note
    Kite has **no Contributor License Agreement (CLA)**. Contributions are accepted under the
    GPL-3.0-or-later license above, and you keep the copyright to what you write.

## Reporting bugs & ideas

Use the **[GitHub issue tracker](https://github.com/b14ckyy/Kite-GC/issues)**. For bug reports, the
in-app diagnostics log (Settings → Data → Diagnostics) and your OS / autopilot / firmware versions help a lot —
see **[Reporting a problem](../troubleshooting/reporting-issues.md)**.

For questions and discussion there is the **[Kite Discord](https://discord.gg/3FM7EWhkg9)** (English): `#help` for
user questions, `#ideas` for feature ideas before they become issues, `#development` for
contributors — PRs, translations, architecture.
