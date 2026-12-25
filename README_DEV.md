# Stupsy: developer guide

Technical overview and repo setup. For what Stupsy does, see [README.md](README.md).

## Commands

You need Rust 1.89 or newer. The protobuf compiler is a Rust crate, so `protoc` is not needed.

```sh
cargo run -p stupsyd                       # the daemon
cargo run --example listen                 # a client that prints every event
cargo test --workspace
cargo test detects_pingpong                # a single test, matched by name substring
cargo test -- --ignored --nocapture        # print a real sensor sample (needs a desktop session)
cargo clippy --workspace --all-targets
```

With the `rust-src` component you can type-check the Windows code from a Mac:

```sh
RUSTC_BOOTSTRAP=1 cargo check --workspace --all-targets -Zbuild-std --target x86_64-pc-windows-msvc
```

## Layout

```
proto/                 the contracts; Rust code is generated from them at build time
crates/stupsy-core/    pure logic: no I/O, no platform code, no async
  domain/              tracker, bandit, dialogue (persona, prompts, prepared lines, privacy check)
  ports.rs             what the engine needs from outside
  adapters/            platform-neutral defaults: heuristic classifier, hashing embedding
  engine.rs            ties it together: sessions, ticks, check-ins, feedback
crates/stupsyd/        the daemon
  adapters/            sensors per OS, model helper, files, gRPC server
  runtime.rs           the thread that owns the engine
  main.rs              wiring
helpers/apple/         Swift program that runs Apple's on-device model
```

```
 every 3 s
 sensor ──▶ ActivityTracker ──▶ classifier ──▶ ContextualBandit ──▶ model helper, else prepared lines
 (per OS)   (10-min window)     (System 1)     (silent/quip/help)   (System 2, once per session)
                 ▲                                    ▲                          │
             embedding                                │                          ▼
                                                      └── SubmitFeedback ◀── gRPC clients
```

## Ports

| Port | macOS | Windows |
|---|---|---|
| `ActivitySensorPort` | `macos_sensor.rs` | `windows_sensor.rs` |
| `LanguageModelPort` | `helper_model.rs` with the Swift helper | `helper_model.rs`; no helper written yet |
| `EmbeddingPort` | `HashingEmbeddingAdapter` | same |
| `DecisionClassifierPort` | `HeuristicClassifierAdapter` | same |
| `PolicyStorePort` | `files.rs` | same |

To support another platform, add a sensor and return it from `platform_sensor()` in `crates/stupsyd/src/adapters/mod.rs`, and add its data directory to `files::data_dir` and `stupsy.proto`. To use another model, write a helper that follows [helper.proto](proto/stupsy/helper/v1/helper.proto), or implement `LanguageModelPort` directly.

## CI and releases

| Workflow | Runs on | Does |
|---|---|---|
| [build.yml](.github/workflows/build.yml) | every PR | format check, then clippy, build and tests on macOS and Windows |
| [package.yml](.github/workflows/package.yml) | PRs to `main` | release build and archive on a native runner per platform, and a smoke test that starts the packaged daemon |
| [release.yml](.github/workflows/release.yml) | pushes to `main` and `v*` tags | determines the version, calls the two above, and publishes the archives as a GitHub release |

All three skip changes that touch no code, such as documentation. Tags always release.

Every code change that lands on `main` becomes a release, with the patch number of the latest release plus one. To choose the version yourself, push a tag such as `v0.2.0`; later releases count on from there. The version in `Cargo.toml` stays at 0.0.0, and `package.yml` replaces it during the build.

To ship another platform, add its runner to the matrix in `package.yml`.

## Component docs

| Doc | Covers |
|---|---|
| [docs/protocol.md](docs/protocol.md) | Connecting to stupsyd, personas, and changing the contract |
| [docs/activity-tracking.md](docs/activity-tracking.md) | Sensors, the sliding-window tracker, stuck patterns, and the speaking guards |
| [docs/decision-policy.md](docs/decision-policy.md) | The System-1 classifier, the LinUCB bandit, rewards and persistence |
| [docs/dialogue.md](docs/dialogue.md) | Personas, prompts, prepared lines, the privacy check, and the model helper |
