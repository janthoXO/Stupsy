# Activity tracking

Files: `src-tauri/src/adapters/macos_sensor.rs`, `src-tauri/src/domain/tracker.rs`, `src-tauri/src/adapters/embedding.rs`

## Sensor (`MacOsSensorAdapter`)

The sensor implements `ActivitySensorPort`. A background thread in `lib.rs` calls `sample()` every **3 s**.

- **Idle time:** comes from `CGEventSourceSecondsSinceLastEventType(0, u32::MAX)`, which covers any input in the combined session, through a raw FFI binding.
- **Frontmost app and window title:** come from running an AppleScript against System Events with `osascript`, once per sample. Without Accessibility permission the title is empty and only the app name is returned.
- **No sample:** if the app name is empty, the sensor returns `None` and the tick is skipped. On platforms other than macOS it always returns `None`.

## Tracker (`ActivityTracker`)

The tracker keeps a sliding window of `ActivitySnapshot`s covering **10 minutes** (`DEFAULT_WINDOW_MS`).

### Target normalisation

`normalize_target(app, title)` turns an app and window title into a key that identifies "the same thing":

1. Drop everything after `?` and `#`.
2. Strip a trailing ` - Edited` or ` *` (unsaved markers).
3. Return `app:title`, lowercased, or just `app` if the title is empty.

Consecutive identical targets collapse into a single *transition*. All the loop features are computed over that transition sequence.

### Features (`extract_features`)

| Feature | Definition |
|---|---|
| `switches_per_min` | transitions − 1, divided by the window span in minutes (minimum 1) |
| `revisit_count` / `revisit_score` | most visits to any one target; score = `(count−1)/4`, clamped to 0..1 |
| `pingpong_score` | number of A→B→A→B windows of 4 transitions, divided by 2, clamped to 0..1 |
| `idle_seconds` | idle time of the latest sample (score = `idle/120`) |
| `semantic_stagnation` | passed in from outside; see the embedding section below |

`stuck_kind` is chosen in this priority order:

1. `RevisitLoop` if revisit ≥ 0.5 and revisit ≥ ping-pong.
2. `PingPongLoop` if ping-pong ≥ 0.5.
3. `Idle` if the idle score ≥ 0.5 (60 s or more).
4. `SemanticStagnation` if it is ≥ 0.78 with at least 4 transitions.
5. `Flow` otherwise.

### Speaking guards (`can_speak`)

Stupsy may speak only when all of these hold:

- at least **5 min** since the last utterance;
- at least **15 min** since the last dismissal;
- the user is not in `Flow` with less than 10 s idle.

`trigger_check_now` (a click on the buddy) bypasses these guards. The tracker also remembers the last **15** utterances and passes them to the dialogue layer so it can avoid repeats.

## Semantic stagnation (`HashingEmbeddingAdapter`)

The embedding is a dependency-free bag of words that uses feature hashing:

- Text is split on non-alphanumeric characters and each token is hashed with FNV-1a into a **64-dim** vector.
- The vector is L2-normalised.

`compute_semantic_stagnation` in `lib.rs` takes the mean pairwise cosine similarity of the last 5 `"app — title"` strings. A high value means the titles keep changing but say the same thing.

To use a real embedding model instead, implement `EmbeddingPort`.
