# Decision policy

Files: `crates/stupsy-core/src/adapters/mod.rs` (`HeuristicClassifierAdapter`), `crates/stupsy-core/src/domain/bandit.rs`, `crates/stupsy-core/src/engine.rs`, `crates/stupsyd/src/adapters/files.rs`

Deciding whether to speak has two stages. A fast, interpretable **System-1** classifier scores the situation. Then a **contextual bandit** picks what to do, and it learns from feedback.

## System 1: `HeuristicClassifierAdapter`

This implements `DecisionClassifierPort` and maps `BehaviorFeatures` to a `StuckAssessment`.

**`is_stuck_prob`** depends on `stuck_kind`:

| `stuck_kind` | `is_stuck_prob` |
|---|---|
| `RevisitLoop` | 0.45 + 0.5 · revisit_score |
| `PingPongLoop` | 0.45 + 0.5 · pingpong_score |
| `Idle` | 0.35 + 0.55 · idle_score |
| `SemanticStagnation` | 0.40 + 0.5 · stagnation |
| `Flow` | 0.08 |

**`interruptibility`** is 0.1 in Flow, 0.85 when idle for 15 s or more, and 0.6 otherwise.

## Bandit: `ContextualBandit`

The bandit is a LinUCB with a *diagonal* approximation of A (no matrix inversion) and two arms, **quip** and **help**.

- **Context:** `x = [1, is_stuck_prob, interruptibility, revisit_score, pingpong_score]`.
- **Arm score:** `θᵀx + α·sqrt(xᵀA⁻¹x)`, with α = 0.45. A prior is added on top: quip gets +0.25·interruptibility and help gets +0.35·is_stuck_prob.
- **Choice:** if both scores are ≤ `silence_threshold` (0.55), the action is **Silent**. Otherwise the higher score wins, and help wins ties.

### Forced checks

When a client calls `CheckNow`, the cooldowns are skipped. If the bandit picks Silent and the user is *not* in Flow, the result is overridden: `OfferHelp` if `is_stuck_prob` ≥ 0.7, otherwise `DryQuip`.

### Rewards and persistence

The engine remembers what led to each of the last 64 utterances. `SubmitFeedback` names an utterance, and the arm that produced it is updated with the assessment and features from that moment. Each utterance accepts feedback once.

| `RewardFeedback` | Reward |
|---|---|
| `Engaged` | +1.0 |
| `Ignored` | −0.1 |
| `Dismissed` | −1.0 (also starts the tracker's dismiss cooldown) |

The whole `ContextualBandit` is serialised with serde to `bandit_state.json` after every feedback and loaded at startup. It sits next to the endpoint file (see [protocol.md](protocol.md#connect)). Delete it to reset what Stupsy has learned. There is one policy for all clients.

The former desktop app kept the same file in `~/Library/Application Support/com.stupsy.app/`. The format has not changed, so copying it over keeps what it learned.

If you change the struct (fields, `DIM`), old state files will fail to deserialise and are silently replaced with defaults.
