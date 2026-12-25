# AGENTS.md

Guidance for AI coding agents working in this repository.

Read these first instead of relying on this file to repeat them:

- [README.md](README.md): what Stupsy is and what it does for users.
- [README_DEV.md](README_DEV.md): commands, layout, and the ports.
- [docs/](docs/): one file per component (protocol, activity tracking, decision policy, dialogue).

## Rules that are easy to break

- **Keep the docs current.** When you change behaviour, thresholds, commands or a contract, update the matching file in `docs/` (and README.md if users would notice).
- **Contract first.** Anything that crosses a process boundary is defined in `proto/` before it is used. Within `v1`, only add fields; never renumber or repurpose them.
- **Keep the Swift helper in step** with `proto/stupsy/helper/v1/helper.proto`. A test compares the field names.
- **Keep `stupsy-core` pure.** No I/O, platform code or async there. New platform or model integrations go behind a trait in `ports.rs` with an implementation in `crates/stupsyd/src/adapters/`.
- **Stupsy does not know its clients.** Nothing specific to one app belongs here; apps express themselves through their persona.
- **Ask for no OS permissions.** On macOS that rules out Accessibility, Input Monitoring and AppleScript to other apps.
- **Check before you finish.** `cargo test --workspace` and `cargo clippy --workspace --all-targets` should pass, on Windows too (see README_DEV.md for checking from a Mac).
