# Stupsy: developer guide

Technical overview and repo setup. For what Stupsy does from a user's point of view, see [README.md](README.md).

## Stack

- **Shell:** Tauri 2. The window is transparent, frameless, always on top and 340×220 (see `src-tauri/tauri.conf.json`).
- **Backend:** Rust (edition 2024) in `src-tauri/`. All the logic lives here.
- **Frontend:** React + TypeScript built with Vite, styled with Tailwind CSS v4 and [shadcn/ui](https://ui.shadcn.com) (Base UI primitives, `base-nova` style). Add components with `pnpm dlx shadcn@latest add <name>`; they land in `src/components/ui/`.
- **Optional:** a Swift CLI helper (`src-tauri/swift/stupsy-fm.swift`) for Apple's on-device Foundation Models.

## Setup

Prerequisites: Rust (stable), Node 20+, pnpm, Xcode Command Line Tools. The sensor works only on macOS. On other platforms it compiles, but it never produces samples.

```sh
pnpm install
pnpm tauri dev                 # run the app; Vite serves on :1420 (strictPort, so that port must be free)
```

The first run triggers the macOS Automation and Accessibility prompts. When you run from `tauri dev`, the permission goes to your terminal or IDE, not to Stupsy.

## Commands

```sh
pnpm tauri dev                 # dev app with HMR
pnpm tauri build               # release .app/.dmg in src-tauri/target/release/bundle
pnpm build                     # frontend only: tsc type-check + vite build -> dist/

cd src-tauri
cargo test                     # Rust unit tests (domain + adapters)
cargo test detects_pingpong    # a single test, matched by name substring
cargo clippy
```

There are no frontend tests and no JS linter. `tsc` runs with `strict`, `noUnusedLocals` and `noUnusedParameters`, so an unused variable fails the build.

## Architecture at a glance

```
 every 3 s
 MacOsSensorAdapter ──snapshot──▶ ActivityTracker ──features──▶ HeuristicClassifier ──assessment──▶ ContextualBandit
   (osascript + CG idle)          (10-min window,                (System 1: stuck prob,             (LinUCB: Silent /
                                   loops, cooldowns)               interruptibility)                  DryQuip / OfferHelp)
                                        ▲                                                                   │
                       HashingEmbedding ┘ (semantic stagnation)                                             ▼
                                                                                         HybridDialogueAdapter (System 2)
 UI (src/App.tsx) ◀── "stupsy://utterance" event ◀────────────────────────────────────── Apple FM helper → templates
        │
        └── Thanks / × ──▶ submit_feedback ──▶ bandit.update ──▶ bandit_state.json
```

The backend follows ports and adapters. `domain/` is pure logic with no I/O. `ports/` holds the traits. `adapters/` holds the macOS, embedding, classifier and dialogue implementations. `lib.rs` wires them together: shared state lives in `Arc<Mutex<InnerState>>`, a background thread does the sampling, and the Tauri commands are defined there.

## Component docs

| Doc | Covers |
|---|---|
| [docs/activity-tracking.md](docs/activity-tracking.md) | The macOS sensor, the sliding-window tracker, target normalisation, stuck patterns, the embedding behind semantic stagnation, and the speaking guards |
| [docs/decision-policy.md](docs/decision-policy.md) | The System-1 heuristic classifier, the LinUCB contextual bandit, rewards and persistence |
| [docs/dialogue.md](docs/dialogue.md) | System-2 text generation: the hybrid adapter, the templates, and the Apple Foundation Models Swift helper (build and protocol) |
| [docs/frontend.md](docs/frontend.md) | The UI, gestures and drag handling, and the IPC contract (commands and events) |
