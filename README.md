# Stupsy

A small background service that notices when you are stuck and has a dry remark about it. It has no face of its own: desktop buddies and other apps connect to it and show what it says.

Stupsy watches the pattern of your work, meaning which window is in front, how long you have been idle and how fast you type, and spots the typical signs of being stuck. When that happens it makes a deadpan remark or offers one concrete next step. When you are in flow it stays silent.

Everything runs on your computer. Stupsy sends nothing over the network; it talks only to apps on the same machine.

## Features

- **Stuck detection.** Recognises four patterns over the last 10 minutes of activity:
  - *Revisit loop*: you keep returning to the same window.
  - *Ping-pong*: you switch back and forth between the same two windows.
  - *Idle stall*: no keyboard or mouse input for a while.
  - *Semantic stagnation*: the window titles keep changing but stay on the same topic (needs titles, see [Platforms](#platforms)).
- **Two kinds of response.** A *dry quip* is a one-line, understated remark. *Offer help* adds a short diagnosis and one concrete next step.
- **Speaks in character.** Each app sends a persona, so the humour can come from a desk cat or anything else.
- **Text you can share.** On request, every remark comes with a second version for other people, such as "my owner is a bit stuck right now". Stupsy filters out app names and words from window titles.
- **Learns what you like.** Apps report whether you liked, ignored or dismissed a remark, and Stupsy learns which kind helps you in which situation.
- **Stays out of your way.** It says nothing during steady typing and speaks at most once every 5 minutes. After you dismiss a remark it waits 15 minutes.
- **Asks for no permissions.** No Accessibility, no Screen Recording, no administrator rights. It counts key presses but never sees which keys.

## Platforms

| | macOS | Windows |
|---|---|---|
| Active app and window | yes | yes |
| Window titles | only if Screen Recording happens to be granted | yes |
| Idle time and typing speed | yes | yes |
| On-device AI remarks | Apple Intelligence, through a helper | not yet |
| Prepared remarks, including the persona's own | yes | yes |

Windows support is new: it compiles, but nobody has used it on a real desktop yet.

Without titles, Stupsy cannot tell tabs or documents in one window apart. It then relies on switching between windows, idle time and typing speed, and semantic stagnation is never detected.

## Run it

Download the archive for your computer from [Releases](https://github.com/janthoXO/Stupsy/releases), unpack it and start `stupsyd`. There are builds for Macs with Apple silicon and for Windows on x64 and ARM. The macOS archive includes the helper for Apple's on-device model, which needs macOS 26 and Apple Intelligence.

The builds are not signed by a registered developer. If macOS refuses to open a downloaded one, run `xattr -d com.apple.quarantine stupsyd stupsy-fm` in the unpacked folder.

To build it yourself, install [Rust](https://rustup.rs) 1.89 or newer, then:

```sh
git clone https://github.com/janthoXO/Stupsy.git && cd Stupsy
cargo build --release
./target/release/stupsyd
```

Only one instance runs per user; starting a second one does nothing. Stupsy does not install itself as a login item. An app that uses it can start it.

To see it work without a buddy, run `cargo run --example listen` from the source next to it. If you built Stupsy yourself, the Apple helper is a separate step, see [docs/dialogue.md](docs/dialogue.md#apple-helper).

## Connect your app

The interface is a gRPC service defined in [proto/stupsy/v1/stupsy.proto](proto/stupsy/v1/stupsy.proto). [docs/protocol.md](docs/protocol.md) shows how to connect and write a persona.

## Contributing

See [README_DEV.md](README_DEV.md).
