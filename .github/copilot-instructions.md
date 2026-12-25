# Copilot instructions — Kite Ground Control

The rules for AI assistants in this repository are kept in one place, for every tool:

- **`docs/dev/AI-ASSIST-RULES.md`**: read it before you change anything here, and follow it.
- **`docs/dev/AI-AGENT-ROLES.md`**: what a reviewer, an implementer or a bug hunter needs to know in
  this repository.

In one line: Tauri 2 app with a Rust backend and a Svelte 5 (runes only) / TypeScript frontend; never
commit or push unasked, never commit to `master`, `development` or a `release/**` branch, and no
change is done before `npm run check` passes with 0 errors.
