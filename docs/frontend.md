# Frontend and IPC

Files: `index.html`, `src/main.ts`, `src/styles.css`, `src-tauri/src/lib.rs` (commands)

## UI

The page is a single screen made of a speech bubble (`#speech-bubble`: message, optional next step, **Thanks** and **×** buttons) above the buddy (`#buddy`, made of three decorative spans). The window is transparent and frameless, so the page background must stay transparent.

### Gestures

`#buddy[data-gesture]` drives the CSS animations in `styles.css`. Motion is disabled under `prefers-reduced-motion`.

| Gesture | When |
|---|---|
| `idle` | no bubble |
| `nudge` | `DryQuip` |
| `point` / `circle` | `OfferHelp` (the two alternate) |

Light and dark themes follow `prefers-color-scheme`.

### Click vs. drag

On pointerdown the UI records the start position. If the pointer moves more than **4 px**, it calls `getCurrentWindow().startDragging()` and suppresses the next click. A plain click, or Enter or Space, calls `trigger_check_now`.

## IPC contract

`src/main.ts` hand-mirrors the Rust types in `src-tauri/src/domain/mod.rs`. Nothing generates them, so keep them in sync by hand. Enums serialise as their variant names (`"DryQuip"`, `"Dismissed"`).

### Commands (`invoke`)

| Command | Args | Returns | Notes |
|---|---|---|---|
| `get_buddy_state` | none | `{features, last_response, fm_available}` | called once on load to restore the bubble |
| `trigger_check_now` | none | `BuddyResponse \| null` | forced check (see [decision-policy.md](decision-policy.md#forced-checks)); also emits the events below |
| `submit_feedback` | `{feedback: "Engaged" \| "Ignored" \| "Dismissed"}` | `()` | updates the bandit and saves it |
| `simulate_event` | `{appName, windowTitle, idleSeconds}` | state payload | injects a fake snapshot for testing; does not trigger speech; the UI never calls it |

### Events (`listen`)

| Event | Payload | Consumer |
|---|---|---|
| `stupsy://utterance` | `BuddyResponse` | renders the bubble |
| `stupsy://state` | `{features, fm_available}` | emitted on every tick; nothing in the UI listens to it yet |
