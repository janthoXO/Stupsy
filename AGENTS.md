# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Stupsy is a macOS desktop buddy: a small transparent, frameless, always-on-top Tauri 2 window (340×220) that watches what you are doing, decides whether you seem stuck, and sometimes speaks up with a dry remark or a suggested next step. The frontend is vanilla TypeScript with no framework. All the logic lives in Rust under `src-tauri/`.

## Commands

Package manager is **pnpm**. `tauri.conf.json` calls `pnpm dev` and `pnpm build`.

```sh
pnpm install
pnpm tauri dev                 # run the app (starts Vite on :1420, strictPort)
pnpm tauri build               # release bundle
pnpm build                     # frontend only: tsc type-check + vite build -> dist/

cd src-tauri
cargo test                     # all Rust unit tests
cargo test detects_pingpong    # a single test, matched by name substring
cargo clippy
```

There are no frontend tests and no JS linter. `tsc` runs with `strict`, `noUnusedLocals` and `noUnusedParameters`, so an unused variable fails `pnpm build`.

## Architecture (src-tauri/src)

The backend uses ports and adapters:

- `domain/`: pure logic with no I/O.
  - `tracker.rs` (`ActivityTracker`) keeps a sliding window of `ActivitySnapshot`s and normalizes window titles into "targets" (it strips query strings and fragments and lowercases them). From that window it extracts `BehaviorFeatures`: revisit loop, A↔B ping-pong, idle, and semantic stagnation. It also enforces the speaking cooldown, the cooldown after a dismissal, flow suppression and novelty.
  - `bandit.rs` (`ContextualBandit`) is a diagonal LinUCB with two arms, quip and help. It picks `Silent`, `DryQuip` or `OfferHelp` and learns from user feedback.
- `ports/`: the traits `ActivitySensorPort`, `EmbeddingPort`, `DecisionClassifierPort` (System 1, the fast scoring) and `DialoguePort` (System 2, text generation).
- `adapters/`: the implementations.
  - `MacOsSensorAdapter` gets the frontmost app and window title via `osascript` and idle time via `CGEventSourceSecondsSinceLastEventType`. It works only on macOS and needs Accessibility/Automation permission.
  - `HashingEmbeddingAdapter` builds 64-dim FNV feature-hashing embeddings, used for semantic stagnation over recent titles.
  - `HeuristicClassifierAdapter` turns features into a `StuckAssessment`.
  - `HybridDialogueAdapter` tries `AppleFoundationModelsAdapter` first and falls back to `TemplateDialogueAdapter`, which uses canned local templates.
- `lib.rs`: wires it together. It holds `SharedState(Arc<Mutex<InnerState>>)`, a background thread that samples the sensor every 3 s and runs `evaluate_and_maybe_speak`, and the Tauri commands.

### Apple Foundation Models helper

`src-tauri/swift/stupsy-fm.swift` is a separate Swift CLI that uses the on-device `FoundationModels` framework. The Rust side looks for an executable named `stupsy-fm` **next to the app's own executable** (`current_exe().parent()`). It checks availability with `stupsy-fm --check` (exit code 0 means available). A request is sent as JSON on stdin and the reply comes back as JSON `{message, diagnosis, next_step}` on stdout. Nothing in the build compiles or bundles this helper. Without it, the app silently uses the templates. If you change the request or reply shape, update both `apple_fm.rs` and the Swift structs.

### Frontend ↔ backend contract

`src/main.ts` hand-mirrors the Rust types (`BuddyResponse`, `BuddyAction`, `RewardFeedback`). Keep them in sync with `domain/mod.rs` by hand. Enums serialize as their variant names, e.g. `"DryQuip"`.

- Commands: `get_buddy_state`, `trigger_check_now` (click on the buddy; forces a response unless the user is in flow), `submit_feedback` (`"Engaged"` / `"Dismissed"`; updates the bandit and saves it), `simulate_event` (injects a fake snapshot for testing; the UI does not call it).
- Events: `stupsy://utterance` (a `BuddyResponse`, rendered as a speech bubble) and `stupsy://state` (features tick; the UI does not listen to it yet).
- The bandit state is saved to `<app_data_dir>/bandit_state.json` (identifier `com.stupsy.app`).

The UI uses `data-gesture` on `#buddy` (`idle`/`nudge`/`point`/`circle`) to drive CSS animations. Moving the pointer more than 4 px starts `startDragging()` on the window. A plain click triggers a check.
