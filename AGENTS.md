# AGENTS.md

Guidance for AI coding agents working in this repository.

Read these first instead of relying on this file to repeat them:

- [README.md](README.md): what Stupsy is and what it does for users.
- [README_DEV.md](README_DEV.md): setup, build, test and lint commands, and an architecture overview.
- [docs/](docs/): one file per component (activity tracking, decision policy, dialogue and the Swift helper, frontend and IPC).

## Rules that are easy to break

- **Keep the docs current.** When you change behaviour, thresholds, commands or the IPC contract, update the matching file in `docs/` (and README.md if users would notice).
- **Keep hand-synced types in step:** `FmRequest`/`FmResponse` in `apple_fm.rs` and the Swift structs in `stupsy-fm.swift`.
- **Don't edit `src/bindings.ts`.** tauri-specta generates it from the Rust IPC types. Run `cargo test` to regenerate it (see [docs/frontend.md](docs/frontend.md#ipc-contract)).
- **Keep `domain/` pure.** No I/O there. New platform or model integrations go behind a trait in `ports/` with an implementation in `adapters/`.
- **Check before you finish.** `cargo test` (in `src-tauri/`) and `pnpm build` (strict tsc) should both pass.
