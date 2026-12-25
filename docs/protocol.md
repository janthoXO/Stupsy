# Protocol

Files: `proto/stupsy/v1/stupsy.proto` (the contract, with limits and error codes), `crates/stupsyd/src/adapters/grpc.rs`, `crates/stupsyd/src/runtime.rs`

stupsyd serves gRPC on a loopback port. Apps find it, connect and subscribe; stupsyd has no list of apps and no configuration for them. `crates/stupsyd/examples/listen.rs` is a complete client.

## Connect

1. Read the endpoint file. It holds `{"address": "127.0.0.1:53211", "token": "..."}`.
   - macOS: `~/Library/Application Support/stupsy/endpoint.json`
   - Windows: `%LOCALAPPDATA%\stupsy\endpoint.json`
2. Open a plaintext gRPC channel to `address` and send the metadata `authorization: Bearer <token>` with every call.
3. Call `Subscribe` with your persona and keep the stream open. The first event is `Registered` with your `session_id`. Closing the stream ends the session.

Address and token change on every start. When the stream breaks, read the file again and reconnect. If the file is missing or the connection is refused, stupsyd is not running. Starting it is safe at any time, since a second instance exits right away.

Any local process can reach a loopback port, including those of other users. The token file is readable by the current user only, so the token is what keeps window titles and remarks private.

## Calls

| Call | Use it for |
|---|---|
| `Subscribe` | Receiving `Utterance` and `StuckKindChanged` events |
| `CheckNow` | The user clicked the buddy. Returns a remark, or none if they are in flow |
| `SubmitFeedback` | Reporting a reaction, once per utterance. Send `IGNORED` when a bubble times out |

When Stupsy speaks, every session gets its own utterance, phrased for its persona. Cooldowns and learning are shared, because there is one user. A client that stops reading misses events after 16 unread ones.

## Persona

```json
{
  "name": "a deadpan desk cat sitting on the user's keyboard",
  "toUser": {
    "instructions": "Call the user your owner. One sentence.",
    "lines": [
      { "stuckKind": "STUCK_KIND_IDLE", "text": "{idle_seconds} seconds without a key press. My spot is getting cold." }
    ]
  },
  "toOthers": {
    "instructions": "Say \"my owner\". Your readers are other cats.",
    "maxChars": 95,
    "lines": [
      { "stuckKind": "STUCK_KIND_IDLE", "text": "my owner is a bit stuck right now" }
    ]
  }
}
```

- **Provide both `instructions` and `lines`.** Instructions steer the on-device model. Without a model (`Registered.model_available` is false, which is always the case on Windows today) only the lines carry your character. Two or three lines per pattern avoid repetition.
- **`toOthers` turns on `shareable_text`.** This is the only field meant for other people. `text`, `diagnosis` and `next_step` may name apps and window titles. See [the privacy check](dialogue.md#privacy-check).

## Changing the contract

Edit the `.proto` file and build; `build.rs` regenerates the Rust types. Only add to `v1`: a change that breaks existing clients needs a `v2` package.
