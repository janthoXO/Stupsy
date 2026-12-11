# Dialogue (System 2)

Files: `src-tauri/src/adapters/mod.rs` (`HybridDialogueAdapter`), `src-tauri/src/adapters/dialogue.rs`, `src-tauri/src/adapters/apple_fm.rs`, `src-tauri/swift/stupsy-fm.swift`

Every adapter implements `DialoguePort::generate(features, action, recent_quips) -> Option<BuddyResponse>`. `Silent` always yields `None`. `BuddyResponse.source` records which backend produced the text.

## `HybridDialogueAdapter`

It tries `AppleFoundationModelsAdapter` first. Any failure (no helper, model unavailable, a non-zero exit, bad JSON) falls through to `TemplateDialogueAdapter`.

`fm_available` is checked once at startup and exposed in `get_buddy_state`.

## Templates (`TemplateDialogueAdapter`, source `local-template`)

- **`DryQuip`:** each `StuckKind` has three candidate lines, filled in with the app name, visit count, idle seconds or switch rate. The adapter picks the first candidate that is not in `recent_quips`, or the first one if all have been used.
- **`OfferHelp`:** each `StuckKind` has a fixed `(message, diagnosis, next_step)` triple.

Tone rules: dry, deadpan, no exclamation marks, no emojis. Keep new lines consistent with that.

## Apple Foundation Models helper

`stupsy-fm` is a standalone Swift CLI built on Apple's on-device `FoundationModels` framework, using `@Generable` guided generation. It needs a macOS version that ships FoundationModels and has Apple Intelligence enabled.

### Discovery

`AppleFoundationModelsAdapter` looks for `stupsy-fm` in the same directory as the running executable (`current_exe().parent()`):

- `src-tauri/target/debug/` when you run `tauri dev`;
- `stupsy.app/Contents/MacOS/` for a bundled app.

Nothing in the build compiles or copies the helper yet, so you do it by hand:

```sh
swiftc -parse-as-library -O src-tauri/swift/stupsy-fm.swift -o src-tauri/target/debug/stupsy-fm
```

### Protocol

- **Availability check:** `stupsy-fm --check` exits 0 if the model is available and 1 if not.
- **Generation:** a JSON request goes in on stdin and a JSON reply comes out on stdout.
  - Request: `{action, stuck_kind, app_name, window_title, idle_seconds, revisit_count, recent_quips}`.
  - Reply: `{message, diagnosis, next_step}`.
- **Failure exit codes:** 1 means the model is unavailable, 2 means the request was bad, 3 means generation failed.

The request and reply structs are duplicated in `apple_fm.rs` and `stupsy-fm.swift`. Change both together.

The helper is spawned once per utterance on the sensor thread while the state mutex is held, so a slow generation delays the next tick.
