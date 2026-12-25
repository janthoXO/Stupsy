# Dialogue (System 2)

Files: `crates/stupsy-core/src/domain/dialogue.rs`, `crates/stupsyd/src/adapters/helper_model.rs`, `proto/stupsy/helper/v1/helper.proto`, `helpers/apple/stupsy-fm.swift`

Once the policy has decided to speak, the engine does this for each session:

1. `instructions()` and `prompt()` build the model input from the persona and the features.
2. `LanguageModelPort::generate` runs it on whatever on-device model the platform has.
3. `phrase()` checks the reply and fills every gap with prepared lines. A missing model, a failure or a bad reply therefore never silences Stupsy.

All wording rules live in the domain. An implementation of the port only runs a prompt, so the voice is the same on every platform.

## Persona

A persona has a name and up to two voices: `to_user` for `text` and, optionally, `to_others` for `shareable_text`. A voice has free-form instructions, a length limit and prepared lines. `Persona::validate` enforces the limits documented in `stupsy.proto` when a client subscribes. [protocol.md](protocol.md#persona) has an example.

The base tone always applies: dry, deadpan, no exclamation marks, no emojis. Keep new built-in lines consistent with it.

## Checking a reply

- If `text` is empty or longer than the limit, the whole reply is dropped and prepared lines are used.
- `diagnosis` and `next_step` fall back to the built-in ones when empty. They are set only for `OfferHelp`.

### Privacy check

`shareable_text` goes to other people, so the instructions alone are not trusted. The model's version is replaced by a prepared line if it contains any word of an app name, or any word of four or more characters from a window title. That covers the current window and those behind recent remarks, which are also part of the instructions. Upper and lower case do not matter.

The check compares words. It cannot catch a paraphrase, such as "your editor" for an app called Code.

Prepared lines for other people cannot leak: `{app}` is rejected there.

## Prepared lines

The persona's own lines for the detected pattern come first, then the built-in ones. Among several, the one used longest ago wins. Lines that are too long after filling in the placeholders are cut with "…".

For `OfferHelp`, a persona line replaces the built-in message, while diagnosis and next step stay built in.

## Model helper

`HelperModelAdapter` runs a program called `stupsy-fm` (`stupsy-fm.exe` on Windows) from the directory of the stupsyd executable, once per utterance and session. `helper.proto` specifies arguments, messages and exit codes. If it takes longer than **20 s** it is stopped and prepared lines are used. No samples are taken while it runs.

### Apple helper

`helpers/apple/stupsy-fm.swift` uses Apple's `FoundationModels` framework with guided generation. It needs macOS 26 or newer with Apple Intelligence turned on. The release archives include it. Cargo does not build it, so for a local build do it by hand:

```sh
swiftc -parse-as-library -O helpers/apple/stupsy-fm.swift -o target/release/stupsy-fm
target/release/stupsy-fm --check && echo available
```

Use `target/debug/` for development builds.

The Swift structs are written by hand, because generating them would add a package dependency for two small messages. The test `apple_helper_matches_the_contract` fails if their fields differ from the contract.

### Windows

There is no helper for Windows yet, so it uses prepared lines. Anything that follows `helper.proto` works, for example a small C# program around the Windows AI APIs.
