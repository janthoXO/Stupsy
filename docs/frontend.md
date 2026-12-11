# Frontend and IPC

Files: `src/App.tsx` (the whole UI), `src/main.tsx` (mounts React), `src/index.css` (Tailwind + shadcn theme tokens), `src/styles.css` (bubble and buddy styles, gesture animations), `src/components/ui/` (shadcn components), `src-tauri/src/lib.rs` (commands)

## UI

The page is a single screen made of a speech bubble (`.speech-bubble`: message, optional next step, **Thanks** and **×** shadcn `Button`s) above the buddy (`.buddy`, made of three decorative spans). The window is transparent and frameless, so the page background must stay transparent (`index.css` sets `body` to `bg-transparent`, overriding shadcn's `bg-background`).

### Gestures

`.buddy[data-gesture]` drives the CSS animations in `styles.css`. Motion is disabled under `prefers-reduced-motion`.

| Gesture | When |
|---|---|
| `idle` | no bubble |
| `nudge` | `DryQuip` |
| `point` / `circle` | `OfferHelp` (the two alternate) |

Light and dark themes follow `prefers-color-scheme`; the Tailwind `dark:` variant and the shadcn dark tokens in `index.css` are wired to the media query, not a `.dark` class.

### Click vs. drag

On pointerdown the UI records the start position. If the pointer moves more than **4 px**, it calls `getCurrentWindow().startDragging()` and suppresses the next click. A plain click, or Enter or Space, calls `trigger_check_now`.

## IPC contract

`src/App.tsx` hand-mirrors the Rust types in `src-tauri/src/domain/mod.rs` as zod schemas (TS types come from `z.infer`). Nothing generates them, so keep them in sync by hand. Incoming payloads (`get_buddy_state`, `stupsy://utterance`) are parsed, so a mismatch shows up as a console error instead of a silently wrong UI. Enums serialise as their variant names (`"DryQuip"`, `"Dismissed"`).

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
