# Stupsy

A small, dry-humoured desktop buddy for macOS that notices when you are stuck and nudges you once, quietly.

Stupsy is a tiny always-on-top character in the corner of your screen. It watches the pattern of your work, meaning which app and window are in front and how long you have been idle, and spots the typical signs of being stuck: opening the same page again and again, flipping between two windows, staring at a blank screen, or circling the same topic. When that happens it might make a deadpan remark or offer one concrete next step. When you are in flow it stays silent.

Everything runs on your Mac. Nothing is sent anywhere.

## Features

- **Stuck detection.** Recognises four patterns over the last 10 minutes of activity:
  - *Revisit loop*: you keep returning to the same page, file or document.
  - *Ping-pong*: you switch back and forth between the same two windows.
  - *Idle stall*: no keyboard or mouse input for a while.
  - *Semantic stagnation*: the window titles keep changing but stay on the same topic.
- **Two kinds of response.**
  - A *dry quip*: a one-line, understated remark.
  - *Offer help*: a short diagnosis plus one concrete next step.
- **Learns what you like.** Clicking **Thanks** or **×** on a message teaches Stupsy which kind of response helps you in which situation. What it has learned is stored locally and kept across restarts.
- **Built to stay out of your way.** It says nothing during steady work and speaks at most once every 5 minutes. After you dismiss a message it waits 15 minutes, and it avoids repeating the same line.
- **Ask on demand.** Click Stupsy whenever you want a check-in.
- **Optional on-device AI.** On Macs with Apple Intelligence, Stupsy can write its remarks with Apple's on-device Foundation Models. Otherwise it uses built-in templates.
- **Private by design.** The activity data stays in memory. Only the learned preferences (a handful of numbers) are written to disk.

## Install

There are no prebuilt releases yet, so you build Stupsy from source.

1. Install the prerequisites: [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20+, [pnpm](https://pnpm.io), and the Xcode Command Line Tools (`xcode-select --install`).
2. Build:
   ```sh
   git clone <this repo> && cd Stupsy
   pnpm install
   pnpm tauri build
   ```
3. Open the app from `src-tauri/target/release/bundle/macos/stupsy.app` (drag it into `/Applications` if you like).

### Permissions

Stupsy reads the frontmost window's title through System Events. The first time it does, macOS asks for permission:

- **Automation → System Events**: allow it.
- **Accessibility** (System Settings → Privacy & Security → Accessibility): add Stupsy. Without this, Stupsy sees only app names and no window titles, which makes it much less perceptive.

### Optional: Apple Intelligence remarks

To use Apple's on-device model, you need a Mac with Apple Intelligence enabled, plus the `stupsy-fm` helper placed next to the Stupsy executable. See [docs/dialogue.md](docs/dialogue.md#apple-foundation-models-helper) for how to build it. If the helper is missing or the model is unavailable, Stupsy falls back to its templates.

## Using Stupsy

| Do this | What happens |
|---|---|
| Wait | Stupsy watches quietly and speaks up only when you look stuck. |
| Click Stupsy | You get an immediate check-in (unless you are clearly in flow). |
| Drag Stupsy | Moves it anywhere on screen. |
| **Thanks** | Tells Stupsy that kind of message was useful. |
| **×** | Dismisses the message, teaches Stupsy to do that less, and starts a 15-minute quiet period. |

## Status and limitations

This is an early prototype.

- It runs on macOS only.
- There is no settings screen, menu-bar icon, or launch-at-login option yet.
- The Apple Intelligence helper has to be built and copied by hand.

## Contributing

See [README_DEV.md](README_DEV.md).
