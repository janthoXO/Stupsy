# Activity tracking

Files: `crates/stupsyd/src/adapters/macos_sensor.rs`, `crates/stupsyd/src/adapters/windows_sensor.rs`, `crates/stupsy-core/src/domain/tracker.rs`, `crates/stupsy-core/src/adapters/embedding.rs`

## Sensors

A sensor implements `ActivitySensorPort`. The runtime calls `sample()` every **3 s**. No sensor may need a permission.

| | macOS | Windows |
|---|---|---|
| Window in use | first entry of `CGWindowListCopyWindowInfo` on layer 0 that belongs to a regular app | `GetForegroundWindow` |
| App name | window owner | name of the executable |
| Title | `kCGWindowName`, which macOS leaves out unless Screen Recording is granted | `GetWindowTextW` |
| Idle time | `CGEventSourceSecondsSinceLastEventType` | `GetLastInputInfo` |
| Key presses | `CGEventSourceCounterForEventType`, a system-wide counter | raw input, counted on a thread of its own |

- **"Regular app" on macOS** means the activation policy of a normal app. Without that filter, system helpers such as WindowManager come first. It also skips overlays such as desktop buddies.
- **Windows has no system-wide key counter**, so the sensor registers for raw keyboard input and counts key-down messages. It does not look at the key. Raw input is used rather than a keyboard hook because a hook delays every key press and looks like a keylogger to antivirus software.
- **No sample:** if there is no window, the sensor returns `None` and the tick is skipped.

## Tracker (`ActivityTracker`)

The tracker keeps a sliding window of samples covering **10 minutes** (`DEFAULT_WINDOW_MS`).

### Target normalisation

`normalize_target` turns a sample into a key that identifies "the same thing":

1. Drop everything in the title after `?` and `#`.
2. Strip a trailing ` - Edited` or ` *` (unsaved markers).
3. Return `app:title`, lowercased, or `app#window_id` if there is no title.

Consecutive identical targets collapse into a single *transition*. The loop features are computed over that sequence.

### Features (`extract_features`)

| Feature | Definition |
|---|---|
| `keys_per_min` | key presses over the last 2 minutes, divided by the time covered (minimum 1 minute) |
| `switches_per_min` | transitions − 1, divided by the window span in minutes (minimum 1) |
| `revisit_count` / `revisit_score` | most visits to any one target; score = `(count−1)/4`, clamped to 0..1 |
| `pingpong_score` | number of A→B→A→B windows of 4 transitions, divided by 2, clamped to 0..1 |
| `idle_seconds` | idle time of the latest sample (score = `idle/120`) |
| `semantic_stagnation` | passed in from outside; see below |

If no sample in the window has a title, both loop divisors are multiplied by **2.5** (`UNTITLED_LOOP_FACTOR`). A target is then a whole window instead of a document or tab, and going back and forth between an editor and a terminal is ordinary work. Alternating between two windows counts as ping-pong from the sixth visit on, compared with the fourth when titles are known.

`stuck_kind` is chosen in this priority order:

1. `Flow` if `keys_per_min` ≥ 60 (`TYPING_FLOW_KEYS_PER_MIN`). Whoever types steadily is working, whatever the windows do.
2. `RevisitLoop` if revisit ≥ 0.5 and revisit ≥ ping-pong.
3. `PingPongLoop` if ping-pong ≥ 0.5.
4. `Idle` if the idle score ≥ 0.5 (60 s or more).
5. `SemanticStagnation` if it is ≥ 0.78 with at least 4 transitions.
6. `Flow` otherwise.

The typing threshold and the factor of 2.5 are estimates, not measurements. They are the first things to tune if Stupsy speaks too often or too rarely.

### Speaking guards (`can_speak`)

Stupsy speaks on its own only when all of these hold:

- at least **5 min** since the last utterance;
- at least **15 min** since the last dismissal;
- the user is not in `Flow` with less than 10 s idle.

`CheckNow` bypasses these guards. The tracker also remembers the last **15** texts, which the dialogue layer uses to avoid repeats.

## Semantic stagnation (`HashingEmbeddingAdapter`)

The embedding uses feature hashing and has no dependencies: words and character trigrams are hashed with FNV-1a into a **64-dim** vector, which is then L2-normalised.

`Engine::semantic_stagnation` takes the mean pairwise cosine similarity of the last 5 *distinct* titled targets. A high value means the titles keep changing but say the same thing. With fewer than two titles it is 0, so this pattern does not occur on macOS without titles.

To use a real embedding model instead, implement `EmbeddingPort`.
